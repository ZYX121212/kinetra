//! Generation-scoped Agent ingress guard.
//!
//! This is deliberately transport-neutral: it reads through the bounded Agent
//! frame codec and applies only replay protection for session-opening nonces.
//! Peer authentication, encryption, socket ownership, and session creation
//! stay with the deployment adapter.

use std::{error::Error, fmt, io::Read};

use kinetra_core::{RuntimeGenerationId, RuntimeId};

use crate::{AgentFrame, AgentFrameEnvelope, AgentFrameError, AgentFrameReader};
use crate::{AgentNonceReplayTable, NonceReplayError};

/// Error raised while applying bounded ingress checks.
#[derive(Debug)]
pub enum AgentIngressError {
    /// Fixed-header or typed DTO validation failed.
    Frame(AgentFrameError),
    /// A session-opening nonce was invalid or already observed.
    Replay(NonceReplayError),
}

impl fmt::Display for AgentIngressError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Frame(error) => write!(formatter, "Agent ingress frame failed: {error}"),
            Self::Replay(error) => write!(formatter, "Agent ingress replay check failed: {error}"),
        }
    }
}

impl Error for AgentIngressError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Frame(error) => Some(error),
            Self::Replay(error) => Some(error),
        }
    }
}

impl From<AgentFrameError> for AgentIngressError {
    fn from(error: AgentFrameError) -> Self {
        Self::Frame(error)
    }
}

impl From<NonceReplayError> for AgentIngressError {
    fn from(error: NonceReplayError) -> Self {
        Self::Replay(error)
    }
}

/// Bounded ingress reader that rejects a repeated session-opening nonce.
pub struct AgentIngressGuard {
    reader: AgentFrameReader,
    nonces: AgentNonceReplayTable,
}

impl AgentIngressGuard {
    /// Creates a guard for one runtime generation and finite nonce capacity.
    ///
    /// # Errors
    ///
    /// Returns [`NonceReplayError::ZeroCapacity`] when no nonce slots are
    /// reserved.
    pub fn new(
        runtime_id: RuntimeId,
        generation_id: RuntimeGenerationId,
        nonce_capacity: usize,
    ) -> Result<Self, NonceReplayError> {
        Ok(Self {
            reader: AgentFrameReader::new(runtime_id, generation_id),
            nonces: AgentNonceReplayTable::new(generation_id, nonce_capacity)?,
        })
    }

    /// Reads one frame and records a session-opening nonce before admission.
    ///
    /// A malformed frame is rejected before it can consume replay capacity.
    /// A repeated nonce fails closed and must terminate the owning transport.
    ///
    /// # Errors
    ///
    /// Returns [`AgentIngressError`] for framing, DTO, nonce-shape, or replay
    /// failures.
    pub fn read(
        &mut self,
        source: &mut impl Read,
    ) -> Result<AgentFrameEnvelope, AgentIngressError> {
        let envelope = self.reader.read(source)?;
        if let AgentFrame::SessionOpen(open) = envelope.frame() {
            self.nonces.observe(open.client_nonce())?;
        }
        Ok(envelope)
    }

    /// Returns the generation identity used by this replay table.
    #[must_use]
    pub const fn generation_id(&self) -> RuntimeGenerationId {
        self.nonces.generation_id()
    }

    /// Returns the number of accepted session-opening nonces.
    #[must_use]
    pub const fn nonce_len(&self) -> usize {
        self.nonces.len()
    }

    /// Returns the finite nonce capacity.
    #[must_use]
    pub const fn nonce_capacity(&self) -> usize {
        self.nonces.capacity()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::AgentFrameWriter;
    use kinetra_core::{CorrelationId, RuntimeGenerationId, RuntimeId};

    fn runtime() -> RuntimeId {
        RuntimeId::new(1).expect("runtime")
    }

    fn generation() -> RuntimeGenerationId {
        RuntimeGenerationId::new(2).expect("generation")
    }

    #[test]
    fn guard_accepts_one_nonce_and_rejects_replay() {
        let open = kinetra_protocol::AgentSessionOpen::new(
            kinetra_core::PrincipalId::from_u128(3),
            &[9; 16],
            kinetra_core::Timestamp::from_nanos(
                kinetra_core::ClockDomain::monotonic(4).expect("clock"),
                1,
            ),
            kinetra_core::Timestamp::from_nanos(
                kinetra_core::ClockDomain::monotonic(4).expect("clock"),
                2,
            ),
        )
        .expect("open");
        let frame = AgentFrame::SessionOpen(open);
        let mut bytes = Vec::new();
        let mut writer = AgentFrameWriter::new(runtime(), generation());
        writer
            .write(
                &mut bytes,
                CorrelationId::new(5).expect("correlation"),
                &frame,
            )
            .expect("write");
        writer
            .write(
                &mut bytes,
                CorrelationId::new(6).expect("correlation"),
                &frame,
            )
            .expect("write");

        let mut guard = AgentIngressGuard::new(runtime(), generation(), 2).expect("guard");
        let mut source = Cursor::new(bytes);
        guard.read(&mut source).expect("first");
        assert_eq!(guard.nonce_len(), 1);
        assert!(matches!(
            guard.read(&mut source),
            Err(AgentIngressError::Replay(NonceReplayError::Replay))
        ));
    }

    #[test]
    fn guard_does_not_mutate_nonce_table_for_private_frame() {
        let mut writer = kinetra_protocol::FrameWriter::new(runtime(), generation());
        let mut bytes = Vec::new();
        writer
            .write(
                &mut bytes,
                kinetra_protocol::MessageKind::DiscoveryRequest,
                CorrelationId::new(6).expect("correlation"),
                &kinetra_protocol::wire::DiscoveryRequest {},
            )
            .expect("write");
        let mut guard = AgentIngressGuard::new(runtime(), generation(), 1).expect("guard");
        assert!(guard.read(&mut Cursor::new(bytes)).is_err());
        assert_eq!(guard.nonce_len(), 0);
    }
}
