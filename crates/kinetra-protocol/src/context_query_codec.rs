//! Strict complete body conversion; nested `ContextArchive` and full declaration remain closed.
use super::super::{
    decode_agent_task_declaration, decode_timestamp, encode_agent_task_declaration,
    encode_timestamp, id, parse_id, required,
};
use super::{
    AGENT_CONTEXT_QUERY_VERSION, AgentContextQueryRejected, AgentContextQueryRequest,
    AgentContextQueryResponse, AgentContextRejectionCode as Code, AgentContextWireError as Error,
    MAX_AGENT_CONTEXT_QUERY_BYTES,
};
use crate::{ContextArchive, agent_wire as dto};
use kinetra_core::ContextId;
use prost::Message;
use std::time::Duration;
fn version(v: u32) -> Result<(), Error> {
    if v == AGENT_CONTEXT_QUERY_VERSION {
        Ok(())
    } else {
        Err(Error::Version)
    }
}
fn strict<M: Message + Default>(bytes: &[u8]) -> Result<M, Error> {
    if bytes.len() > MAX_AGENT_CONTEXT_QUERY_BYTES {
        return Err(Error::Capacity);
    }
    let value = M::decode(bytes).map_err(Error::Decode)?;
    if value.encode_to_vec() != bytes {
        return Err(Error::Noncanonical);
    }
    Ok(value)
}
fn encode<M: Message>(value: &M) -> Result<Vec<u8>, Error> {
    if value.encoded_len() > MAX_AGENT_CONTEXT_QUERY_BYTES {
        return Err(Error::Capacity);
    }
    Ok(value.encode_to_vec())
}
fn request_dto(r: &AgentContextQueryRequest) -> dto::ContextQueryRequest {
    dto::ContextQueryRequest {
        version: AGENT_CONTEXT_QUERY_VERSION,
        context_id: id(r.context_id().get()),
        original_task_declaration: encode_agent_task_declaration(r.declaration()),
        requested_at: Some(encode_timestamp(r.requested_at())),
    }
}
fn request_domain(r: dto::ContextQueryRequest) -> Result<AgentContextQueryRequest, Error> {
    version(r.version)?;
    AgentContextQueryRequest::new(
        ContextId::new(parse_id(&r.context_id, "context_id").map_err(Error::Protocol)?)
            .map_err(|_| Error::Binding)?,
        decode_agent_task_declaration(&r.original_task_declaration).map_err(Error::Task)?,
        decode_timestamp(&required(r.requested_at, "requested_at").map_err(Error::Protocol)?)
            .map_err(Error::Protocol)?,
    )
}
/// Encodes original caller assertions, without scope/profile/backend fields.
/// # Errors
/// Rejects complete encoded capacity.
pub fn encode_agent_context_query(r: &AgentContextQueryRequest) -> Result<Vec<u8>, Error> {
    encode(&request_dto(r))
}
/// Decodes only canonical exact-version data; does not admit the task or read sources.
/// # Errors
/// Rejects unknown/duplicate fields, size, versions, task, identity and clock.
pub fn decode_agent_context_query(bytes: &[u8]) -> Result<AgentContextQueryRequest, Error> {
    let r = request_domain(strict(bytes)?)?;
    if encode_agent_context_query(&r)? != bytes {
        return Err(Error::Noncanonical);
    }
    Ok(r)
}
fn response_dto(r: &AgentContextQueryResponse) -> Result<dto::ContextQueryResponse, Error> {
    Ok(dto::ContextQueryResponse {
        version: AGENT_CONTEXT_QUERY_VERSION,
        request: Some(request_dto(r.request())),
        query_ordinal: u32::from(r.ordinal()),
        wall_elapsed_nanos: u64::try_from(r.wall_elapsed().as_nanos())
            .map_err(|_| Error::Capacity)?,
        context_archive: r.archive().encode().map_err(Error::Archive)?,
    })
}
/// Measures the complete response including request and nested archive; never truncates to fit.
/// # Errors
/// Rejects nested archive or complete body capacity.
pub fn encode_agent_context_response(r: &AgentContextQueryResponse) -> Result<Vec<u8>, Error> {
    encode(&response_dto(r)?)
}
/// Reopens original historical assertions, never an owner, current observation or authority.
/// # Errors
/// Rejects closed-body/nested shape, digest, version, identity, charge and time inconsistencies.
pub fn decode_agent_context_response(bytes: &[u8]) -> Result<AgentContextQueryResponse, Error> {
    let r: dto::ContextQueryResponse = strict(bytes)?;
    version(r.version)?;
    let response = AgentContextQueryResponse::new(
        request_domain(required(r.request, "request").map_err(Error::Protocol)?)?,
        u16::try_from(r.query_ordinal).map_err(|_| Error::Capacity)?,
        Duration::from_nanos(r.wall_elapsed_nanos),
        ContextArchive::decode_with_digest(&r.context_archive)
            .map_err(Error::Archive)?
            .0,
    )?;
    if encode_agent_context_response(&response)? != bytes {
        return Err(Error::Noncanonical);
    }
    Ok(response)
}
fn code_dto(c: Code) -> dto::ContextQueryRejectionCode {
    match c {
        Code::Binding => dto::ContextQueryRejectionCode::Binding,
        Code::Expired => dto::ContextQueryRejectionCode::Expired,
        Code::Closed => dto::ContextQueryRejectionCode::Closed,
        Code::Exhausted => dto::ContextQueryRejectionCode::Exhausted,
        Code::ProfileChanged => dto::ContextQueryRejectionCode::ProfileChanged,
        Code::Capacity => dto::ContextQueryRejectionCode::Capacity,
        Code::Invalid => dto::ContextQueryRejectionCode::Invalid,
    }
}
fn code_domain(c: i32) -> Result<Code, Error> {
    match dto::ContextQueryRejectionCode::try_from(c).map_err(|_| Error::Invalid)? {
        dto::ContextQueryRejectionCode::Binding => Ok(Code::Binding),
        dto::ContextQueryRejectionCode::Expired => Ok(Code::Expired),
        dto::ContextQueryRejectionCode::Closed => Ok(Code::Closed),
        dto::ContextQueryRejectionCode::Exhausted => Ok(Code::Exhausted),
        dto::ContextQueryRejectionCode::ProfileChanged => Ok(Code::ProfileChanged),
        dto::ContextQueryRejectionCode::Capacity => Ok(Code::Capacity),
        dto::ContextQueryRejectionCode::Invalid => Ok(Code::Invalid),
        dto::ContextQueryRejectionCode::Unspecified => Err(Error::Invalid),
    }
}
/// Encodes truthful cause/time/reason/optional burned charge, without any context payload.
/// # Errors
/// Rejects full body capacity or unrepresentable original elapsed wait.
pub fn encode_agent_context_rejected(r: &AgentContextQueryRejected) -> Result<Vec<u8>, Error> {
    encode(&dto::ContextQueryRejected {
        version: AGENT_CONTEXT_QUERY_VERSION,
        request: Some(request_dto(r.request())),
        rejected_at: Some(encode_timestamp(r.at())),
        code: code_dto(r.code()) as i32,
        query_ordinal: r.ordinal().map(u32::from),
        wall_elapsed_nanos: r
            .wall_elapsed()
            .map(|d| u64::try_from(d.as_nanos()).map_err(|_| Error::Capacity))
            .transpose()?,
    })
}
/// Strictly reopens a refusal; expiry may have passed but no budget/permission is resumed.
/// # Errors
/// Rejects unknown/duplicate fields/enums, noncanonical bytes, identity, clocks and impossible charge.
pub fn decode_agent_context_rejected(bytes: &[u8]) -> Result<AgentContextQueryRejected, Error> {
    let r: dto::ContextQueryRejected = strict(bytes)?;
    version(r.version)?;
    let rejection = AgentContextQueryRejected::new(
        request_domain(required(r.request, "request").map_err(Error::Protocol)?)?,
        decode_timestamp(&required(r.rejected_at, "rejected_at").map_err(Error::Protocol)?)
            .map_err(Error::Protocol)?,
        code_domain(r.code)?,
        r.query_ordinal
            .map(|n| u16::try_from(n).map_err(|_| Error::Capacity))
            .transpose()?,
        r.wall_elapsed_nanos.map(Duration::from_nanos),
    )?;
    if encode_agent_context_rejected(&rejection)? != bytes {
        return Err(Error::Noncanonical);
    }
    Ok(rejection)
}
