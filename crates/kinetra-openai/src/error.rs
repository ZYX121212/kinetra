use std::{error::Error, fmt};

/// Named failure of the external model boundary; never a physical receipt.
#[derive(Debug)]
pub enum OpenAiError {
    /// Durable normalized model recording failed; no incomplete proposal escapes.
    Recording(Box<crate::BrainRecordError>),
    /// The Runifold provider boundary failed; provider content is excluded.
    Provider,
    /// Multiple calls violate the single-proposal task boundary.
    ParallelTools,
    /// Provider failure category, with response content and credentials excluded.
    ProviderFailure(runifold::model::ModelErrorKind),
    /// The caller independently cancelled this model task.
    Cancelled,
    /// API key is absent, empty, oversized or not a valid HTTP header value.
    InvalidApiKey,
    /// Input, response, continuation, calls or tokens exceed a fixed bound.
    Capacity,
    /// The immutable caller-supplied deadline has already elapsed.
    Deadline,
    /// A previous call has not received its original tool result.
    PendingTool,
    /// A tool result refers to another call or has already been submitted.
    ToolIdentity,
    /// Provider output, model identity, status or usage is not acceptable.
    InvalidResponse,
    /// Tool name or typed arguments are outside the declared schema.
    InvalidTool,
    /// A conversation with an uncertain failed request cannot be continued.
    UncertainResponse,
    /// The original SDK read rejects delayed context or selected state.
    WorldSelection(kinetra_agent::AgentWorldSelectionError),
    /// Public SDK request construction rejects an identity or source budget.
    AgentProtocol(kinetra_protocol::AgentProtocolError),
    /// HTTP status failed. Provider body is intentionally excluded from errors.
    HttpStatus(u16),
    /// HTTP operation failed; credentials are excluded from request diagnostics.
    Http(reqwest::Error),
    /// Bounded response reading failed.
    Io(std::io::Error),
    /// JSON decoding or encoding failed.
    Json(serde_json::Error),
}
impl fmt::Display for OpenAiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HttpStatus(status) => write!(f, "OpenAI HTTP status {status}"),
            Self::Http(_) => f.write_str("OpenAI transport failed"),
            Self::Io(_) => f.write_str("OpenAI bounded response read failed"),
            Self::Json(_) => f.write_str("OpenAI JSON contract failed"),
            Self::Recording(error) => write!(f, "OpenAI recording gate failed: {error}"),
            other => write!(f, "OpenAI boundary rejected: {other:?}"),
        }
    }
}
impl Error for OpenAiError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::WorldSelection(error) => Some(error),
            Self::AgentProtocol(error) => Some(error),
            Self::Http(error) => Some(error),
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
            Self::Recording(error) => Some(error.as_ref()),
            _ => None,
        }
    }
}
