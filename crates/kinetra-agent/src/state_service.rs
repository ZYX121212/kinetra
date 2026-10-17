//! Bounded state-request dispatch for the public Agent service.

use std::{error::Error, fmt};

use kinetra_protocol::{AgentProtocolError, AgentRejectionCode, MessageKind};

use crate::{
    AgentFrame, AgentFrameEnvelope, AgentServiceResponse, AgentStateReadError, AgentStateSource,
    LocalAgentService,
};

/// Deterministic semantic rejection for a state read that never produced a
/// projection or entered the physical execution path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AgentStateRejected {
    session_id: kinetra_core::SessionId,
    code: AgentRejectionCode,
    rejected_at: kinetra_core::Timestamp,
}

impl AgentStateRejected {
    /// Creates an identity-checked state-read rejection.
    ///
    /// # Errors
    ///
    /// Returns [`AgentProtocolError::ZeroSession`] when the session identity is
    /// the reserved zero value.
    pub fn new(
        session_id: kinetra_core::SessionId,
        code: AgentRejectionCode,
        rejected_at: kinetra_core::Timestamp,
    ) -> Result<Self, AgentProtocolError> {
        if session_id.as_u128() == 0 {
            return Err(AgentProtocolError::ZeroSession);
        }
        Ok(Self {
            session_id,
            code,
            rejected_at,
        })
    }

    /// Returns the session that requested the read.
    #[must_use]
    pub const fn session_id(self) -> kinetra_core::SessionId {
        self.session_id
    }

    /// Returns the deterministic semantic rejection code.
    #[must_use]
    pub const fn code(self) -> AgentRejectionCode {
        self.code
    }

    /// Returns when the rejection became authoritative.
    #[must_use]
    pub const fn rejected_at(self) -> kinetra_core::Timestamp {
        self.rejected_at
    }
}

/// Errors raised while dispatching a bounded Agent state request with an
/// explicitly supplied local read source.
#[derive(Debug)]
pub enum AgentStateServiceError<E> {
    /// The session-bound read model rejected the request.
    State(AgentStateReadError<E>),
    /// A deterministic rejection envelope could not be constructed.
    Protocol(AgentProtocolError),
    /// The peer sent a frame that is not a state request.
    UnexpectedFrame(MessageKind),
}

impl<E: fmt::Display> fmt::Display for AgentStateServiceError<E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::State(error) => write!(formatter, "agent state request failed: {error}"),
            Self::Protocol(error) => write!(formatter, "agent state rejection failed: {error}"),
            Self::UnexpectedFrame(kind) => {
                write!(formatter, "unexpected Agent state frame {kind:?}")
            }
        }
    }
}

impl<E: Error + 'static> Error for AgentStateServiceError<E> {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::State(error) => Some(error),
            Self::Protocol(error) => Some(error),
            Self::UnexpectedFrame(_) => None,
        }
    }
}

impl<E> LocalAgentService<E> {
    /// Dispatches one bounded Agent state request through an explicitly
    /// supplied local read source.
    ///
    /// State is intentionally not stored inside [`LocalAgentService`]: the
    /// caller chooses a transport-neutral, already-retained source for each
    /// read, and that source must not wait for a future sample or external I/O.
    /// A decoded response keeps the request correlation and never exposes a
    /// state-store writer or device handle.
    ///
    /// # Errors
    ///
    /// Returns [`AgentStateServiceError`] for a non-request frame or a
    /// session/lease/source/projection validation failure.
    pub fn handle_state<S>(
        &mut self,
        envelope: AgentFrameEnvelope,
        source: &mut S,
    ) -> Result<Option<AgentServiceResponse>, AgentStateServiceError<S::Error>>
    where
        S: AgentStateSource,
    {
        let correlation_id = envelope.correlation_id();
        let kind = envelope.frame().kind();
        let AgentFrame::StateRequest(request) = envelope.into_frame() else {
            return Err(AgentStateServiceError::UnexpectedFrame(kind));
        };
        let response = self
            .read_state(request, source)
            .map_err(AgentStateServiceError::State)?;
        Ok(Some(AgentServiceResponse::new(
            correlation_id,
            AgentFrame::StateResponse(response),
        )))
    }

    /// Dispatches a state request and projects deterministic admission
    /// failures into a correlated [`AgentFrame::StateRejected`] response.
    ///
    /// Source failures remain local typed errors because they do not establish
    /// a stable public rejection classification. The supplied rejection time
    /// must not precede the request's read instant.
    ///
    /// # Errors
    ///
    /// Returns [`AgentStateServiceError`] for an unexpected frame, an internal
    /// source failure, or invalid rejection timing/protocol metadata.
    pub fn handle_state_with_rejections<S>(
        &mut self,
        envelope: AgentFrameEnvelope,
        source: &mut S,
        rejected_at: kinetra_core::Timestamp,
    ) -> Result<Option<AgentServiceResponse>, AgentStateServiceError<S::Error>>
    where
        S: AgentStateSource,
    {
        let correlation_id = envelope.correlation_id();
        let request = match envelope.frame() {
            AgentFrame::StateRequest(request) => *request,
            _ => {
                return Err(AgentStateServiceError::UnexpectedFrame(
                    envelope.frame().kind(),
                ));
            }
        };
        match self.handle_state(envelope, source) {
            Ok(response) => Ok(response),
            Err(AgentStateServiceError::State(error)) => {
                let Some(code) = state_rejection_code(&error) else {
                    return Err(AgentStateServiceError::State(error));
                };
                rejected_at
                    .checked_duration_since(request.at())
                    .map_err(|error| {
                        AgentStateServiceError::Protocol(AgentProtocolError::InvalidTime(error))
                    })?;
                let rejection = AgentStateRejected::new(request.session_id(), code, rejected_at)
                    .map_err(AgentStateServiceError::Protocol)?;
                Ok(Some(AgentServiceResponse::new(
                    correlation_id,
                    AgentFrame::StateRejected(rejection),
                )))
            }
            Err(error) => Err(error),
        }
    }
}

fn state_rejection_code<E>(error: &AgentStateReadError<E>) -> Option<AgentRejectionCode> {
    match error {
        AgentStateReadError::SessionMismatch { .. }
        | AgentStateReadError::SessionRevoked { .. } => Some(AgentRejectionCode::Unauthorized),
        AgentStateReadError::SessionExpired { .. } | AgentStateReadError::Lease(_) => {
            Some(AgentRejectionCode::Expired)
        }
        AgentStateReadError::State(_) => Some(AgentRejectionCode::Invalid),
        AgentStateReadError::Source(_) => None,
    }
}
