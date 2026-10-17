//! Trusted idle simulation capture and bounded source inspection; no model/control work.
use super::super::{AutonomousSim, OwnerError, STATE_TTL, setup};
use kinetra_agent::{
    AgentContextMemoryInput, AgentContextProfile, AgentContextQueries, AgentContextReadAdmission,
    AgentContextViews, AgentContextWireRead, AgentTaskBinding,
};
use kinetra_core::{
    CapabilityEvidence, CapabilityId, ConfigurationRevision, ContextCapability,
    ContextConfigurationRequirement, ContextId, ContextRobotState, Device, LifecycleState,
    MemoryConditions, MemoryScope, OperatingMode, RobotId, StateSnapshot, StateSourceId,
    StateVersion, Timestamp, WorldEntitySelection, WorldSceneRevision,
};
use kinetra_protocol::{
    AgentContextQueryRequest, ContextQueryArchive, ContextQueryOutcome,
    encode_agent_task_declaration,
};

pub(super) struct Queries {
    inner: AgentContextQueries,
    scope: MemoryScope,
}

impl Queries {
    pub(super) const fn scope(&self) -> MemoryScope {
        self.scope
    }
}

/// Operator-only binding; no command/model argument selects or changes logical robot scope.
pub(super) fn take_robot(arguments: &mut Vec<String>) -> Result<Option<RobotId>, OwnerError> {
    let Some(index) = arguments.iter().position(|v| v == "--context-robot") else {
        return Ok(None);
    };
    let raw = arguments.get(index + 1).ok_or(OwnerError::Scope)?;
    if raw.len() != 32
        || !raw
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(OwnerError::Scope);
    }
    let value = u128::from_str_radix(raw, 16).map_err(|_| OwnerError::Scope)?;
    let robot = setup::build("operator logical robot", RobotId::new(value))?;
    arguments.drain(index..=index + 1);
    Ok(Some(robot))
}
pub(super) fn bind(
    owner: &AutonomousSim,
    robot: RobotId,
    at: Timestamp,
) -> Result<Queries, OwnerError> {
    let original = owner.task.declaration();
    let bytes = encode_agent_task_declaration(original);
    let binding = setup::build(
        "original context binding",
        AgentTaskBinding::new(original.identity(), &bytes, at),
    )?;
    let scope = setup::build(
        "operator context scope",
        MemoryScope::new(original.identity().principal(), robot),
    )?;
    Ok(Queries {
        inner: setup::build(
            "original context queries",
            AgentContextQueries::new(&binding, scope),
        )?,
        scope,
    })
}
/// Charges before actual device feedback capture. World publications are never renewed here.
/// Only idle ordinary work may call this; an active control owner is refused before capture.
pub(super) fn capture(
    queries: &Queries,
    owner: &mut AutonomousSim,
    id: ContextId,
    now: &impl Fn() -> Timestamp,
    evidence: Option<&super::super::evidence::EvidenceCapture>,
) -> Result<ContextQueryArchive, OwnerError> {
    let profile = profile(owner, None);
    let read = match admit(queries, owner, id, profile, now)? {
        AgentContextReadAdmission::Admitted(read) => *read,
        AgentContextReadAdmission::Rejected(reason) => {
            return Ok(ContextQueryArchive::new(ContextQueryOutcome::Rejected(
                reason,
            )));
        }
    };
    finish(
        queries,
        owner,
        Completion {
            read,
            profile,
            retention_now: None,
            memory: AgentContextMemoryInput::NotRequested,
        },
        now,
        evidence,
    )
}

pub(super) fn profile(
    owner: &AutonomousSim,
    conditions: Option<MemoryConditions>,
) -> AgentContextProfile {
    AgentContextProfile {
        conditions,
        control_frame: owner.profile.control_frame(),
        minimum_confidence: owner.profile.minimum_confidence(),
        scene_revision: WorldSceneRevision::new(owner.world_version),
    }
}
pub(super) fn admit(
    queries: &Queries,
    owner: &mut AutonomousSim,
    id: ContextId,
    profile: AgentContextProfile,
    now: &impl Fn() -> Timestamp,
) -> Result<AgentContextReadAdmission, OwnerError> {
    if owner.active.is_some() {
        return Err(OwnerError::Scope);
    }
    let request = setup::build(
        "original context request",
        AgentContextQueryRequest::new(id, owner.task.declaration().clone(), now()),
    )?;
    setup::build(
        "original context admission",
        queries
            .inner
            .begin_request(&mut owner.task, request, profile, now()),
    )
}
pub(super) struct Completion<'a> {
    pub(super) read: AgentContextWireRead,
    pub(super) profile: AgentContextProfile,
    pub(super) retention_now: Option<Timestamp>,
    pub(super) memory: AgentContextMemoryInput<'a>,
}
pub(super) fn finish(
    queries: &Queries,
    owner: &mut AutonomousSim,
    completion: Completion<'_>,
    now: &impl Fn() -> Timestamp,
    evidence: Option<&super::super::evidence::EvidenceCapture>,
) -> Result<ContextQueryArchive, OwnerError> {
    if owner.active.is_some() {
        return Err(OwnerError::Scope);
    }
    let Completion {
        read,
        profile,
        retention_now,
        memory,
    } = completion;
    let id = read.request().context_id();
    let receipts: super::super::evidence::ContextReceipts = evidence
        .map(|recording| recording.context_receipts(owner, queries.scope))
        .transpose()?
        .unwrap_or_default();
    let feedback = owner.feedback(now())?;
    owner.state_version = owner
        .state_version
        .checked_add(1)
        .ok_or(OwnerError::Scope)?;
    let robot = setup::build(
        "captured original feedback",
        StateSnapshot::with_ttl(
            feedback,
            StateVersion::new(owner.state_version),
            StateSourceId::from_u128(owner.id(13)),
            feedback.observed_at(),
            STATE_TTL,
        ),
    )?;
    let world = owner.entities().map(|id| {
        owner
            .catalog
            .get(id)
            .map(|record| WorldEntitySelection::new(record, profile.scene_revision))
            .ok_or(OwnerError::Scope)
    });
    let [a, b, c] = world;
    let world = if owner.world_version == 0 {
        Vec::new()
    } else {
        vec![a?, b?, c?]
    };
    let capabilities = [capability(owner, now())?];
    let outcome = setup::build(
        "bounded context completion",
        queries.inner.finish_request(
            read,
            &owner.task,
            AgentContextViews {
                id,
                conditions: profile.conditions,
                retention_now,
                control_frame: profile.control_frame,
                minimum_confidence: profile.minimum_confidence,
                scene_revision: profile.scene_revision,
                robot: Some(ContextRobotState::Motion(robot)),
                world: &world,
                capabilities: &capabilities,
                receipts: receipts.references(),
                receipt_sources: &receipts,
                bulk: &[],
                memory,
                conflicts: &[],
            },
            now(),
        ),
    )?;
    Ok(ContextQueryArchive::new(outcome))
}

fn capability(
    owner: &AutonomousSim,
    evaluated: Timestamp,
) -> Result<ContextCapability, OwnerError> {
    let descriptor = owner
        .capabilities
        .get(CapabilityId::from_u128(owner.id(15)))
        .ok_or(OwnerError::Scope)?;
    // Preserve actual local health; Sim advance_to updates its own health observation.
    // This projection never repairs or retimestamps old health evidence.
    let health = owner.device.health();
    let until = setup::build(
        "original health lifetime",
        health.observed_at().checked_add(STATE_TTL),
    )?;
    let evidence = setup::build(
        "captured capability evidence",
        CapabilityEvidence::new(
            health,
            LifecycleState::Running,
            OperatingMode::Autonomous,
            Some(ConfigurationRevision::new(1)),
            until,
        ),
    )?;
    setup::build(
        "captured capability",
        ContextCapability::new(
            setup::build(
                "captured availability",
                descriptor.evaluate(evidence, evaluated),
            )?,
            descriptor.required_lifecycle(),
            descriptor.required_mode(),
            if descriptor.requires_configuration() {
                ContextConfigurationRequirement::Required
            } else {
                ContextConfigurationRequirement::Optional
            },
        ),
    )
}

/// Keeps transport capacity refusal explicit, without truncating a packet or closing the owner.
/// The discarded complete response grants no new charge/delivery claim; its original request,
/// charged ordinal, completion time and measured wall interval remain in the refusal.
pub(super) fn bounded(archive: &ContextQueryArchive) -> Result<ContextQueryArchive, OwnerError> {
    if setup::build("complete Context transport size", archive.encode())?.len() <= 7_500 {
        return Ok(archive.clone());
    }
    let ContextQueryOutcome::Response(response) = archive.outcome() else {
        return Err(OwnerError::Scope);
    };
    let compact =
        kinetra_protocol::ContextArchive::compact(response.archive().recorded_packet().clone());
    if compact.encode().is_ok() {
        let compact = setup::build(
            "complete compact Context response",
            kinetra_protocol::AgentContextQueryResponse::new(
                response.request().clone(),
                response.ordinal(),
                response.wall_elapsed(),
                compact,
            ),
        )?;
        let candidate = ContextQueryArchive::new(ContextQueryOutcome::Response(Box::new(compact)));
        if setup::build(
            "complete compact Context transport size",
            candidate.encode(),
        )?
        .len()
            <= 7_500
        {
            return Ok(candidate);
        }
    }
    let rejected = setup::build(
        "Context local transport capacity refusal",
        kinetra_protocol::AgentContextQueryRejected::new(
            response.request().clone(),
            response.archive().recorded_packet().assembled_at(),
            kinetra_protocol::AgentContextRejectionCode::Capacity,
            Some(response.ordinal()),
            Some(response.wall_elapsed()),
        ),
    )?;
    Ok(ContextQueryArchive::new(ContextQueryOutcome::Rejected(
        Box::new(rejected),
    )))
}

/// Complete canonical historical bytes in the existing finite local response; never truncated.
pub(super) fn response(archive: &ContextQueryArchive) -> Result<String, OwnerError> {
    use std::fmt::Write;
    let bytes = setup::build("context response record", archive.encode())?;
    // The line/command journal has a separate 16 KiB ceiling; refuse before writing.
    if bytes.len() > 7_500 {
        return Err(OwnerError::Scope);
    }
    let mut hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(hex, "{byte:02x}").map_err(|_| OwnerError::Scope)?;
    }
    Ok(format!(
        "{{\"context_query_archive_hex\":\"{hex}\",\"historical_record\":true,\"execution_authority\":false}}"
    ))
}

#[cfg(test)]
#[path = "brain_context_capture_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "context_receipt_capture_tests.rs"]
mod receipt_tests;
