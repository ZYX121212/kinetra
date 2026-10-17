//! Strict, bounded independent query body conversion; nested archive remains v1.
use super::super::{
    decode_agent_task_declaration, decode_timestamp, encode_agent_task_declaration,
    encode_timestamp, id, parse_id, required,
};
use super::{
    AGENT_MEMORY_QUERY_VERSION, AgentMemoryQueryRejected, AgentMemoryQueryRequest,
    AgentMemoryQueryResponse, AgentMemoryReadCompletion, AgentMemoryReadHealth,
    AgentMemoryRejectionCode, AgentMemoryWireError as Error, MAX_AGENT_MEMORY_QUERY_BYTES,
};
use crate::{MemoryArchive, agent_wire as dto};
use kinetra_core::{
    CorrelationId, MemoryConditions, MemoryExclusions, MemoryScope, PrincipalId, RobotId,
    SkillRevision, StateVersion,
};
use prost::Message;
use std::time::Duration;

fn query_dto(r: &AgentMemoryQueryRequest) -> dto::MemoryQueryRequest {
    dto::MemoryQueryRequest {
        version: AGENT_MEMORY_QUERY_VERSION,
        query_id: id(r.query_id().as_u128()),
        original_task_declaration: encode_agent_task_declaration(r.declaration()),
        requested_at: Some(encode_timestamp(r.requested_at())),
        terms: r.terms().into(),
    }
}
fn query_domain(r: dto::MemoryQueryRequest) -> Result<AgentMemoryQueryRequest, Error> {
    version(r.version)?;
    AgentMemoryQueryRequest::new(
        CorrelationId::new(parse_id(&r.query_id, "query_id").map_err(Error::Protocol)?)
            .ok_or(Error::Binding)?,
        decode_agent_task_declaration(&r.original_task_declaration).map_err(Error::Task)?,
        decode_timestamp(&required(r.requested_at, "requested_at").map_err(Error::Protocol)?)
            .map_err(Error::Protocol)?,
        &r.terms,
    )
}
fn version(v: u32) -> Result<(), Error> {
    if v == AGENT_MEMORY_QUERY_VERSION {
        Ok(())
    } else {
        Err(Error::Version)
    }
}
fn strict<M: Message + Default>(bytes: &[u8]) -> Result<M, Error> {
    if bytes.len() > MAX_AGENT_MEMORY_QUERY_BYTES {
        return Err(Error::Capacity);
    }
    let value = M::decode(bytes).map_err(Error::Decode)?;
    if value.encode_to_vec() != bytes {
        return Err(Error::Noncanonical);
    }
    Ok(value)
}
fn encode<M: Message>(value: &M) -> Result<Vec<u8>, Error> {
    if value.encoded_len() > MAX_AGENT_MEMORY_QUERY_BYTES {
        return Err(Error::Capacity);
    }
    Ok(value.encode_to_vec())
}
/// Encodes finite caller data; no scope, file paths or profile-selection fields.
/// # Errors
/// Rejects encoded body capacity; no authentication/admission is implied.
pub fn encode_agent_memory_query(r: &AgentMemoryQueryRequest) -> Result<Vec<u8>, Error> {
    encode(&query_dto(r))
}
/// Decodes canonical exact-version caller data before any original-owner admission.
/// # Errors
/// Rejects size, unknown/duplicate fields, versions, declaration, clock, ID and keywords.
pub fn decode_agent_memory_query(bytes: &[u8]) -> Result<AgentMemoryQueryRequest, Error> {
    query_domain(strict(bytes)?)
}
fn exclusions_dto(c: MemoryExclusions) -> Result<dto::MemoryQueryExclusions, Error> {
    let n = |v: usize| u32::try_from(v).map_err(|_| Error::Capacity);
    Ok(dto::MemoryQueryExclusions {
        task_scope: n(c.task_scope)?,
        conditions: n(c.conditions)?,
        expired: n(c.expired)?,
        clock_uncertain: n(c.clock_uncertain)?,
        source_missing: n(c.source_missing)?,
        source_corrupt: n(c.source_corrupt)?,
        source_unchecked: n(c.source_unchecked)?,
        keywords: n(c.keywords)?,
    })
}
fn exclusions_domain(c: dto::MemoryQueryExclusions) -> Result<MemoryExclusions, Error> {
    let n = |v: u32| usize::try_from(v).map_err(|_| Error::Capacity);
    Ok(MemoryExclusions {
        task_scope: n(c.task_scope)?,
        conditions: n(c.conditions)?,
        expired: n(c.expired)?,
        clock_uncertain: n(c.clock_uncertain)?,
        source_missing: n(c.source_missing)?,
        source_corrupt: n(c.source_corrupt)?,
        source_unchecked: n(c.source_unchecked)?,
        keywords: n(c.keywords)?,
    })
}
fn health_dto(h: AgentMemoryReadHealth) -> dto::MemoryQueryHealth {
    match h {
        AgentMemoryReadHealth::Available => dto::MemoryQueryHealth::Available,
        AgentMemoryReadHealth::Degraded => dto::MemoryQueryHealth::Degraded,
        AgentMemoryReadHealth::StorageUnavailable => dto::MemoryQueryHealth::StorageUnavailable,
        AgentMemoryReadHealth::SourceUnavailable => dto::MemoryQueryHealth::SourceUnavailable,
        AgentMemoryReadHealth::CapacityUnavailable => dto::MemoryQueryHealth::CapacityUnavailable,
    }
}
fn health_domain(h: i32) -> Result<AgentMemoryReadHealth, Error> {
    match dto::MemoryQueryHealth::try_from(h).map_err(|_| Error::Invalid)? {
        dto::MemoryQueryHealth::Available => Ok(AgentMemoryReadHealth::Available),
        dto::MemoryQueryHealth::Degraded => Ok(AgentMemoryReadHealth::Degraded),
        dto::MemoryQueryHealth::StorageUnavailable => Ok(AgentMemoryReadHealth::StorageUnavailable),
        dto::MemoryQueryHealth::SourceUnavailable => Ok(AgentMemoryReadHealth::SourceUnavailable),
        dto::MemoryQueryHealth::CapacityUnavailable => {
            Ok(AgentMemoryReadHealth::CapacityUnavailable)
        }
        dto::MemoryQueryHealth::Unspecified => Err(Error::Invalid),
    }
}
fn response_dto(r: &AgentMemoryQueryResponse) -> Result<dto::MemoryQueryResponse, Error> {
    let archive = r
        .hits()
        .map(|s| {
            MemoryArchive::new(s.clone())
                .encode()
                .map_err(Error::Archive)
        })
        .transpose()?;
    if archive
        .as_ref()
        .is_some_and(|b| b.len() > MAX_AGENT_MEMORY_QUERY_BYTES)
    {
        return Err(Error::Capacity);
    }
    Ok(dto::MemoryQueryResponse {
        version: AGENT_MEMORY_QUERY_VERSION,
        request: Some(query_dto(r.request())),
        principal_id: id(r.scope().principal().as_u128()),
        robot_id: id(r.scope().robot().get()),
        ordinal: u32::from(r.ordinal()),
        query_ordinal: u32::from(r.query_ordinal()),
        completed_at: Some(encode_timestamp(r.completed_at())),
        wall_elapsed_nanos: u64::try_from(r.wall_elapsed().as_nanos())
            .map_err(|_| Error::Capacity)?,
        conditions: r.conditions().map(|c| dto::MemoryQueryConditions {
            body_version: c.body().get(),
            skill_revision: c.skill().get(),
        }),
        retention_now: r.retention_now().map(encode_timestamp),
        health: health_dto(r.health()) as i32,
        historical_hits_archive: archive,
        omitted_count: u32::try_from(r.omitted_count()).map_err(|_| Error::Capacity)?,
        exclusions: Some(exclusions_dto(r.exclusions())?),
    })
}
fn response_domain(r: dto::MemoryQueryResponse) -> Result<AgentMemoryQueryResponse, Error> {
    version(r.version)?;
    let conditions = r
        .conditions
        .map(|c| {
            MemoryConditions::new(
                StateVersion::new(c.body_version),
                SkillRevision::new(c.skill_revision).map_err(|_| Error::Invalid)?,
            )
            .map_err(Error::Contract)
        })
        .transpose()?;
    let hits = r
        .historical_hits_archive
        .map(|bytes| {
            MemoryArchive::decode_query_hits(&bytes)
                .map(|a| a.snapshot().clone())
                .map_err(Error::Archive)
        })
        .transpose()?;
    let scope = MemoryScope::new(
        PrincipalId::from_u128(parse_id(&r.principal_id, "principal_id").map_err(Error::Protocol)?),
        RobotId::new(parse_id(&r.robot_id, "robot_id").map_err(Error::Protocol)?)?,
    )?;
    AgentMemoryQueryResponse::new(
        query_domain(required(r.request, "request").map_err(Error::Protocol)?)?,
        scope,
        AgentMemoryReadCompletion {
            ordinal: u16::try_from(r.ordinal).map_err(|_| Error::Capacity)?,
            query_ordinal: u16::try_from(r.query_ordinal).map_err(|_| Error::Capacity)?,
            completed_at: decode_timestamp(
                &required(r.completed_at, "completed_at").map_err(Error::Protocol)?,
            )
            .map_err(Error::Protocol)?,
            wall_elapsed: Duration::from_nanos(r.wall_elapsed_nanos),
            conditions,
            retention_now: r
                .retention_now
                .map(|t| decode_timestamp(&t).map_err(Error::Protocol))
                .transpose()?,
            health: health_domain(r.health)?,
            hits,
            omitted: usize::try_from(r.omitted_count).map_err(|_| Error::Capacity)?,
            exclusions: exclusions_domain(
                required(r.exclusions, "exclusions").map_err(Error::Protocol)?,
            )?,
        },
    )
}
/// Encodes a bounded historical receipt, including exact original source references.
/// # Errors
/// Refuses nested or complete body capacity; never truncates history to fit.
pub fn encode_agent_memory_response(r: &AgentMemoryQueryResponse) -> Result<Vec<u8>, Error> {
    encode(&response_dto(r)?)
}
/// Decodes closed exact-version history; does not authenticate assertions or recheck bytes.
/// # Errors
/// Rejects wire size/canonicality, unknown fields/enums, nested ninth hits/tombstones,
/// foreign/ineligible records and inconsistent health, scan counts or original deadlines.
pub fn decode_agent_memory_response(bytes: &[u8]) -> Result<AgentMemoryQueryResponse, Error> {
    let response = response_domain(strict(bytes)?)?;
    if encode_agent_memory_response(&response)? != bytes {
        return Err(Error::Noncanonical);
    }
    Ok(response)
}
fn rejection_dto(c: AgentMemoryRejectionCode) -> dto::MemoryQueryRejectionCode {
    match c {
        AgentMemoryRejectionCode::Binding => dto::MemoryQueryRejectionCode::Binding,
        AgentMemoryRejectionCode::Expired => dto::MemoryQueryRejectionCode::Expired,
        AgentMemoryRejectionCode::Closed => dto::MemoryQueryRejectionCode::Closed,
        AgentMemoryRejectionCode::Exhausted => dto::MemoryQueryRejectionCode::Exhausted,
        AgentMemoryRejectionCode::ConditionsChanged => {
            dto::MemoryQueryRejectionCode::ConditionsChanged
        }
        AgentMemoryRejectionCode::Capacity => dto::MemoryQueryRejectionCode::Capacity,
        AgentMemoryRejectionCode::Invalid => dto::MemoryQueryRejectionCode::Invalid,
    }
}
fn rejection_domain(c: i32) -> Result<AgentMemoryRejectionCode, Error> {
    match dto::MemoryQueryRejectionCode::try_from(c).map_err(|_| Error::Invalid)? {
        dto::MemoryQueryRejectionCode::Binding => Ok(AgentMemoryRejectionCode::Binding),
        dto::MemoryQueryRejectionCode::Expired => Ok(AgentMemoryRejectionCode::Expired),
        dto::MemoryQueryRejectionCode::Closed => Ok(AgentMemoryRejectionCode::Closed),
        dto::MemoryQueryRejectionCode::Exhausted => Ok(AgentMemoryRejectionCode::Exhausted),
        dto::MemoryQueryRejectionCode::ConditionsChanged => {
            Ok(AgentMemoryRejectionCode::ConditionsChanged)
        }
        dto::MemoryQueryRejectionCode::Capacity => Ok(AgentMemoryRejectionCode::Capacity),
        dto::MemoryQueryRejectionCode::Invalid => Ok(AgentMemoryRejectionCode::Invalid),
        dto::MemoryQueryRejectionCode::Unspecified => Err(Error::Invalid),
    }
}
fn rejected_dto(r: &AgentMemoryQueryRejected) -> Result<dto::MemoryQueryRejected, Error> {
    Ok(dto::MemoryQueryRejected {
        version: AGENT_MEMORY_QUERY_VERSION,
        request: Some(query_dto(r.request())),
        rejected_at: Some(encode_timestamp(r.at())),
        code: rejection_dto(r.code()) as i32,
        wall_elapsed_nanos: r
            .wall_elapsed()
            .map(|d| u64::try_from(d.as_nanos()).map_err(|_| Error::Capacity))
            .transpose()?,
        charge: r.charge().map(|(m, q)| dto::MemoryQueryCharge {
            ordinal: u32::from(m),
            query_ordinal: u32::from(q),
        }),
    })
}
/// Encodes explicit rejection and any already-burned original query charge.
/// # Errors
/// Refuses encoded capacity; rejection never refunds admission or asserts stopped/complete.
pub fn encode_agent_memory_rejected(r: &AgentMemoryQueryRejected) -> Result<Vec<u8>, Error> {
    encode(&rejected_dto(r)?)
}
/// Decodes original-clock rejection without requiring a now-expired task to be live.
/// # Errors
/// Rejects versions/canonicality, clocks, unknown reasons and impossible ordinal claims.
pub fn decode_agent_memory_rejected(bytes: &[u8]) -> Result<AgentMemoryQueryRejected, Error> {
    let r: dto::MemoryQueryRejected = strict(bytes)?;
    version(r.version)?;
    let charge = r
        .charge
        .map(|c| {
            Ok::<_, Error>((
                u16::try_from(c.ordinal).map_err(|_| Error::Capacity)?,
                u16::try_from(c.query_ordinal).map_err(|_| Error::Capacity)?,
            ))
        })
        .transpose()?;
    let rejection = AgentMemoryQueryRejected::new(
        query_domain(required(r.request, "request").map_err(Error::Protocol)?)?,
        decode_timestamp(&required(r.rejected_at, "rejected_at").map_err(Error::Protocol)?)
            .map_err(Error::Protocol)?,
        rejection_domain(r.code)?,
        charge,
    )?;
    match r.wall_elapsed_nanos {
        Some(n) => rejection.with_wall_elapsed(Duration::from_nanos(n)),
        None => Ok(rejection),
    }
}
