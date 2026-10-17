//! Strict bounded context message framing; no authentication, sockets or IO ownership.
use super::{AgentFrame, AgentFrameError};
use kinetra_core::CorrelationId;
use kinetra_protocol::{
    AgentContextWireError, FrameWriter, Header, MessageKind, decode_agent_context_query,
    decode_agent_context_rejected, decode_agent_context_response, encode_agent_context_query,
    encode_agent_context_rejected, encode_agent_context_response,
};
use std::io::Write;

pub(super) struct ContextWireFrame(pub(super) Result<AgentFrame, AgentContextWireError>);
pub(super) fn decode(kind: MessageKind, bytes: &[u8]) -> ContextWireFrame {
    ContextWireFrame(match kind {
        MessageKind::AgentContextQuery => {
            decode_agent_context_query(bytes).map(AgentFrame::ContextQuery)
        }
        MessageKind::AgentContextResponse => {
            decode_agent_context_response(bytes).map(|r| AgentFrame::ContextResponse(Box::new(r)))
        }
        MessageKind::AgentContextRejected => {
            decode_agent_context_rejected(bytes).map(AgentFrame::ContextRejected)
        }
        _ => Err(AgentContextWireError::Invalid),
    })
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
        AgentFrame::ContextQuery(v) => writer.write(
            target,
            frame.kind(),
            correlation_id,
            &kinetra_protocol::decode_body::<kinetra_protocol::agent_wire::ContextQueryRequest>(
                &encode_agent_context_query(v).map_err(AgentFrameError::Context)?,
            )?,
        )?,
        AgentFrame::ContextResponse(v) => writer.write(
            target,
            frame.kind(),
            correlation_id,
            &kinetra_protocol::decode_body::<kinetra_protocol::agent_wire::ContextQueryResponse>(
                &encode_agent_context_response(v).map_err(AgentFrameError::Context)?,
            )?,
        )?,
        AgentFrame::ContextRejected(v) => writer.write(
            target,
            frame.kind(),
            correlation_id,
            &kinetra_protocol::decode_body::<kinetra_protocol::agent_wire::ContextQueryRejected>(
                &encode_agent_context_rejected(v).map_err(AgentFrameError::Context)?,
            )?,
        )?,
        _ => return Err(AgentFrameError::Context(AgentContextWireError::Invalid)),
    })
}

pub(super) fn write_query(
    writer: &mut FrameWriter,
    target: &mut impl Write,
    correlation_id: CorrelationId,
    frame: &AgentFrame,
) -> Result<Header, AgentFrameError> {
    match frame {
        AgentFrame::MemoryQuery(_)
        | AgentFrame::MemoryResponse(_)
        | AgentFrame::MemoryRejected(_) => {
            super::memory_frame::write(writer, target, correlation_id, frame)
        }
        AgentFrame::ContextQuery(_)
        | AgentFrame::ContextResponse(_)
        | AgentFrame::ContextRejected(_) => write(writer, target, correlation_id, frame),
        _ => Err(AgentFrameError::Context(AgentContextWireError::Invalid)),
    }
}
