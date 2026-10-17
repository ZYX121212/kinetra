//! Model proposals bind to original SDK state, never model-supplied coordinates.
use crate::{OpenAiError, ToolArguments, ToolCall};
use kinetra_agent::AgentStateResponse;
use kinetra_core::{CorrelationId, InvocationId, SessionId, Timestamp};
use kinetra_protocol::{
    AgentCapabilitySnapshot, AgentInvocationArguments, AgentInvocationRequest, AgentSkillArguments,
};

/// Local integration-owned call identity and immutable time budget, not authority.
#[derive(Debug, Clone, Copy)]
pub struct WorldInvocationScope {
    session: SessionId,
    invocation: InvocationId,
    correlation: CorrelationId,
    requested_at: Timestamp,
    deadline: Timestamp,
}
impl WorldInvocationScope {
    /// Retains trusted local identities and decision time for later SDK validation.
    ///
    /// # Errors
    /// Rejects zero identities or empty/non-comparable time windows. Callers must
    /// derive the deadline from the original task, source and session budgets.
    pub fn new(
        session: SessionId,
        invocation: InvocationId,
        correlation: CorrelationId,
        requested_at: Timestamp,
        deadline: Timestamp,
    ) -> Result<Self, OpenAiError> {
        if session.as_u128() == 0
            || invocation.as_u128() == 0
            || deadline
                .checked_duration_since(requested_at)
                .map_err(|_| OpenAiError::InvalidTool)?
                .is_zero()
        {
            return Err(OpenAiError::InvalidTool);
        }
        Ok(Self {
            session,
            invocation,
            correlation,
            requested_at,
            deadline,
        })
    }
}
impl ToolCall {
    /// Binds an entity-only model proposal to original public discovery and state.
    ///
    /// The model cannot supply invocation identity, coordinates, principal,
    /// permissions or deadline. Local admission and the owner still recheck
    /// current state, calibration, lease and both safety stages on execution.
    /// This returns a request, not acceptance, dispatch or a physical receipt.
    ///
    /// # Errors
    /// Rejects foreign contexts, undiscovered skill/revision/route, incompatible
    /// frame/confidence, delayed stale selection and invalid SDK request budgets.
    pub fn bind_world_move_to(
        &self,
        context_id: CorrelationId,
        state: &AgentStateResponse,
        capabilities: &AgentCapabilitySnapshot,
        scope: WorldInvocationScope,
    ) -> Result<AgentInvocationRequest, OpenAiError> {
        let ToolArguments::InvokeSkill {
            context_id: expected,
            skill_id,
            entity_id,
            skill_revision,
            scene_revision,
            state_version,
        } = self.arguments()
        else {
            return Err(OpenAiError::InvalidTool);
        };
        if *expected != context_id {
            return Err(OpenAiError::ToolIdentity);
        }
        let skill = capabilities
            .skills()
            .iter()
            .find(|s| s.skill_id() == *skill_id && s.revision() == *skill_revision)
            .ok_or(OpenAiError::InvalidTool)?;
        let Some(AgentSkillArguments::WorldMoveTo(profile)) = capabilities.arguments_for(*skill_id)
        else {
            return Err(OpenAiError::InvalidTool);
        };
        let selection = state
            .select_world_entity_at(
                scope.session,
                *scene_revision,
                *entity_id,
                *state_version,
                scope.requested_at,
            )
            .map_err(OpenAiError::WorldSelection)?;
        if selection.record().geometry().pose().frame() != profile.control_frame()
            || selection.record().confidence().get() < profile.minimum_confidence().get()
        {
            return Err(OpenAiError::InvalidTool);
        }
        AgentInvocationRequest::new(
            scope.session,
            scope.invocation,
            scope.correlation,
            skill.skill_id(),
            skill.revision(),
            scope.requested_at,
            scope.deadline,
            AgentInvocationArguments::WorldMoveTo(selection),
        )
        .map_err(OpenAiError::AgentProtocol)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AllowedTools, ToolKind};
    use kinetra_agent::{AgentState, AgentStateQuery, AgentWorldScene};
    use kinetra_core::*;
    use kinetra_protocol::{AgentWorldMotionProfile, CapabilityManifestSnapshot};
    fn time(n: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), n)
    }
    fn state() -> AgentStateResponse {
        let record = WorldEntityRecord::new(
            WorldEntityId::from_u128(3),
            WorldEntityClass::Landmark,
            WorldEntityGeometry::point(
                PlanarPose::new(FrameId::from_u128(5), 2.0, 0.0, 0.0).expect("pose"),
            ),
            WorldEntityConfidence::new(0.9).expect("confidence"),
            StateVersion::new(1),
            StateSourceId::from_u128(6),
            time(10),
            time(110),
        )
        .expect("record");
        AgentStateResponse::new(
            SessionId::from_u128(7),
            AgentStateQuery::WorldScene,
            time(20),
            AgentState::WorldScene(
                AgentWorldScene::new(WorldSceneRevision::new(3), time(20), &[record])
                    .expect("scene"),
            ),
        )
        .expect("response")
    }
    fn capabilities() -> AgentCapabilitySnapshot {
        let cap = CapabilityDescriptor::new(
            CapabilityId::from_u128(9),
            DeviceId::from_u128(10),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            false,
        );
        let skill = SkillDescriptor::new(
            SkillId::from_u128(2),
            SkillRevision::new(1).expect("revision"),
            &[cap.capability_id()],
            SkillRequirementLimit::new(1).expect("limit"),
            CancellationSupport::Supported,
        )
        .expect("skill");
        AgentCapabilitySnapshot::from_manifest(
            &CapabilityManifestSnapshot::new(&[cap], std::slice::from_ref(&skill))
                .expect("manifest"),
        )
        .with_skill_arguments(&[(
            skill.skill_id(),
            AgentSkillArguments::WorldMoveTo(
                AgentWorldMotionProfile::new(
                    FrameId::from_u128(5),
                    WorldEntityConfidence::new(0.8).expect("threshold"),
                )
                .expect("profile"),
            ),
        )])
        .expect("route")
    }
    fn call() -> ToolCall {
        AllowedTools::new(&[ToolKind::InvokeSkill]).expect("tools").parse("invoke_skill",&serde_json::json!({"context_id":format!("{:032x}",1),"skill_id":format!("{:032x}",2),"entity_id":format!("{:032x}",3),"skill_revision":1,"scene_revision":3,"state_version":1}).to_string(),"call_fixture").expect("typed model proposal")
    }
    fn scope(at: u64, deadline: u64) -> WorldInvocationScope {
        WorldInvocationScope::new(
            SessionId::from_u128(7),
            InvocationId::from_u128(8),
            CorrelationId::new(9).expect("correlation"),
            time(at),
            time(deadline),
        )
        .expect("local budget")
    }
    #[test]
    fn model_proposal_binds_original_sdk_selection_and_local_identity_only() {
        let state = state();
        let capabilities = capabilities();
        let request = call()
            .bind_world_move_to(
                CorrelationId::new(1).expect("context"),
                &state,
                &capabilities,
                scope(100, 109),
            )
            .expect("fresh request");
        assert_eq!(request.invocation_id(), InvocationId::from_u128(8));
        assert_eq!(request.requested_at(), time(100));
        assert_eq!(request.deadline(), time(109));
        let AgentInvocationArguments::WorldMoveTo(selection) = request.arguments() else {
            panic!("World argument");
        };
        assert_eq!(selection.record().observed_at(), time(10));
        assert_eq!(selection.record().valid_until(), time(110));
        assert_eq!(
            selection.record().geometry().pose().x_meters().to_bits(),
            2.0_f64.to_bits()
        );
    }
    #[test]
    fn non_landmark_classes_remain_rejected_by_the_original_domain_contract() {
        let original = state();
        let AgentState::WorldScene(scene) = original.state() else {
            panic!("scene");
        };
        let record = scene.entity(WorldEntityId::from_u128(3)).expect("entity");
        for class in [
            WorldEntityClass::Object,
            WorldEntityClass::Human,
            WorldEntityClass::Obstacle,
        ] {
            let changed = WorldEntityRecord::new(
                record.entity_id(),
                class,
                record.geometry(),
                record.confidence(),
                record.version(),
                record.source(),
                record.observed_at(),
                record.valid_until(),
            )
            .expect("class fixture");
            let state = AgentStateResponse::new(
                original.session_id(),
                AgentStateQuery::WorldScene,
                original.at(),
                AgentState::WorldScene(
                    AgentWorldScene::new(scene.scene_revision(), original.at(), &[changed])
                        .expect("scene"),
                ),
            )
            .expect("response");
            assert!(matches!(
                call().bind_world_move_to(
                    CorrelationId::new(1).expect("context"),
                    &state,
                    &capabilities(),
                    scope(100, 109)
                ),
                Err(OpenAiError::AgentProtocol(_))
            ));
        }
    }
    #[test]
    fn foreign_context_session_stale_read_or_extended_budget_cannot_bind() {
        let state = state();
        let capabilities = capabilities();
        let call = call();
        let id = CorrelationId::new(1).expect("context");
        assert!(matches!(
            call.bind_world_move_to(
                CorrelationId::new(2).expect("other"),
                &state,
                &capabilities,
                scope(100, 109)
            ),
            Err(OpenAiError::ToolIdentity)
        ));
        assert!(matches!(
            call.bind_world_move_to(id, &state, &capabilities, scope(110, 111)),
            Err(OpenAiError::WorldSelection(_))
        ));
        assert!(matches!(
            call.bind_world_move_to(id, &state, &capabilities, scope(100, 111)),
            Err(OpenAiError::AgentProtocol(_))
        ));
        let foreign = WorldInvocationScope::new(
            SessionId::from_u128(99),
            InvocationId::from_u128(8),
            CorrelationId::new(9).expect("correlation"),
            time(100),
            time(109),
        )
        .expect("scope");
        assert!(matches!(
            call.bind_world_move_to(id, &state, &capabilities, foreign),
            Err(OpenAiError::WorldSelection(_))
        ));
        let unrouted = capabilities.with_skill_arguments(&[]).expect("no route");
        assert!(matches!(
            call.bind_world_move_to(id, &state, &unrouted, scope(100, 109)),
            Err(OpenAiError::InvalidTool)
        ));
    }
}
