//! Side-effect-free World motion skill and immutable trusted-path bridge.

use super::{CapabilityRegistry, MotionSkillBridgeError};
use crate::{WorldMotionPreconditionError, WorldMotionProfile};
use kinetra_core::{
    CapabilityAvailability, DeviceId, IntentProposal, IntentProposalError, Skill, SkillContext,
    SkillDescriptor, TimeError, Timestamp, WorldEntitySelection, WorldMotionIntent,
    WorldMotionIntentError,
};
use std::{error::Error, fmt};

/// Complete World selection submitted to the distinct `world_move_to` skill.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldMotionSkillInvocation {
    selection: WorldEntitySelection,
}
impl WorldMotionSkillInvocation {
    /// Captures a selection without replacing geometry or refreshing validity.
    #[must_use]
    pub const fn new(selection: WorldEntitySelection) -> Self {
        Self { selection }
    }
    /// Returns the exact selected entity and read revision.
    #[must_use]
    pub const fn selection(self) -> WorldEntitySelection {
        self.selection
    }
}

/// A distinct World motion skill; proposes no actuator command or permit.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldMoveToSkill {
    descriptor: SkillDescriptor,
    profile: WorldMotionProfile,
}
impl WorldMoveToSkill {
    /// Creates immutable discovery metadata and a trusted configured profile.
    #[must_use]
    pub const fn new(descriptor: SkillDescriptor, profile: WorldMotionProfile) -> Self {
        Self {
            descriptor,
            profile,
        }
    }
}
impl Skill for WorldMoveToSkill {
    type Invocation = WorldMotionSkillInvocation;
    type Intent = WorldMotionIntent;
    type Error = WorldMotionSkillError;
    fn descriptor(&self) -> &SkillDescriptor {
        &self.descriptor
    }
    fn propose(
        &self,
        invocation: &Self::Invocation,
        context: SkillContext,
    ) -> Result<IntentProposal<Self::Intent>, Self::Error> {
        let intent = WorldMotionIntent::new(invocation.selection())
            .map_err(WorldMotionSkillError::Intent)?;
        self.profile
            .validate_intent(intent, context.availability().evaluated_at())
            .map_err(WorldMotionSkillError::Precondition)?;
        validate_deadline(
            context.deadline(),
            intent.selection().record().valid_until(),
        )?;
        validate_capability_deadline(context.deadline(), context.availability())?;
        context
            .propose(
                &self.descriptor,
                intent,
                context.availability().evaluated_at(),
            )
            .map_err(WorldMotionSkillError::Proposal)
    }
}

fn validate_deadline(
    deadline: Timestamp,
    valid_until: Timestamp,
) -> Result<(), WorldMotionSkillError> {
    valid_until
        .checked_duration_since(deadline)
        .map_err(|error| match error {
            TimeError::BeforeStart { .. } => WorldMotionSkillError::SelectionDeadlineExtended,
            other => WorldMotionSkillError::InvalidDeadline(other),
        })?;
    Ok(())
}

fn validate_capability_deadline(
    deadline: Timestamp,
    availability: CapabilityAvailability,
) -> Result<(), WorldMotionSkillError> {
    if let Some(evidence) = availability.evidence() {
        evidence
            .valid_until()
            .checked_duration_since(deadline)
            .map_err(|error| match error {
                TimeError::BeforeStart { .. } => WorldMotionSkillError::CapabilityDeadlineExtended,
                other => WorldMotionSkillError::InvalidDeadline(other),
            })?;
    }
    Ok(())
}

/// Immutable World proposal and registered execution scope retained by the bridge.
///
/// No method converts this value to a coordinate motion request. Admission and
/// owner command/verification checks must retain and revalidate the selection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldMotionSkillRequest {
    proposal: IntentProposal<WorldMotionIntent>,
    requested_at: Timestamp,
    device_id: DeviceId,
}
impl WorldMotionSkillRequest {
    /// Returns the complete typed proposal and all causal/authority identities.
    #[must_use]
    pub const fn proposal(self) -> IntentProposal<WorldMotionIntent> {
        self.proposal
    }
    /// Returns the owner request instant without refreshing selected evidence.
    #[must_use]
    pub const fn requested_at(self) -> Timestamp {
        self.requested_at
    }
    /// Returns the runtime scope derived from the registered capability.
    #[must_use]
    pub const fn device_id(self) -> DeviceId {
        self.device_id
    }
}

/// Stateless bridge retaining complete World intent and deriving registered scope.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WorldMotionSkillBridge;
impl WorldMotionSkillBridge {
    /// Binds the proposal to a currently registered capability and request time.
    ///
    /// This checks temporal eligibility and static profile, not current catalog
    /// membership, authority or safety. It grants no execution permit.
    ///
    /// # Errors
    ///
    /// Rejects expired/extended/incomparable evidence, unavailable capability,
    /// invalid profile or unregistered capability without changing any registry.
    pub fn bridge(
        proposal: IntentProposal<WorldMotionIntent>,
        capabilities: &CapabilityRegistry,
        profile: WorldMotionProfile,
        requested_at: Timestamp,
    ) -> Result<WorldMotionSkillRequest, WorldMotionSkillBridgeError> {
        requested_at
            .checked_duration_since(proposal.proposed_at())
            .map_err(|error| {
                WorldMotionSkillBridgeError::Scope(MotionSkillBridgeError::InvalidRequestTime(
                    error,
                ))
            })?;
        if requested_at.as_nanos() >= proposal.deadline().as_nanos() {
            return Err(WorldMotionSkillBridgeError::Scope(
                MotionSkillBridgeError::ProposalDeadlineReached,
            ));
        }
        validate_deadline(
            proposal.deadline(),
            proposal.intent().selection().record().valid_until(),
        )
        .map_err(WorldMotionSkillBridgeError::Skill)?;
        validate_capability_deadline(proposal.deadline(), proposal.availability())
            .map_err(WorldMotionSkillBridgeError::Skill)?;
        profile
            .validate_intent(*proposal.intent(), requested_at)
            .map_err(|error| {
                WorldMotionSkillBridgeError::Skill(WorldMotionSkillError::Precondition(error))
            })?;
        proposal
            .availability()
            .require_available_at(requested_at)
            .map_err(|error| {
                WorldMotionSkillBridgeError::Scope(MotionSkillBridgeError::CapabilityUnavailable(
                    error,
                ))
            })?;
        let descriptor = capabilities.get(proposal.capability_id()).ok_or(
            WorldMotionSkillBridgeError::Scope(MotionSkillBridgeError::CapabilityNotRegistered(
                proposal.capability_id(),
            )),
        )?;
        Ok(WorldMotionSkillRequest {
            proposal,
            requested_at,
            device_id: descriptor.device_id(),
        })
    }
}

/// Failure to propose a World-bound skill intent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldMotionSkillError {
    /// Unsupported class or geometry.
    Intent(WorldMotionIntentError),
    /// Invalid time, frame or confidence at proposal time.
    Precondition(WorldMotionPreconditionError),
    /// The invocation deadline extends the selected record's exclusive validity.
    SelectionDeadlineExtended,
    /// The invocation deadline extends capability validity.
    CapabilityDeadlineExtended,
    /// Deadline clock is incoherent with selected evidence.
    InvalidDeadline(TimeError),
    /// Semantic context or descriptor does not match the proposal.
    Proposal(IntentProposalError),
}
impl fmt::Display for WorldMotionSkillError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "World skill rejected: {self:?}")
    }
}
impl Error for WorldMotionSkillError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Intent(e) => Some(e),
            Self::Precondition(e) => Some(e),
            Self::InvalidDeadline(e) => Some(e),
            Self::Proposal(e) => Some(e),
            Self::SelectionDeadlineExtended | Self::CapabilityDeadlineExtended => None,
        }
    }
}
/// Failure to retain a World proposal for trusted admission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldMotionSkillBridgeError {
    /// Capability registration, request timing or availability rejected the scope.
    Scope(MotionSkillBridgeError),
    /// World profile or exclusive validity rejected the proposal.
    Skill(WorldMotionSkillError),
}
impl fmt::Display for WorldMotionSkillBridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "World skill bridge rejected: {self:?}")
    }
}
impl Error for WorldMotionSkillBridgeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Scope(e) => Some(e),
            Self::Skill(e) => Some(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RegistryCapacity;
    use kinetra_core::{
        CancellationSupport, CapabilityDescriptor, CapabilityEvidence, CapabilityId, ClockDomain,
        ConfigurationRevision, ExecutionId, FrameId, Health, HealthStatus, IntentId, InvocationId,
        LifecycleState, OperatingMode, PlanarPose, PrincipalId, SessionId, SkillId,
        SkillRequirementLimit, SkillRevision, StateSourceId, StateVersion, WorldEntityClass,
        WorldEntityConfidence, WorldEntityGeometry, WorldEntityId, WorldEntityRecord,
        WorldSceneRevision,
    };
    const CAPABILITY: CapabilityId = CapabilityId::from_u128(1);
    const DEVICE: DeviceId = DeviceId::from_u128(2);

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("clock identity is non-zero"),
            nanos,
        )
    }

    fn revision() -> SkillRevision {
        SkillRevision::new(1).expect("test revision is non-zero")
    }

    fn descriptor() -> SkillDescriptor {
        SkillDescriptor::new(
            SkillId::from_u128(3),
            revision(),
            &[CAPABILITY],
            SkillRequirementLimit::new(1).expect("test limit is non-zero"),
            CancellationSupport::Supported,
        )
        .expect("test descriptor is valid")
    }

    fn registry() -> CapabilityRegistry {
        let mut registry =
            CapabilityRegistry::new(RegistryCapacity::new(1).expect("test capacity is non-zero"));
        registry
            .register(CapabilityDescriptor::new(
                CAPABILITY,
                DEVICE,
                LifecycleState::Running,
                OperatingMode::Autonomous,
                true,
            ))
            .expect("capability fits");
        registry
    }

    fn context(valid_until: u64, deadline: u64) -> SkillContext {
        let evidence = CapabilityEvidence::new(
            Health::new(HealthStatus::Healthy, time(10)),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            Some(ConfigurationRevision::new(1)),
            time(valid_until),
        )
        .expect("test evidence is coherent");
        let availability = registry()
            .evaluate(CAPABILITY, evidence, time(16))
            .expect("test evaluation is coherent");
        SkillContext::new(
            InvocationId::from_u128(4),
            ExecutionId::from_u128(5),
            IntentId::from_u128(6),
            SkillId::from_u128(3),
            revision(),
            PrincipalId::from_u128(7),
            SessionId::from_u128(8),
            CAPABILITY,
            time(15),
            time(deadline),
            availability,
        )
        .expect("test context is available")
    }

    fn profile() -> WorldMotionProfile {
        WorldMotionProfile::new(
            FrameId::from_u128(9),
            WorldEntityConfidence::new(0.8).expect("confidence"),
        )
    }
    fn invocation(expiry: u64) -> WorldMotionSkillInvocation {
        let record = WorldEntityRecord::new(
            WorldEntityId::from_u128(10),
            WorldEntityClass::Landmark,
            WorldEntityGeometry::point(
                PlanarPose::new(FrameId::from_u128(9), 1.0, 2.0, 0.5).expect("finite pose"),
            ),
            WorldEntityConfidence::new(0.9).expect("confidence"),
            StateVersion::new(3),
            StateSourceId::from_u128(11),
            time(10),
            time(expiry),
        )
        .expect("coherent record");
        WorldMotionSkillInvocation::new(WorldEntitySelection::new(
            record,
            WorldSceneRevision::new(4),
        ))
    }
    #[test]
    fn world_skill_and_bridge_preserve_selection_and_derive_scope() {
        let call = invocation(30);
        let proposal = WorldMoveToSkill::new(descriptor(), profile())
            .propose(&call, context(40, 30))
            .expect("inclusive deadline bound is coherent");
        let request = WorldMotionSkillBridge::bridge(proposal, &registry(), profile(), time(20))
            .expect("eligible request");
        assert_eq!(request.proposal(), proposal);
        assert_eq!(request.proposal().intent().selection(), call.selection());
        assert_eq!(request.device_id(), DEVICE);
        assert_eq!(request.proposal().execution_id(), ExecutionId::from_u128(5));
        assert_eq!(request.proposal().principal_id(), PrincipalId::from_u128(7));
        assert_eq!(request.proposal().session_id(), SessionId::from_u128(8));
        assert_eq!(request.requested_at(), time(20));
        assert_eq!(
            WorldMotionSkillBridge::bridge(proposal, &registry(), profile(), time(30)),
            Err(WorldMotionSkillBridgeError::Scope(
                MotionSkillBridgeError::ProposalDeadlineReached
            ))
        );
    }
    #[test]
    fn world_skill_rejects_extended_or_incomparable_deadlines() {
        let skill = WorldMoveToSkill::new(descriptor(), profile());
        assert_eq!(
            skill.propose(&invocation(29), context(40, 30)),
            Err(WorldMotionSkillError::SelectionDeadlineExtended)
        );
        assert_eq!(
            skill.propose(&invocation(40), context(29, 30)),
            Err(WorldMotionSkillError::CapabilityDeadlineExtended)
        );
        assert!(skill.propose(&invocation(30), context(30, 30)).is_ok());
        let foreign = Timestamp::from_nanos(ClockDomain::monotonic(2).expect("clock"), 30);
        assert!(matches!(
            validate_deadline(time(30), foreign),
            Err(WorldMotionSkillError::InvalidDeadline(_))
        ));
    }
    #[test]
    fn bridge_independently_rejects_direct_proposal_with_extended_validity() {
        for (expiry, capability_expiry, expected) in [
            (29, 40, WorldMotionSkillError::SelectionDeadlineExtended),
            (40, 29, WorldMotionSkillError::CapabilityDeadlineExtended),
        ] {
            let intent = WorldMotionIntent::new(invocation(expiry).selection()).expect("landmark");
            let proposal = context(capability_expiry, 30)
                .propose(&descriptor(), intent, time(16))
                .expect("generic semantic context does not enforce World deadlines");
            assert_eq!(
                WorldMotionSkillBridge::bridge(proposal, &registry(), profile(), time(20)),
                Err(WorldMotionSkillBridgeError::Skill(expected))
            );
        }
    }
    #[test]
    fn world_skill_bridge_rechecks_profile_clock_and_registration() {
        let proposal = WorldMoveToSkill::new(descriptor(), profile())
            .propose(&invocation(30), context(40, 30))
            .expect("proposal");
        let wrong_profile = WorldMotionProfile::new(
            FrameId::from_u128(12),
            WorldEntityConfidence::new(0.8).expect("confidence"),
        );
        assert!(matches!(
            WorldMotionSkillBridge::bridge(proposal, &registry(), wrong_profile, time(20)),
            Err(WorldMotionSkillBridgeError::Skill(
                WorldMotionSkillError::Precondition(
                    WorldMotionPreconditionError::FrameMismatch { .. }
                )
            ))
        ));
        let empty = CapabilityRegistry::new(RegistryCapacity::new(1).expect("capacity"));
        assert!(matches!(
            WorldMotionSkillBridge::bridge(proposal, &empty, profile(), time(20)),
            Err(WorldMotionSkillBridgeError::Scope(
                MotionSkillBridgeError::CapabilityNotRegistered(_)
            ))
        ));
        assert!(matches!(
            WorldMotionSkillBridge::bridge(proposal, &registry(), profile(), time(15)),
            Err(WorldMotionSkillBridgeError::Scope(
                MotionSkillBridgeError::InvalidRequestTime(_)
            ))
        ));
    }
    #[test]
    #[allow(clippy::too_many_lines)] // Five-event fixture and atomicity/causal assertions.
    fn records_complete_world_prefix_and_denied_checks_without_partial_history() {
        use crate::{
            BoundedEventRecorder, EventBufferCapacity, RecorderError, WorldEntityCatalog,
            WorldMotionProjection,
        };
        use kinetra_core::{
            EpisodeId, EventId, EventSequence, ExecutionEventPayload, WorldMotionCheckDecision,
            WorldMotionCheckFailure,
        };
        let call = invocation(30);
        let proposal = WorldMoveToSkill::new(descriptor(), profile())
            .propose(&call, context(40, 30))
            .expect("proposal");
        let request = WorldMotionSkillBridge::bridge(proposal, &registry(), profile(), time(20))
            .expect("request");
        let mut catalog = WorldEntityCatalog::<1>::new().expect("capacity");
        catalog.publish(call.selection().record()).expect("record");
        // Selection revision 4 differs from the accepted local scene revision 1.
        let current =
            WorldMotionProjection::from_catalog(&catalog, call.selection().record().entity_id());
        let ids = [
            EventId::from_u128(1),
            EventId::from_u128(2),
            EventId::from_u128(3),
            EventId::from_u128(4),
            EventId::from_u128(5),
        ];
        for capacity in [4, 5] {
            let mut recorder = BoundedEventRecorder::new(
                EpisodeId::from_u128(1),
                EventBufferCapacity::new(capacity).expect("capacity"),
            );
            let result =
                request.record_admission_check(profile(), current, time(21), ids, &mut recorder);
            if capacity == 4 {
                assert_eq!(result, Err(RecorderError::InsufficientCapacity));
                assert!(recorder.is_empty());
                assert_eq!(recorder.next_sequence(), Some(EventSequence::FIRST));
            } else {
                let check = result.expect("denial must be observable");
                assert_eq!(
                    check.decision(),
                    WorldMotionCheckDecision::Denied(WorldMotionCheckFailure::SceneChanged)
                );
                assert_eq!(check.intent().selection(), call.selection());
                assert_eq!(check.current_entity(), Some(call.selection().record()));
                assert_eq!(check.current_revision(), catalog.scene_revision());
                let events = recorder.events().copied().collect::<Vec<_>>();
                assert_eq!(events.len(), 5);
                assert!(
                    matches!(events[2].payload(), ExecutionEventPayload::WorldIntentProposed { proposal: actual } if actual == proposal)
                );
                assert!(
                    matches!(events[4].payload(), ExecutionEventPayload::WorldMotionChecked { intent_id, check: actual }
                    if intent_id == proposal.intent_id() && actual == check)
                );
                assert!(
                    matches!(events[3].payload(), ExecutionEventPayload::Requested {
                    intent_id, principal_id, capability_id, device_id, requested_at
                } if intent_id == proposal.intent_id() && principal_id == proposal.principal_id()
                    && capability_id == proposal.capability_id() && device_id == request.device_id()
                    && requested_at == time(20))
                );
                assert_eq!(events[3].recorded_at(), time(20));
                assert_eq!(events[4].recorded_at(), time(21));
                let replay = crate::CausalReplay::replay_world(
                    proposal.execution_id(),
                    recorder.events(),
                    recorder.loss(),
                    crate::WorldReplayConfig::new(
                        profile(),
                        crate::MotionVerifier::new(
                            crate::MotionVerificationConfig::new(0.1, 0.1, 0.1, 0.1)
                                .expect("tolerances"),
                        ),
                    ),
                )
                .expect("actual denied batch is causally valid");
                assert_eq!(replay.phase(), crate::ReplayPhase::TerminationPending);
                assert!(matches!(
                    kinetra_core::ExecutionEvent::new(
                        ids[4],
                        recorder.episode_id(),
                        proposal.execution_id(),
                        EventSequence::new(4),
                        time(20),
                        events[4].payload()
                    ),
                    Err(kinetra_core::EventCreationError::InvalidRecordedTime(_))
                ));
                assert!(matches!(
                    kinetra_core::ExecutionEvent::new(
                        ids[2],
                        recorder.episode_id(),
                        ExecutionId::from_u128(99),
                        EventSequence::new(4),
                        time(21),
                        events[2].payload()
                    ),
                    Err(kinetra_core::EventCreationError::ExecutionMismatch { .. })
                ));
            }
            assert!(recorder.loss().is_none());
        }
        let mut recorder = BoundedEventRecorder::new(
            EpisodeId::from_u128(1),
            EventBufferCapacity::new(5).expect("capacity"),
        );
        assert!(
            request
                .record_admission_check(profile(), current, time(19), ids, &mut recorder)
                .is_err()
        );
        assert!(recorder.is_empty());
        assert_eq!(
            catalog.get(call.selection().record().entity_id()),
            Some(call.selection().record())
        );
    }
    #[test]
    fn allowed_world_prefix_preserves_existing_history_when_full() {
        use crate::{
            BoundedEventRecorder, EventBufferCapacity, RecorderError, WorldEntityCatalog,
            WorldMotionProjection,
        };
        use kinetra_core::{EpisodeId, EventId, WorldMotionCheckDecision};
        let call = invocation(30);
        let mut catalog = WorldEntityCatalog::<1>::new().expect("capacity");
        catalog.publish(call.selection().record()).expect("record");
        let current =
            WorldMotionProjection::from_catalog(&catalog, call.selection().record().entity_id());
        let ids = [
            EventId::from_u128(1),
            EventId::from_u128(2),
            EventId::from_u128(3),
            EventId::from_u128(4),
            EventId::from_u128(5),
        ];
        let mut recorder = BoundedEventRecorder::new(
            EpisodeId::from_u128(1),
            EventBufferCapacity::new(5).expect("capacity"),
        );
        let selected = WorldMotionSkillInvocation::new(WorldEntitySelection::new(
            call.selection().record(),
            catalog.scene_revision(),
        ));
        let proposal = WorldMoveToSkill::new(descriptor(), profile())
            .propose(&selected, context(40, 30))
            .expect("current selection");
        let request = WorldMotionSkillBridge::bridge(proposal, &registry(), profile(), time(20))
            .expect("request");
        let check = request
            .record_admission_check(profile(), current, time(21), ids, &mut recorder)
            .expect("complete allowed prefix");
        assert_eq!(check.decision(), WorldMotionCheckDecision::Allowed);
        assert_eq!(check.intent().selection(), selected.selection());
        let replay = crate::CausalReplay::replay_world(
            proposal.execution_id(),
            recorder.events(),
            recorder.loss(),
            crate::WorldReplayConfig::new(
                profile(),
                crate::MotionVerifier::new(
                    crate::MotionVerificationConfig::new(0.1, 0.1, 0.1, 0.1).expect("tolerances"),
                ),
            ),
        )
        .expect("actual allowed batch retains request before late check");
        assert_eq!(replay.phase(), crate::ReplayPhase::Requested);
        let retained = recorder.events().copied().collect::<Vec<_>>();
        let sequence = recorder.next_sequence();
        assert_eq!(
            request.record_admission_check(profile(), current, time(22), ids, &mut recorder),
            Err(RecorderError::InsufficientCapacity)
        );
        assert_eq!(recorder.events().copied().collect::<Vec<_>>(), retained);
        assert_eq!(recorder.next_sequence(), sequence);
        assert!(recorder.loss().is_none());
    }
}
