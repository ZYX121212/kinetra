//! Strict bounded memory message framing; no authentication, sockets or IO ownership.
use super::{AgentFrame, AgentFrameError};
use kinetra_core::CorrelationId;
use kinetra_protocol::{
    AgentMemoryWireError, FrameWriter, Header, MessageKind, decode_agent_memory_query,
    decode_agent_memory_rejected, decode_agent_memory_response, encode_agent_memory_query,
    encode_agent_memory_rejected, encode_agent_memory_response,
};
use std::io::Write;

pub(super) struct MemoryWireFrame(pub(super) Result<AgentFrame, AgentMemoryWireError>);
pub(super) fn decode(kind: MessageKind, bytes: &[u8]) -> MemoryWireFrame {
    MemoryWireFrame(match kind {
        MessageKind::AgentMemoryQuery => {
            decode_agent_memory_query(bytes).map(AgentFrame::MemoryQuery)
        }
        MessageKind::AgentMemoryResponse => {
            decode_agent_memory_response(bytes).map(|r| AgentFrame::MemoryResponse(Box::new(r)))
        }
        MessageKind::AgentMemoryRejected => {
            decode_agent_memory_rejected(bytes).map(AgentFrame::MemoryRejected)
        }
        _ => Err(AgentMemoryWireError::Invalid),
    })
}
impl AgentFrame {
    pub(super) fn validate_causal_id(
        &self,
        expected: CorrelationId,
    ) -> Result<(), AgentFrameError> {
        if let Some(actual) = self.causal_id() {
            if actual != expected {
                return Err(AgentFrameError::Protocol(
                    kinetra_protocol::AgentProtocolError::CorrelationMismatch { expected, actual },
                ));
            }
        }
        Ok(())
    }
    pub(super) fn causal_id(&self) -> Option<CorrelationId> {
        match self {
            Self::InvokeSkill(v) => Some(v.correlation_id()),
            Self::MemoryQuery(v) => Some(v.query_id()),
            Self::MemoryResponse(v) => Some(v.request().query_id()),
            Self::MemoryRejected(v) => Some(v.request().query_id()),
            Self::ContextQuery(v) => Some(v.correlation_id()),
            Self::ContextResponse(v) => Some(v.request().correlation_id()),
            Self::ContextRejected(v) => Some(v.request().correlation_id()),
            _ => None,
        }
    }
}
pub(super) fn write(
    writer: &mut FrameWriter,
    target: &mut impl Write,
    correlation_id: CorrelationId,
    frame: &AgentFrame,
) -> Result<Header, AgentFrameError> {
    // The strict codec's bytes are decoded into the existing writer's concrete DTO.
    // This keeps one commissioned writer/sequence; all conversion remains bounded/non-control.
    Ok(match frame {
        AgentFrame::MemoryQuery(v) => writer.write(
            target,
            frame.kind(),
            correlation_id,
            &kinetra_protocol::decode_body::<kinetra_protocol::agent_wire::MemoryQueryRequest>(
                &encode_agent_memory_query(v).map_err(AgentFrameError::Memory)?,
            )?,
        )?,
        AgentFrame::MemoryResponse(v) => writer.write(
            target,
            frame.kind(),
            correlation_id,
            &kinetra_protocol::decode_body::<kinetra_protocol::agent_wire::MemoryQueryResponse>(
                &encode_agent_memory_response(v).map_err(AgentFrameError::Memory)?,
            )?,
        )?,
        AgentFrame::MemoryRejected(v) => writer.write(
            target,
            frame.kind(),
            correlation_id,
            &kinetra_protocol::decode_body::<kinetra_protocol::agent_wire::MemoryQueryRejected>(
                &encode_agent_memory_rejected(v).map_err(AgentFrameError::Memory)?,
            )?,
        )?,
        _ => return Err(AgentFrameError::Memory(AgentMemoryWireError::Invalid)),
    })
}
