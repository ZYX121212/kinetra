//! Closed original-context read assertions; neither authentication nor live freshness.
#[path = "../context_query_codec.rs"]
mod codec;
use crate::{ContextArchive, ContextArchiveError};
pub use codec::{
    decode_agent_context_query, decode_agent_context_rejected, decode_agent_context_response,
    encode_agent_context_query, encode_agent_context_rejected, encode_agent_context_response,
};
use kinetra_core::{ContextId, ContextTaskPhase, CorrelationId, TaskDeclaration, Timestamp};
use std::{error::Error, fmt, time::Duration};

/// Independent Context read body version; nested `ContextArchive` remains v1.
pub const AGENT_CONTEXT_QUERY_VERSION: u32 = 1;
/// Complete query/response/refusal body ceiling; includes all nested envelopes.
pub const MAX_AGENT_CONTEXT_QUERY_BYTES: usize = 64 * 1024;
/// Finite original caller data; trusted entry chooses robot/body/frame and data sources.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentContextQueryRequest {
    id: ContextId,
    correlation: CorrelationId,
    original: TaskDeclaration,
    at: Timestamp,
}
impl AgentContextQueryRequest {
    /// Pins the complete original task and causal context identity at original request time.
    /// # Errors
    /// Rejects request time outside the original task's half-open window or clock.
    pub fn new(
        id: ContextId,
        original: TaskDeclaration,
        at: Timestamp,
    ) -> Result<Self, AgentContextWireError> {
        original
            .identity()
            .require_live_at(at)
            .map_err(|_| AgentContextWireError::Binding)?;
        Ok(Self {
            id,
            correlation: CorrelationId::new(id.get()).ok_or(AgentContextWireError::Binding)?,
            original,
            at,
        })
    }
    /// Original causal context ID, not authority or a resumption token.
    #[must_use]
    pub const fn context_id(&self) -> ContextId {
        self.id
    }
    /// Header correlation derived from the same nonzero original context ID.
    #[must_use]
    pub const fn correlation_id(&self) -> CorrelationId {
        self.correlation
    }
    /// Complete original declaration; the receiver must compare its independently bound task.
    #[must_use]
    pub const fn declaration(&self) -> &TaskDeclaration {
        &self.original
    }
    /// Original request time; transport/decoding cannot refresh it.
    #[must_use]
    pub const fn requested_at(&self) -> Timestamp {
        self.at
    }
    fn wait(&self) -> Result<Duration, AgentContextWireError> {
        self.original
            .identity()
            .deadline()
            .checked_duration_since(self.at)
            .map(|d| d.min(Duration::from_millis(100)))
            .map_err(|_| AgentContextWireError::Binding)
    }
}
/// Historical original-owner context response; future delivery requires independent revalidation.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentContextQueryResponse {
    request: AgentContextQueryRequest,
    ordinal: u16,
    elapsed: Duration,
    archive: ContextArchive,
}
impl AgentContextQueryResponse {
    /// Joins original request/charge with a complete bounded historical context assertion.
    /// Encoding additionally measures the whole response; legal values may not fit its ceiling.
    /// # Errors
    /// Rejects task/cause/ordinal substitution, closed phase, original expiry or late completion.
    pub fn new(
        request: AgentContextQueryRequest,
        ordinal: u16,
        elapsed: Duration,
        archive: ContextArchive,
    ) -> Result<Self, AgentContextWireError> {
        let packet = archive.recorded_packet();
        let duration = packet
            .assembled_at()
            .checked_duration_since(request.at)
            .map_err(|_| AgentContextWireError::Binding)?;
        if packet.id() != request.id
            || packet.original() != &request.original
            || ordinal == 0
            || ordinal > packet.progress().usage().queries
            || ordinal > request.original.limits().queries()
            || matches!(
                packet.progress().phase(),
                ContextTaskPhase::Stopping
                    | ContextTaskPhase::Stopped
                    | ContextTaskPhase::NeedsIntervention
                    | ContextTaskPhase::Completed
            )
            || request
                .original
                .identity()
                .require_live_at(packet.assembled_at())
                .is_err()
            || duration >= request.wait()?
            || elapsed >= request.wait()?
        {
            return Err(AgentContextWireError::Binding);
        }
        Ok(Self {
            request,
            ordinal,
            elapsed,
            archive,
        })
    }
    /// Original request/cause; no user or robot scope is selected during decode.
    #[must_use]
    pub const fn request(&self) -> &AgentContextQueryRequest {
        &self.request
    }
    /// Original shared query ordinal, not a remaining-budget claim.
    #[must_use]
    pub const fn ordinal(&self) -> u16 {
        self.ordinal
    }
    /// Original locally measured elapsed wait, distinct from source/assembly timestamps.
    #[must_use]
    pub const fn wall_elapsed(&self) -> Duration {
        self.elapsed
    }
    /// Historical record, never a reconstructed owner or live permit.
    #[must_use]
    pub const fn archive(&self) -> &ContextArchive {
        &self.archive
    }
}
/// Explicit trusted refusal reason; never a physical outcome or healthy-empty context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentContextRejectionCode {
    /// Original task/cause/owner binding differs or was already used.
    Binding,
    /// Original task/substep or local monotonic deadline expired.
    Expired,
    /// Original task is closed to this read/result.
    Closed,
    /// Original shared query budget is exhausted.
    Exhausted,
    /// Current independently commissioned profile changed after admission.
    ProfileChanged,
    /// Complete encoded context or response cannot fit.
    Capacity,
    /// Invalid unsupported source/progress data or processing failure.
    Invalid,
}
/// Original request and refusal, preserving any already-burned charge and measured wait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentContextQueryRejected {
    request: AgentContextQueryRequest,
    at: Timestamp,
    code: AgentContextRejectionCode,
    ordinal: Option<u16>,
    elapsed: Option<Duration>,
}
impl AgentContextQueryRejected {
    /// Retains rejection time, even beyond original expiry, without granting another read.
    /// # Errors
    /// Rejects foreign/backward time, impossible charge or wait without admission.
    pub fn new(
        request: AgentContextQueryRequest,
        at: Timestamp,
        code: AgentContextRejectionCode,
        ordinal: Option<u16>,
        elapsed: Option<Duration>,
    ) -> Result<Self, AgentContextWireError> {
        if at.checked_duration_since(request.at).is_err()
            || ordinal.is_some_and(|n| n == 0 || n > request.original.limits().queries())
            || (elapsed.is_some() && ordinal.is_none())
        {
            return Err(AgentContextWireError::Binding);
        }
        Ok(Self {
            request,
            at,
            code,
            ordinal,
            elapsed,
        })
    }
    /// Original request with unchanged cause and full original task.
    #[must_use]
    pub const fn request(&self) -> &AgentContextQueryRequest {
        &self.request
    }
    /// Rejection instant in the original clock; not a new assembly time.
    #[must_use]
    pub const fn at(&self) -> Timestamp {
        self.at
    }
    /// Explicit refusal, separate from physical success/failure.
    #[must_use]
    pub const fn code(&self) -> AgentContextRejectionCode {
        self.code
    }
    /// Burned shared query ordinal when already admitted, never refunded by this record.
    #[must_use]
    pub const fn ordinal(&self) -> Option<u16> {
        self.ordinal
    }
    /// Original measured wall wait, or absence before admission/unmeasurable timing.
    #[must_use]
    pub const fn wall_elapsed(&self) -> Option<Duration> {
        self.elapsed
    }
}
/// Strict bounded Context query failure; not a permission or task result.
#[derive(Debug)]
pub enum AgentContextWireError {
    /// Complete encoded body exceeds its finite ceiling.
    Capacity,
    /// Original identity/time/charge/phase relationships disagree.
    Binding,
    /// Independent body version is unsupported.
    Version,
    /// Unknown enum or invalid shape.
    Invalid,
    /// Unknown/duplicate fields or noncanonical nested/body bytes.
    Noncanonical,
    /// Complete original task codec refused.
    Task(super::AgentTaskError),
    /// Timestamp or identifier conversion refused.
    Protocol(super::AgentProtocolError),
    /// Nested original `ContextArchive` refused.
    Archive(ContextArchiveError),
    /// Protobuf decode refused malformed bytes.
    Decode(prost::DecodeError),
}
impl fmt::Display for AgentContextWireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "context read wire rejected: {self:?}")
    }
}
impl Error for AgentContextWireError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Task(e) => Some(e),
            Self::Protocol(e) => Some(e),
            Self::Archive(e) => Some(e),
            Self::Decode(e) => Some(e),
            _ => None,
        }
    }
}
