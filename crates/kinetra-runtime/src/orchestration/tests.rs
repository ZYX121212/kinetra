use super::*;

use std::{error::Error, fmt, time::Duration};

use kinetra_core::{
    AuthorityEvaluation, AuthorityId, AuthorityReason, CancellationReason, CapabilityId,
    ClockDomain, Device, DeviceId, ExecutionEvent, ExecutionEventKind, ExecutionEventPayload,
    FrameId, Health, HealthStatus, IntentId, MotionAction, OrphanBehavior, PermitScope,
    PermitUseLimit, PermitValidity, PlanarVelocity, PolicyId, PrincipalId, ResourceCapacity,
    ResourceGeneration, ResourceId, ResourceLease, ResourceRequest, SafetyReason, SafetyRuleId,
    SessionId, StateSourceId, StateVersion, TimeError, VerificationConclusion,
};

use crate::{
    AngularControllerConfig, CausalReplay, LinearControllerConfig, MotionVerificationConfig,
    ReplayError, ReplayPermitField, ReplayPhase, VelocityLimitRule, WorkspaceLimitRule,
};

const ACTION: ActionId = ActionId::from_u128(1);
const FALLBACK_ACTION: ActionId = ActionId::from_u128(17);
const AUTHORITY: AuthorityId = AuthorityId::from_u128(2);
const BODY: FrameId = FrameId::from_u128(3);
const CAPABILITY: CapabilityId = CapabilityId::from_u128(4);
const DEVICE: DeviceId = DeviceId::from_u128(5);
const EPISODE: EpisodeId = EpisodeId::from_u128(6);
const EXECUTION: ExecutionId = ExecutionId::from_u128(7);
const INTENT: IntentId = IntentId::from_u128(8);
const MAP: FrameId = FrameId::from_u128(9);
const POLICY: PolicyId = PolicyId::from_u128(10);
const PRINCIPAL: PrincipalId = PrincipalId::from_u128(11);
const SOURCE: StateSourceId = StateSourceId::from_u128(12);
const SESSION: SessionId = SessionId::from_u128(16);
const RESOURCE: ResourceId = ResourceId::from_u128(17);

fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::monotonic(1).expect("clock identity is non-zero"),
        nanos,
    )
}

fn watchdog_time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::monotonic(2).expect("watchdog clock identity is non-zero"),
        nanos,
    )
}

fn pose(frame: FrameId, x_meters: f64) -> PlanarPose {
    PlanarPose::new(frame, x_meters, 0.0, 0.0).expect("test pose is finite and canonical")
}

fn snapshot(valid_for_nanos: u64) -> StateSnapshot<PlanarPose> {
    snapshot_with_version(valid_for_nanos, 1)
}

fn snapshot_with_version(valid_for_nanos: u64, version: u64) -> StateSnapshot<PlanarPose> {
    StateSnapshot::with_ttl(
        pose(MAP, 0.0),
        StateVersion::new(version),
        SOURCE,
        time(0),
        Duration::from_nanos(valid_for_nanos),
    )
    .expect("test snapshot interval is coherent")
}

fn policy() -> MoveToPolicy {
    let linear = LinearControllerConfig::new(1.0, 1.0, 0.01).expect("test linear config is valid");
    let angular =
        AngularControllerConfig::new(1.0, 1.0, 0.01).expect("test angular config is valid");
    MoveToPolicy::new(POLICY, BODY, linear, angular)
}

fn safety() -> MotionSafetyRuntime {
    let workspace = WorkspaceLimitRule::new(SafetyRuleId::from_u128(13), MAP, -5.0, 5.0, -5.0, 5.0)
        .expect("test workspace is valid");
    let velocity = VelocityLimitRule::new(SafetyRuleId::from_u128(14), BODY, 1.0, 1.0, 1.0)
        .expect("test velocity limit is valid");
    MotionSafetyRuntime::new(SafetyRuleId::from_u128(15), workspace, velocity)
}

fn verifier() -> MotionVerifier {
    let config = MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01)
        .expect("test verification config is valid");
    MotionVerifier::new(config)
}

fn orchestrator(first_event_id: EventId) -> MotionExecutionOrchestrator {
    let capacity = EventBufferCapacity::new(32).expect("test event capacity is non-zero");
    MotionExecutionOrchestrator::new(
        EPISODE,
        capacity,
        first_event_id,
        policy(),
        safety(),
        verifier(),
    )
}

fn request(intent: MotionIntent) -> MotionExecutionRequest {
    MotionExecutionRequest::new(
        EXECUTION,
        INTENT,
        PRINCIPAL,
        CAPABILITY,
        DEVICE,
        time(0),
        intent,
    )
}

fn authority(decision: bool) -> AuthorityDecision {
    let evaluation = AuthorityEvaluation::new(
        AUTHORITY,
        PRINCIPAL,
        CAPABILITY,
        DEVICE,
        time(10),
        time(1_000),
    )
    .expect("test authority interval is coherent");
    if decision {
        AuthorityDecision::Allow { evaluation }
    } else {
        AuthorityDecision::Reject {
            evaluation,
            reason: AuthorityReason::CapabilityNotAllowed,
        }
    }
}

fn admission(uses: u32) -> MotionAdmissionConfig {
    admission_with_behavior(uses, OrphanBehavior::ControlledStop)
}

fn admission_with_behavior(uses: u32, orphan_behavior: OrphanBehavior) -> MotionAdmissionConfig {
    let use_limit = PermitUseLimit::new(uses).expect("test permit has non-zero uses");
    let validity =
        PermitValidity::new(time(30), time(900), use_limit).expect("test permit is coherent");
    let lease =
        SessionLease::new(SESSION, time(0), time(800)).expect("test session lease is coherent");
    MotionAdmissionConfig::new(time(20), validity, orphan_behavior, lease)
}

fn resource_lease() -> kinetra_core::ResourceLease {
    let request = ResourceRequest::new(
        RESOURCE,
        ResourceGeneration::new(1).expect("resource generation is non-zero"),
        EXECUTION,
        ResourceCapacity::new(1).expect("resource capacity is non-zero"),
        1,
        time(0),
        time(900),
    )
    .expect("resource request is coherent");
    kinetra_core::ResourceLease::from_request(request, time(20))
}

fn cycle() -> MotionCycleTiming {
    MotionCycleTiming::new(time(40), time(45), time(50), time(55))
        .expect("test cycle timing is ordered")
}

fn policy_deadline() -> MotionPolicyDeadline {
    MotionPolicyDeadline::new(time(700))
}

fn verification_timing() -> MotionVerificationTiming {
    MotionVerificationTiming::new(time(70), time(75)).expect("test verification timing is ordered")
}

fn fallback_timing(started_at: u64) -> MotionFallbackTiming {
    MotionFallbackTiming::new(
        time(started_at),
        time(started_at + 5),
        time(started_at + 10),
        time(started_at + 15),
    )
    .expect("test fallback timing is ordered")
}

fn cancellation_request(reason: CancellationReason, occurred_at: u64) -> MotionCancellationRequest {
    MotionCancellationRequest::new(
        reason,
        time(occurred_at),
        FALLBACK_ACTION,
        fallback_timing(occurred_at),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TestDeviceError {
    Dispatch,
    Observe,
}

impl fmt::Display for TestDeviceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Dispatch => formatter.write_str("test dispatch failure"),
            Self::Observe => formatter.write_str("test observation failure"),
        }
    }
}

impl Error for TestDeviceError {}

#[derive(Debug)]
struct TestDevice {
    acknowledged_action: Option<ActionId>,
    dispatch_count: usize,
    dispatch_fails: bool,
    id: DeviceId,
    last_action: Option<MotionAction>,
    observation: MotionObservation,
    observe_fails: bool,
    dispatch_clock: Option<Result<Timestamp, TestDeviceError>>,
    clock_samples: std::cell::Cell<usize>,
    acknowledged_dispatch: Option<Timestamp>,
}

impl TestDevice {
    fn healthy(observation: MotionObservation) -> Self {
        Self {
            acknowledged_action: None,
            dispatch_count: 0,
            dispatch_fails: false,
            id: DEVICE,
            last_action: None,
            observation,
            observe_fails: false,
            dispatch_clock: None,
            clock_samples: std::cell::Cell::new(0),
            acknowledged_dispatch: None,
        }
    }
}

impl Device for TestDevice {
    fn id(&self) -> DeviceId {
        self.id
    }

    fn health(&self) -> Health {
        Health::new(HealthStatus::Healthy, time(0))
    }
}

impl MotionDevice for TestDevice {
    type Error = TestDeviceError;

    fn dispatch_timestamp(&self, not_before: Timestamp) -> Result<Timestamp, Self::Error> {
        self.clock_samples.set(self.clock_samples.get() + 1);
        self.dispatch_clock.unwrap_or(Ok(not_before))
    }

    fn dispatch(
        &mut self,
        dispatchable: kinetra_core::DispatchableAction<MotionAction>,
    ) -> Result<DeviceDispatchAck, Self::Error> {
        if self.dispatch_fails {
            return Err(TestDeviceError::Dispatch);
        }
        self.dispatch_count = self.dispatch_count.saturating_add(1);
        self.last_action = Some(*dispatchable.action());
        let subject = dispatchable.subject();
        let dispatched_at = self
            .acknowledged_dispatch
            .unwrap_or(dispatchable.dispatched_at());
        DeviceDispatchAck::new(
            self.id,
            subject.execution_id(),
            subject.intent_id(),
            self.acknowledged_action.unwrap_or(dispatchable.action_id()),
            dispatched_at,
            dispatched_at,
        )
        .map_err(|_error| TestDeviceError::Dispatch)
    }

    fn observe(&self) -> Result<MotionObservation, Self::Error> {
        if self.observe_fails {
            Err(TestDeviceError::Observe)
        } else {
            Ok(self.observation)
        }
    }
}

fn stationary_observation(frame: FrameId) -> MotionObservation {
    MotionObservation::new(
        DEVICE,
        time(60),
        pose(frame, 0.0),
        PlanarVelocity::stationary(BODY),
    )
}

fn recorded_permit_use_evidence(
    uses: u32,
    authority_id: AuthorityId,
    intent_state_version: u64,
    command_state_version: u64,
    orphan_behavior: OrphanBehavior,
) -> PermittedActionEvidence {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let evaluation = AuthorityEvaluation::new(
        authority_id,
        PRINCIPAL,
        CAPABILITY,
        DEVICE,
        time(10),
        time(1_000),
    )
    .expect("forged-test authority interval is coherent");
    orchestrator
        .begin(
            request(MotionIntent::Stop),
            AuthorityDecision::Allow { evaluation },
            &snapshot_with_version(100, intent_state_version),
            admission_with_behavior(uses, orphan_behavior),
        )
        .expect("forged-test stop request is admitted");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot_with_version(100, command_state_version),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("forged-test permit use is recorded");
    orchestrator
        .events()
        .find_map(|event| match event.payload() {
            ExecutionEventPayload::PermitUsed { evidence, .. } => Some(evidence),
            _ => None,
        })
        .expect("runtime records permit-use evidence")
}

fn replace_permit_use_evidence(
    events: &mut [ExecutionEvent],
    evidence: &PermittedActionEvidence,
    remaining_uses: u32,
) {
    let permit_use = events
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::PermitUsed)
        .expect("runtime records permit-use evidence");
    *permit_use = ExecutionEvent::new(
        permit_use.event_id(),
        permit_use.episode_id(),
        permit_use.execution_id(),
        permit_use.sequence(),
        permit_use.recorded_at(),
        ExecutionEventPayload::PermitUsed {
            evidence: *evidence,
            remaining_uses,
        },
    )
    .expect("replacement permit evidence remains locally time-coherent");
}

fn admit_stop(
    orchestrator: &mut MotionExecutionOrchestrator,
) -> Result<MotionStepOutcome<()>, MotionExecutionError> {
    orchestrator.begin(
        request(MotionIntent::Stop),
        authority(true),
        &snapshot(100),
        admission(1),
    )
}

#[test]
fn test_orchestrator_completes_stop_and_replays_automatic_events() {
    let mut orchestrator = orchestrator(EventId::from_u128(100));
    let mut device = TestDevice::healthy(stationary_observation(MAP));

    assert!(matches!(
        admit_stop(&mut orchestrator),
        Ok(MotionStepOutcome::Advanced(()))
    ));
    assert!(matches!(
        orchestrator.dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        ),
        Ok(MotionStepOutcome::Advanced(_))
    ));
    assert!(matches!(
        orchestrator.observe(&device, time(60)),
        Ok(MotionStepOutcome::Advanced(
            MotionObservationProgress::ReadyToVerify(_)
        ))
    ));
    let receipt = match orchestrator.verify(verification_timing()) {
        Ok(MotionStepOutcome::Advanced(receipt)) => receipt,
        other => panic!("expected completed receipt, got {other:?}"),
    };
    let replay = CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("automatic complete event history replays");

    assert_eq!(receipt.conclusion(), VerificationConclusion::Verified);
    assert_eq!(orchestrator.phase(), MotionExecutionPhase::Completed);
    assert_eq!(orchestrator.event_count(), 12);
    assert_eq!(replay.phase(), ReplayPhase::Completed);
    assert_eq!(replay.events_replayed(), 12);
}

#[test]
fn test_resource_bound_admission_retains_lease_in_permit_use_evidence() {
    let mut orchestrator = orchestrator(EventId::from_u128(100));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    let config = admission(1).with_resource_lease(resource_lease());

    assert!(matches!(
        orchestrator.begin(
            request(MotionIntent::Stop),
            authority(true),
            &snapshot(100),
            config
        ),
        Ok(MotionStepOutcome::Advanced(()))
    ));
    assert!(matches!(
        orchestrator.dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        ),
        Ok(MotionStepOutcome::Advanced(_))
    ));
    let permit_use = orchestrator
        .events()
        .find(|event| event.kind() == ExecutionEventKind::PermitUsed)
        .expect("resource-bound execution records permit use");
    let ExecutionEventPayload::PermitUsed { evidence, .. } = permit_use.payload() else {
        panic!("permit-used event carries permit evidence");
    };
    assert_eq!(evidence.resource_lease(), Some(resource_lease()));
    let permit_issued = orchestrator
        .events()
        .find(|event| event.kind() == ExecutionEventKind::PermitIssued)
        .expect("resource-bound execution records permit issuance");
    let ExecutionEventPayload::PermitIssued {
        resource_lease: issued_resource_lease,
        ..
    } = permit_issued.payload()
    else {
        panic!("permit-issued event carries permit evidence");
    };
    assert_eq!(issued_resource_lease, Some(resource_lease()));
}

#[test]
fn test_replay_rejects_resource_lease_substitution_between_issuance_and_use() {
    let mut orchestrator = orchestrator(EventId::from_u128(100));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    let config = admission(1).with_resource_lease(resource_lease());
    orchestrator
        .begin(
            request(MotionIntent::Stop),
            authority(true),
            &snapshot(100),
            config,
        )
        .expect("resource-bound stop request is admitted");
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("resource-bound permit use is recorded");
    let foreign_request = ResourceRequest::new(
        ResourceId::from_u128(999),
        ResourceGeneration::new(1).expect("resource generation is non-zero"),
        EXECUTION,
        ResourceCapacity::new(1).expect("resource capacity is non-zero"),
        1,
        time(0),
        time(900),
    )
    .expect("foreign resource request is coherent");
    let foreign_lease = ResourceLease::from_request(foreign_request, time(20));
    let mut events = orchestrator.events().copied().collect::<Vec<_>>();
    let permit_issued = events
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::PermitIssued)
        .expect("resource-bound execution records permit issuance");
    let ExecutionEventPayload::PermitIssued {
        subject,
        scope,
        validity,
        evidence,
        ..
    } = permit_issued.payload()
    else {
        panic!("permit-issued event carries permit evidence");
    };
    *permit_issued = ExecutionEvent::new(
        permit_issued.event_id(),
        permit_issued.episode_id(),
        permit_issued.execution_id(),
        permit_issued.sequence(),
        permit_issued.recorded_at(),
        ExecutionEventPayload::PermitIssued {
            subject,
            scope,
            validity,
            evidence,
            resource_lease: Some(foreign_lease),
        },
    )
    .expect("foreign resource issuance remains time-coherent");
    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::PermitContractMismatch {
            field: ReplayPermitField::ResourceLease,
        })
    );
}

#[test]
fn test_dispatch_at_permit_expiry_fails_before_hal() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    admit_stop(&mut orchestrator).expect("stop request is admitted");

    let outcome = orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            MotionCycleTiming::new(time(40), time(45), time(50), time(900))
                .expect("dispatch timing is causally ordered"),
            &mut device,
        )
        .expect("expired physical dispatch is a terminal domain outcome");

    assert!(matches!(
        outcome,
        MotionStepOutcome::Terminated(receipt)
            if matches!(receipt.termination(), ExecutionTermination::Failed {
                stage: ExecutionStage::Permit,
                reason: ExecutionFailureReason::PermitInvalid,
                occurred_at,
            } if occurred_at == time(900))
    ));
    assert_eq!(device.dispatch_count, 0);
    assert!(
        orchestrator
            .events()
            .any(|event| event.kind() == ExecutionEventKind::PermitUsed)
    );
    assert!(
        !orchestrator
            .events()
            .any(|event| event.kind() == ExecutionEventKind::Dispatched)
    );
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("dispatch-expiry terminal evidence replays");
}

#[test]
fn test_replay_rejects_dispatch_at_recorded_permit_expiry() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("valid dispatch is recorded");
    let mut events = orchestrator.events().copied().collect::<Vec<_>>();
    let dispatch_index = events
        .iter()
        .position(|event| event.kind() == ExecutionEventKind::Dispatched)
        .expect("runtime records dispatch evidence");
    events.truncate(dispatch_index + 1);
    let original = events[dispatch_index];
    events[dispatch_index] = ExecutionEvent::new(
        original.event_id(),
        original.episode_id(),
        original.execution_id(),
        original.sequence(),
        time(900),
        ExecutionEventPayload::Dispatched {
            action_id: ACTION,
            device_id: DEVICE,
            dispatched_at: time(900),
        },
    )
    .expect("tampered dispatch remains locally time-coherent");

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::DispatchOutsidePermit {
            dispatched_at: time(900),
            expires_at: time(900),
        })
    );
}

#[test]
fn test_replay_rejects_acknowledgement_for_another_dispatch_instant() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("valid dispatch and acknowledgement are recorded");
    let mut events = orchestrator.events().copied().collect::<Vec<_>>();
    let acknowledged = events
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::Acknowledged)
        .expect("runtime records acknowledgement evidence");
    let forged = DeviceDispatchAck::new(DEVICE, EXECUTION, INTENT, ACTION, time(54), time(55))
        .expect("forged acknowledgement is internally time-coherent");
    *acknowledged = ExecutionEvent::new(
        acknowledged.event_id(),
        acknowledged.episode_id(),
        acknowledged.execution_id(),
        acknowledged.sequence(),
        acknowledged.recorded_at(),
        ExecutionEventPayload::Acknowledged {
            acknowledgement: forged,
        },
    )
    .expect("forged acknowledgement remains locally event-coherent");

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::AcknowledgementDispatchMismatch {
            expected: time(55),
            actual: time(54),
        })
    );
}

#[test]
fn test_replay_rejects_policy_evidence_before_permit_issuance() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("valid dispatch is recorded");
    let mut events = orchestrator.events().copied().collect::<Vec<_>>();
    let policy_event = events
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::PolicyProduced)
        .expect("runtime records policy evidence");
    *policy_event = ExecutionEvent::new(
        policy_event.event_id(),
        policy_event.episode_id(),
        policy_event.execution_id(),
        policy_event.sequence(),
        policy_event.recorded_at(),
        ExecutionEventPayload::PolicyProduced {
            action_id: ACTION,
            policy_id: POLICY,
            produced_at: time(29),
            state_source: SOURCE,
            state_version: StateVersion::new(1),
        },
    )
    .expect("tampered policy event remains locally time-coherent");

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::InvalidEvidenceTime(TimeError::BeforeStart {
            start_nanos: 30,
            end_nanos: 29,
        }))
    );
}

#[test]
fn test_replay_rejects_forged_permit_remaining_use_count() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("valid permit use is recorded");
    let mut events = orchestrator.events().copied().collect::<Vec<_>>();
    let permit_use = events
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::PermitUsed)
        .expect("runtime records permit-use evidence");
    let ExecutionEventPayload::PermitUsed { evidence, .. } = permit_use.payload() else {
        panic!("permit-use kind carries permit-use payload");
    };
    *permit_use = ExecutionEvent::new(
        permit_use.event_id(),
        permit_use.episode_id(),
        permit_use.execution_id(),
        permit_use.sequence(),
        permit_use.recorded_at(),
        ExecutionEventPayload::PermitUsed {
            evidence,
            remaining_uses: 1,
        },
    )
    .expect("tampered count remains locally time-coherent");

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::PermitUseCountMismatch {
            expected: 0,
            actual: 1,
        })
    );
}

#[test]
fn test_replay_rejects_permit_use_from_another_validity_contract() {
    let forged_evidence =
        recorded_permit_use_evidence(2, AUTHORITY, 1, 1, OrphanBehavior::ControlledStop);
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("valid permit use is recorded");
    let mut events = orchestrator.events().copied().collect::<Vec<_>>();
    let permit_use = events
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::PermitUsed)
        .expect("runtime records permit-use evidence");
    *permit_use = ExecutionEvent::new(
        permit_use.event_id(),
        permit_use.episode_id(),
        permit_use.execution_id(),
        permit_use.sequence(),
        permit_use.recorded_at(),
        ExecutionEventPayload::PermitUsed {
            evidence: forged_evidence,
            remaining_uses: 0,
        },
    )
    .expect("foreign validity remains locally time-coherent");

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::PermitContractMismatch {
            field: ReplayPermitField::Validity,
        })
    );
}

#[test]
fn test_replay_rejects_permit_use_from_another_authority() {
    let foreign_authority = AuthorityId::from_u128(99);
    let forged_evidence =
        recorded_permit_use_evidence(1, foreign_authority, 1, 1, OrphanBehavior::ControlledStop);
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("valid permit use is recorded");
    let mut events = orchestrator.events().copied().collect::<Vec<_>>();
    let permit_use = events
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::PermitUsed)
        .expect("runtime records permit-use evidence");
    *permit_use = ExecutionEvent::new(
        permit_use.event_id(),
        permit_use.episode_id(),
        permit_use.execution_id(),
        permit_use.sequence(),
        permit_use.recorded_at(),
        ExecutionEventPayload::PermitUsed {
            evidence: forged_evidence,
            remaining_uses: 0,
        },
    )
    .expect("foreign authority remains locally time-coherent");

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::EvidenceMismatch {
            field: crate::ReplayEvidenceField::Authority,
            expected: AUTHORITY.as_u128(),
            actual: foreign_authority.as_u128(),
        })
    );
}

#[test]
fn test_replay_rejects_permit_use_with_replaced_intent_safety_evidence() {
    let forged_evidence =
        recorded_permit_use_evidence(1, AUTHORITY, 2, 2, OrphanBehavior::ControlledStop);
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("valid permit use is recorded");
    let mut events = orchestrator.events().copied().collect::<Vec<_>>();
    replace_permit_use_evidence(&mut events, &forged_evidence, 0);

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::PermitContractMismatch {
            field: ReplayPermitField::IntentSafetyEvidence,
        })
    );
}

#[test]
fn test_replay_rejects_permit_use_with_replaced_command_safety_evidence() {
    let forged_evidence =
        recorded_permit_use_evidence(1, AUTHORITY, 1, 2, OrphanBehavior::ControlledStop);
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("valid permit use is recorded");
    let mut events = orchestrator.events().copied().collect::<Vec<_>>();
    replace_permit_use_evidence(&mut events, &forged_evidence, 0);

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::PermitContractMismatch {
            field: ReplayPermitField::CommandSafetyEvidence,
        })
    );
}

#[test]
fn test_replay_rejects_permit_use_from_another_orphan_scope() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("valid permit use is recorded");
    let mut events = orchestrator.events().copied().collect::<Vec<_>>();
    let permit_issued = events
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::PermitIssued)
        .expect("runtime records permit issuance");
    let ExecutionEventPayload::PermitIssued {
        subject,
        validity,
        evidence,
        resource_lease,
        ..
    } = permit_issued.payload()
    else {
        panic!("permit-issued kind carries permit-issued payload");
    };
    *permit_issued = ExecutionEvent::new(
        permit_issued.event_id(),
        permit_issued.episode_id(),
        permit_issued.execution_id(),
        permit_issued.sequence(),
        permit_issued.recorded_at(),
        ExecutionEventPayload::PermitIssued {
            subject,
            scope: PermitScope::new(CAPABILITY, DEVICE, OrphanBehavior::HoldPosition),
            validity,
            evidence,
            resource_lease,
        },
    )
    .expect("forged scope remains locally time-coherent");

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::PermitContractMismatch {
            field: ReplayPermitField::Scope,
        })
    );
}

#[test]
fn test_replay_rejects_coherently_replaced_permit_state_lineage() {
    let forged_evidence =
        recorded_permit_use_evidence(1, AUTHORITY, 2, 2, OrphanBehavior::ControlledStop);
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("valid permit use is recorded");
    let mut events = orchestrator.events().copied().collect::<Vec<_>>();
    let permit_issued = events
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::PermitIssued)
        .expect("runtime records permit issuance");
    let ExecutionEventPayload::PermitIssued {
        subject,
        scope,
        validity,
        resource_lease,
        ..
    } = permit_issued.payload()
    else {
        panic!("permit-issued kind carries permit-issued payload");
    };
    *permit_issued = ExecutionEvent::new(
        permit_issued.event_id(),
        permit_issued.episode_id(),
        permit_issued.execution_id(),
        permit_issued.sequence(),
        permit_issued.recorded_at(),
        ExecutionEventPayload::PermitIssued {
            subject,
            scope,
            validity,
            evidence: forged_evidence.permit_evidence(),
            resource_lease,
        },
    )
    .expect("forged issuance remains locally time-coherent");
    replace_permit_use_evidence(&mut events, &forged_evidence, 0);

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::PermitContractMismatch {
            field: ReplayPermitField::IntentSafetyEvidence,
        })
    );
}

#[test]
fn test_replay_rejects_coherently_replaced_command_state_lineage() {
    let forged_evidence =
        recorded_permit_use_evidence(1, AUTHORITY, 1, 2, OrphanBehavior::ControlledStop);
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("valid permit use is recorded");
    let mut events = orchestrator.events().copied().collect::<Vec<_>>();
    let command_allowed = events
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::CommandAllowed)
        .expect("runtime records command-safety approval");
    *command_allowed = ExecutionEvent::new(
        command_allowed.event_id(),
        command_allowed.episode_id(),
        command_allowed.execution_id(),
        command_allowed.sequence(),
        command_allowed.recorded_at(),
        ExecutionEventPayload::CommandAllowed {
            action_id: ACTION,
            evaluation: forged_evidence.command_evaluation(),
        },
    )
    .expect("forged command approval remains locally time-coherent");
    replace_permit_use_evidence(&mut events, &forged_evidence, 0);

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::EvidenceMismatch {
            field: crate::ReplayEvidenceField::StateVersion,
            expected: 1,
            actual: 2,
        })
    );
}

#[test]
fn test_authority_rejection_records_matching_terminal_receipt() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let outcome = orchestrator
        .begin(
            request(MotionIntent::Stop),
            authority(false),
            &snapshot(100),
            admission(1),
        )
        .expect("authority rejection is a domain outcome");
    let receipt = match outcome {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(()) => panic!("rejected authority advanced execution"),
    };
    let replay = CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("rejected authority history replays");

    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Failed {
            stage: ExecutionStage::Authority,
            reason: ExecutionFailureReason::AuthorityDenied,
            ..
        }
    ));
    assert_eq!(orchestrator.phase(), MotionExecutionPhase::Terminal);
    assert_eq!(orchestrator.event_count(), 3);
    assert_eq!(replay.phase(), ReplayPhase::Terminal);
}

#[test]
fn test_authority_context_mismatch_is_rejected_before_recording() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let wrong_evaluation = AuthorityEvaluation::new(
        AUTHORITY,
        PrincipalId::from_u128(99),
        CAPABILITY,
        DEVICE,
        time(10),
        time(1_000),
    )
    .expect("test authority interval is coherent");

    assert_eq!(
        orchestrator.begin(
            request(MotionIntent::Stop),
            AuthorityDecision::Allow {
                evaluation: wrong_evaluation,
            },
            &snapshot(100),
            admission(1),
        ),
        Err(MotionExecutionError::AuthorityContextMismatch {
            field: MotionExecutionField::Principal,
            expected: PRINCIPAL.as_u128(),
            actual: 99,
        })
    );
    assert_eq!(orchestrator.event_count(), 0);
    assert_eq!(orchestrator.phase(), MotionExecutionPhase::Ready);
}

#[test]
fn test_intent_safety_rejection_records_terminal_evidence() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let intent = MotionIntent::MoveTo {
        target: pose(FrameId::from_u128(99), 1.0),
    };
    let outcome = orchestrator
        .begin(
            request(intent),
            authority(true),
            &snapshot(100),
            admission(1),
        )
        .expect("intent rejection is a domain outcome");

    assert!(matches!(
        outcome,
        MotionStepOutcome::Terminated(receipt)
            if matches!(receipt.termination(), ExecutionTermination::Failed {
                stage: ExecutionStage::IntentSafety,
                reason: ExecutionFailureReason::IntentRejected,
                ..
            })
    ));
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("intent rejection history replays");
}

#[test]
fn test_stale_command_interrupts_with_declared_orphan_behavior() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let intent = MotionIntent::MoveTo {
        target: pose(MAP, 1.0),
    };
    orchestrator
        .begin(
            request(intent),
            authority(true),
            &snapshot(100),
            admission(1),
        )
        .expect("fresh move request is admitted");
    let timing = MotionCycleTiming::new(time(40), time(51), time(52), time(53))
        .expect("test cycle timing is ordered");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    let outcome = orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(50),
            policy_deadline(),
            timing,
            &mut device,
        )
        .expect("safety interruption is a domain outcome");
    assert!(matches!(outcome, MotionStepOutcome::Advanced(_)));
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    assert!(matches!(
        orchestrator.observe(&device, time(60)),
        Ok(MotionStepOutcome::Advanced(
            MotionObservationProgress::ReadyToVerify(_)
        ))
    ));
    let receipt = match orchestrator
        .verify(verification_timing())
        .expect("fallback verification is a domain outcome")
    {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(_) => panic!("interrupted execution cannot complete"),
    };

    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Interrupted {
            finding,
            orphan_behavior: OrphanBehavior::ControlledStop,
            ..
        } if finding.reason() == SafetyReason::StaleState
    ));
    assert_eq!(orchestrator.phase(), MotionExecutionPhase::Terminal);
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("interruption history has legal causal transitions");
}

#[test]
fn test_stale_policy_state_terminates_as_state_unavailable() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let intent = MotionIntent::MoveTo {
        target: pose(MAP, 1.0),
    };
    orchestrator
        .begin(
            request(intent),
            authority(true),
            &snapshot(100),
            admission(1),
        )
        .expect("fresh move request is admitted");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    let outcome = orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(39),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("stale policy state is terminal evidence");

    assert!(matches!(
        outcome,
        MotionStepOutcome::Terminated(receipt)
            if matches!(receipt.termination(), ExecutionTermination::Failed {
                stage: ExecutionStage::Policy,
                reason: ExecutionFailureReason::StateUnavailable,
                ..
            })
    ));
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("policy state failure history replays");
}

#[test]
fn test_device_dispatch_failure_becomes_terminal_evidence() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    device.dispatch_fails = true;
    let outcome = orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("device failure is a terminal domain outcome");
    let receipt = match outcome {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(_) => panic!("failed device advanced execution"),
    };

    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Failed {
            stage: ExecutionStage::Dispatch,
            reason: ExecutionFailureReason::DeviceFailed,
            ..
        }
    ));
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("device failure history replays");
}

#[test]
fn test_replay_rejects_backdated_direct_terminal_failure() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    device.dispatch_fails = true;
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("device failure is terminal evidence");
    let mut events = orchestrator.events().copied().collect::<Vec<_>>();
    let terminal = events
        .iter_mut()
        .find(|event| event.kind() == ExecutionEventKind::Terminal)
        .expect("runtime records terminal evidence");
    let backdated = ExecutionTermination::Failed {
        stage: ExecutionStage::Dispatch,
        reason: ExecutionFailureReason::DeviceFailed,
        occurred_at: time(49),
    };
    let receipt = ExecutionTerminalReceipt::new(EXECUTION, INTENT, backdated, time(55))
        .expect("receipt remains locally time-coherent");
    *terminal = ExecutionEvent::new(
        terminal.event_id(),
        terminal.episode_id(),
        terminal.execution_id(),
        terminal.sequence(),
        terminal.recorded_at(),
        ExecutionEventPayload::Terminal { receipt },
    )
    .expect("replacement event remains locally time-coherent");

    assert_eq!(
        CausalReplay::replay(EXECUTION, events.iter(), None),
        Err(ReplayError::InvalidEvidenceTime(TimeError::BeforeStart {
            start_nanos: 50,
            end_nanos: 49,
        }))
    );
}

#[test]
fn test_permit_reserve_dispatches_stop_before_ordinary_action() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let intent = MotionIntent::MoveTo {
        target: pose(MAP, 1.0),
    };
    orchestrator
        .begin(
            request(intent),
            authority(true),
            &snapshot(200),
            admission(1),
        )
        .expect("move request is admitted");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    let outcome = orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(200),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("reserved permit use dispatches fallback");
    assert!(matches!(outcome, MotionStepOutcome::Advanced(_)));
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    assert!(matches!(
        orchestrator.observe(&device, time(60)),
        Ok(MotionStepOutcome::Advanced(
            MotionObservationProgress::ReadyToVerify(_)
        ))
    ));
    let outcome = orchestrator
        .verify(verification_timing())
        .expect("fallback verification is terminal evidence");

    assert!(matches!(
        outcome,
        MotionStepOutcome::Terminated(receipt)
            if matches!(receipt.termination(), ExecutionTermination::Failed {
                stage: ExecutionStage::Permit,
                reason: ExecutionFailureReason::PermitInvalid,
                ..
            })
    ));
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("permit reserve fallback history replays");
}

#[test]
fn test_incoherent_acknowledgement_terminates_before_observation() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    device.acknowledged_action = Some(ActionId::from_u128(99));
    let outcome = orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("bad acknowledgement is terminal evidence");

    assert!(matches!(
        outcome,
        MotionStepOutcome::Terminated(receipt)
            if matches!(receipt.termination(), ExecutionTermination::Failed {
                stage: ExecutionStage::Acknowledgement,
                reason: ExecutionFailureReason::AcknowledgementMissing,
                ..
            })
    ));
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("acknowledgement failure history replays");
}

#[test]
fn test_observation_and_verification_failures_become_terminal_evidence() {
    let mut observation_failure = orchestrator(EventId::from_u128(1));
    admit_stop(&mut observation_failure).expect("stop request is admitted");
    let mut failing_device = TestDevice::healthy(stationary_observation(MAP));
    observation_failure
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut failing_device,
        )
        .expect("stop dispatch succeeds");
    failing_device.observe_fails = true;
    let observation_outcome = observation_failure
        .observe(&failing_device, time(60))
        .expect("observation failure is terminal evidence");
    assert!(matches!(
        observation_outcome,
        MotionStepOutcome::Terminated(receipt)
            if matches!(receipt.termination(), ExecutionTermination::Failed {
                stage: ExecutionStage::Observation,
                reason: ExecutionFailureReason::ObservationInvalid,
                ..
            })
    ));

    let mut verification_failure = orchestrator(EventId::from_u128(100));
    admit_stop(&mut verification_failure).expect("stop request is admitted");
    let mut wrong_frame_device =
        TestDevice::healthy(stationary_observation(FrameId::from_u128(99)));
    verification_failure
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut wrong_frame_device,
        )
        .expect("stop dispatch succeeds");
    verification_failure
        .observe(&wrong_frame_device, time(60))
        .expect("wrong-frame observation is still recorded");
    let verification_outcome = verification_failure
        .verify(verification_timing())
        .expect("verification failure is terminal evidence");
    assert!(matches!(
        verification_outcome,
        MotionStepOutcome::Terminated(receipt)
            if matches!(receipt.termination(), ExecutionTermination::Failed {
                stage: ExecutionStage::Verification,
                reason: ExecutionFailureReason::VerificationInvalid,
                ..
            })
    ));
}

#[test]
fn test_incoherent_observation_terminates_before_observed_event() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    let wrong_device = MotionObservation::new(
        DeviceId::from_u128(99),
        time(60),
        pose(MAP, 0.0),
        PlanarVelocity::stationary(BODY),
    );
    let mut device = TestDevice::healthy(wrong_device);
    orchestrator
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("stop dispatch succeeds");
    let outcome = orchestrator
        .observe(&device, time(60))
        .expect("incoherent observation is terminal evidence");

    assert!(matches!(
        outcome,
        MotionStepOutcome::Terminated(receipt)
            if matches!(receipt.termination(), ExecutionTermination::Failed {
                stage: ExecutionStage::Observation,
                reason: ExecutionFailureReason::ObservationInvalid,
                ..
            })
    ));
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("observation identity failure history replays");
}

#[test]
fn test_event_id_exhaustion_stops_before_authority_stage() {
    let mut orchestrator = orchestrator(EventId::from_u128(u128::MAX));

    assert_eq!(
        admit_stop(&mut orchestrator),
        Err(MotionExecutionError::EventIdExhausted)
    );
    assert_eq!(orchestrator.event_count(), 1);
    assert_eq!(orchestrator.phase(), MotionExecutionPhase::RecordingFailed);
}

#[test]
fn test_timing_and_phase_contracts_reject_illegal_calls() {
    let timing_error = MotionCycleTiming::new(time(40), time(39), time(50), time(55))
        .expect_err("command safety cannot predate policy output");
    assert_eq!(
        timing_error.relation(),
        MotionTimingRelation::CommandAfterPolicy
    );

    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    assert!(matches!(
        orchestrator.dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(100),
            policy_deadline(),
            cycle(),
            &mut device,
        ),
        Err(MotionExecutionError::InvalidPhase {
            expected: MotionExecutionPhase::Active,
            actual: MotionExecutionPhase::Ready,
        })
    ));
}

#[test]
fn test_session_lease_is_half_open_and_cannot_be_revived() {
    let lease = SessionLease::new(SESSION, time(0), time(800)).expect("lease is coherent");

    assert_eq!(lease.is_expired_at(time(799)), Ok(false));
    assert_eq!(lease.is_expired_at(time(800)), Ok(true));
    assert!(lease.renewed(SESSION, time(799), time(900)).is_ok());
    assert!(matches!(
        lease.renewed(SESSION, time(800), time(900)),
        Err(SessionLeaseError::AlreadyExpired { .. })
    ));
    assert!(matches!(
        lease.renewed(SessionId::from_u128(99), time(100), time(900)),
        Err(SessionLeaseError::SessionMismatch { .. })
    ));
}

#[test]
fn test_heartbeat_extends_watchdog_without_consuming_authority() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    orchestrator
        .begin(
            request(MotionIntent::MoveTo {
                target: pose(MAP, 1.0),
            }),
            authority(true),
            &snapshot(1_000),
            admission(2),
        )
        .expect("move request is admitted");
    orchestrator
        .heartbeat(SESSION, time(100), time(850))
        .expect("heartbeat extends live lease");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    let status = orchestrator
        .check_watchdog(
            time(849),
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(849),
            &mut device,
        )
        .expect("healthy watchdog check is coherent");

    assert!(matches!(
        status,
        MotionStepOutcome::Advanced(WatchdogStatus::Healthy { valid_until })
            if valid_until == time(850)
    ));
    assert_eq!(device.last_action, None);
    assert_eq!(orchestrator.phase(), MotionExecutionPhase::Active);
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("heartbeat history replays");
}

#[test]
fn test_cross_clock_heartbeat_preserves_receipt_time_and_expires_exclusively() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let lease = SessionLease::new(SESSION, watchdog_time(0), watchdog_time(80))
        .expect("source-clock lease is coherent");
    let validity = PermitValidity::new(
        time(30),
        time(900),
        PermitUseLimit::new(1).expect("fallback permit use is non-zero"),
    )
    .expect("permit validity is coherent");
    orchestrator
        .begin(
            request(MotionIntent::MoveTo {
                target: pose(MAP, 1.0),
            }),
            authority(true),
            &snapshot(1_000),
            MotionAdmissionConfig::new_with_lease_check(
                time(20),
                validity,
                OrphanBehavior::ControlledStop,
                lease,
                watchdog_time(20),
            ),
        )
        .expect("cross-clock lease is admitted after a source-clock check");
    orchestrator
        .heartbeat_observed(SESSION, watchdog_time(40), watchdog_time(100), time(40))
        .expect("source heartbeat enters execution time without timestamp rewriting");
    let mut device = TestDevice::healthy(MotionObservation::new(
        DEVICE,
        time(820),
        pose(MAP, 0.0),
        PlanarVelocity::stationary(BODY),
    ));
    let status = orchestrator
        .check_watchdog_observed(
            watchdog_time(100),
            time(60),
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(60),
            &mut device,
        )
        .expect("exact source-clock deadline dispatches fallback");

    assert!(matches!(
        status,
        MotionStepOutcome::Advanced(WatchdogStatus::FallbackDispatched(_))
    ));
    assert!(orchestrator.events().any(|event| {
        matches!(
            event.payload(),
            ExecutionEventPayload::WatchdogHeartbeat {
                received_at,
                applied_at,
                ..
            } if received_at == watchdog_time(40) && applied_at == time(40)
        )
    }));
    assert!(orchestrator.events().any(|event| {
        matches!(
            event.payload(),
            ExecutionEventPayload::WatchdogExpired {
                detected_at,
                handled_at,
                ..
            } if detected_at == watchdog_time(100) && handled_at == time(60)
        )
    }));
    orchestrator
        .observe(&device, time(820))
        .expect("watchdog fallback state is observed");
    let receipt = match orchestrator
        .verify(
            MotionVerificationTiming::new(time(830), time(835))
                .expect("verification timing is coherent"),
        )
        .expect("watchdog fallback verifies")
    {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(_) => panic!("expired session cannot complete normally"),
    };
    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Cancelled {
            reason: CancellationReason::SessionEnded,
            occurred_at,
        } if occurred_at == time(60)
    ));
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("dual-clock watchdog history replays without fabricated ordering");
}

#[test]
fn test_watchdog_expiry_dispatches_and_verifies_controlled_stop() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    orchestrator
        .begin(
            request(MotionIntent::MoveTo {
                target: pose(MAP, 1.0),
            }),
            authority(true),
            &snapshot(1_000),
            admission(1),
        )
        .expect("move request is admitted");
    let observation = MotionObservation::new(
        DEVICE,
        time(820),
        pose(MAP, 0.25),
        PlanarVelocity::stationary(BODY),
    );
    let mut device = TestDevice::healthy(observation);
    let status = orchestrator
        .check_watchdog(
            time(800),
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(800),
            &mut device,
        )
        .expect("exclusive deadline triggers fallback");

    assert!(matches!(
        status,
        MotionStepOutcome::Advanced(WatchdogStatus::FallbackDispatched(_))
    ));
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    assert!(matches!(
        orchestrator.observe(&device, time(820)),
        Ok(MotionStepOutcome::Advanced(
            MotionObservationProgress::ReadyToVerify(_)
        ))
    ));
    let receipt = match orchestrator
        .verify(
            MotionVerificationTiming::new(time(830), time(835))
                .expect("test verification timing is ordered"),
        )
        .expect("fallback verification is coherent")
    {
        MotionStepOutcome::Terminated(receipt) => receipt,
        MotionStepOutcome::Advanced(_) => panic!("expired session cannot complete successfully"),
    };

    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Cancelled {
            reason: CancellationReason::SessionEnded,
            occurred_at,
        } if occurred_at == time(800)
    ));
    assert_eq!(receipt.recorded_at(), time(835));
    assert_eq!(orchestrator.phase(), MotionExecutionPhase::Terminal);
    let replay = CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("watchdog fallback history replays");
    assert_eq!(replay.phase(), ReplayPhase::Terminal);
}

#[test]
fn test_late_heartbeat_is_rejected_without_changing_active_execution() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    admit_stop(&mut orchestrator).expect("stop request is admitted");
    let event_count = orchestrator.event_count();

    assert!(matches!(
        orchestrator.heartbeat(SESSION, time(800), time(900)),
        Err(MotionExecutionError::Lease(
            SessionLeaseError::AlreadyExpired { .. }
        ))
    ));
    assert_eq!(orchestrator.event_count(), event_count);
    assert_eq!(orchestrator.phase(), MotionExecutionPhase::Active);
}

#[test]
fn test_expired_initial_lease_fails_before_permit_is_recorded() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    let validity = PermitValidity::new(
        time(30),
        time(900),
        PermitUseLimit::new(1).expect("permit use is non-zero"),
    )
    .expect("permit validity is coherent");
    let expired_lease =
        SessionLease::new(SESSION, time(0), time(25)).expect("lease interval is coherent");
    let outcome = orchestrator
        .begin(
            request(MotionIntent::Stop),
            authority(true),
            &snapshot(100),
            MotionAdmissionConfig::new(
                time(20),
                validity,
                OrphanBehavior::ControlledStop,
                expired_lease,
            ),
        )
        .expect("expired admission is a terminal domain outcome");

    assert!(matches!(
        outcome,
        MotionStepOutcome::Terminated(receipt)
            if matches!(receipt.termination(), ExecutionTermination::Failed {
                stage: ExecutionStage::Permit,
                reason: ExecutionFailureReason::DeadlineExceeded,
                ..
            })
    ));
    assert!(
        !orchestrator
            .events()
            .any(|event| event.kind() == kinetra_core::ExecutionEventKind::PermitIssued)
    );
    assert!(orchestrator.events().any(|event| matches!(event.payload(),
        kinetra_core::ExecutionEventPayload::AdmissionLeaseExpired { session_id, heartbeat_at, valid_until, checked_at, rejected_at }
        if session_id == SESSION && heartbeat_at == time(0) && valid_until == time(25)
            && checked_at == validity.issued_at() && rejected_at == validity.issued_at()
    )));
    CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("expired admission history replays");
}

#[test]
fn test_unsupported_orphan_behaviors_are_rejected_before_admission() {
    let mut orchestrator = orchestrator(EventId::from_u128(1));
    for requested in [
        OrphanBehavior::HoldPosition,
        OrphanBehavior::SafeStand,
        OrphanBehavior::TorqueOff,
        OrphanBehavior::OperatorTakeover,
    ] {
        assert_eq!(
            orchestrator.begin(
                request(MotionIntent::MoveTo {
                    target: pose(MAP, 1.0),
                }),
                authority(true),
                &snapshot(100),
                admission_with_behavior(1, requested),
            ),
            Err(MotionExecutionError::UnsupportedOrphanBehavior { requested })
        );
        assert_eq!(orchestrator.phase(), MotionExecutionPhase::Ready);
        assert_eq!(orchestrator.event_count(), 0);
    }

    assert!(matches!(
        admit_stop(&mut orchestrator),
        Ok(MotionStepOutcome::Advanced(()))
    ));
}

mod cancellation_tests;
mod control_loop_tests;
mod dispatch_clock_tests;
mod fallback_tests;
mod model_tests;
mod observed_observation_tests;
mod observed_stage_tests;

fn world_fixture(
    x: f64,
    entity_expiry: u64,
    deadline: u64,
    capacity: usize,
) -> (
    crate::WorldMotionExecutionOrchestrator,
    crate::WorldMotionSkillRequest,
    crate::WorldEntityCatalog<1>,
    crate::WorldMotionProfile,
) {
    use crate::{CapabilityRegistry, RegistryCapacity, WorldMotionSkillBridge, WorldMoveToSkill};
    use kinetra_core::{
        CancellationSupport, CapabilityDescriptor, CapabilityEvidence, ConfigurationRevision,
        InvocationId, LifecycleState, OperatingMode, Skill, SkillContext, SkillDescriptor, SkillId,
        SkillRequirementLimit, SkillRevision, WorldEntityClass, WorldEntityConfidence,
        WorldEntityGeometry, WorldEntityId, WorldEntityRecord, WorldEntitySelection,
    };
    let record = WorldEntityRecord::new(
        WorldEntityId::from_u128(100),
        WorldEntityClass::Landmark,
        WorldEntityGeometry::point(pose(MAP, x)),
        WorldEntityConfidence::new(0.9).expect("confidence"),
        StateVersion::new(1),
        SOURCE,
        time(0),
        time(entity_expiry),
    )
    .expect("record");
    let mut catalog = crate::WorldEntityCatalog::<1>::new().expect("catalog");
    let revision = catalog.publish(record).expect("publish");
    let profile =
        crate::WorldMotionProfile::new(MAP, WorldEntityConfidence::new(0.8).expect("confidence"));
    let mut registry = CapabilityRegistry::new(RegistryCapacity::new(1).expect("capacity"));
    registry
        .register(CapabilityDescriptor::new(
            CAPABILITY,
            DEVICE,
            LifecycleState::Running,
            OperatingMode::Autonomous,
            true,
        ))
        .expect("registration");
    let evidence = CapabilityEvidence::new(
        Health::new(HealthStatus::Healthy, time(0)),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        Some(ConfigurationRevision::new(1)),
        time(1_000),
    )
    .expect("evidence");
    let availability = registry
        .evaluate(CAPABILITY, evidence, time(0))
        .expect("availability");
    let skill_id = SkillId::from_u128(101);
    let skill_revision = SkillRevision::new(1).expect("revision");
    let descriptor = SkillDescriptor::new(
        skill_id,
        skill_revision,
        &[CAPABILITY],
        SkillRequirementLimit::new(1).expect("limit"),
        CancellationSupport::Supported,
    )
    .expect("descriptor");
    let context = SkillContext::new(
        InvocationId::from_u128(102),
        EXECUTION,
        INTENT,
        skill_id,
        skill_revision,
        PRINCIPAL,
        SESSION,
        CAPABILITY,
        time(0),
        time(deadline),
        availability,
    )
    .expect("context");
    let invocation =
        crate::WorldMotionSkillInvocation::new(WorldEntitySelection::new(record, revision));
    let proposal = WorldMoveToSkill::new(descriptor, profile)
        .propose(&invocation, context)
        .expect("proposal");
    let request =
        WorldMotionSkillBridge::bridge(proposal, &registry, profile, time(0)).expect("bridge");
    let owner = crate::WorldMotionExecutionOrchestrator::new(
        EPISODE,
        EventBufferCapacity::new(capacity).expect("capacity"),
        EventId::from_u128(1),
        policy(),
        safety(),
        verifier(),
        profile,
    );
    (owner, request, catalog, profile)
}

fn world_projection(catalog: &crate::WorldEntityCatalog<1>) -> crate::WorldMotionProjection {
    crate::WorldMotionProjection::from_catalog(catalog, kinetra_core::WorldEntityId::from_u128(100))
}

#[test]
fn world_owner_completes_measured_stop_and_replays_actual_journal() {
    let (mut owner, request, catalog, profile) = world_fixture(0.0, 800, 700, 64);
    let current = world_projection(&catalog);
    assert!(matches!(
        owner.begin(
            request,
            authority(true),
            &snapshot(1_000),
            admission(3),
            current
        ),
        Ok(MotionStepOutcome::Advanced(()))
    ));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    assert!(matches!(
        owner.dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(1_000),
            policy_deadline(),
            cycle(),
            current,
            &mut device
        ),
        Ok(MotionStepOutcome::Advanced(_))
    ));
    assert_eq!(device.dispatch_count, 1);
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    owner.observe(&device, time(65)).expect("measured feedback");
    assert_eq!(
        owner
            .verify(
                current,
                verification_timing(),
                FALLBACK_ACTION,
                &snapshot(1_000),
                fallback_timing(70),
                &mut device
            )
            .expect("verify"),
        MotionStepOutcome::Advanced(crate::WorldMotionVerificationProgress::Completed)
    );
    assert!(owner.completed_receipt().is_some());
    let replay = CausalReplay::replay_world(
        EXECUTION,
        owner.events(),
        owner.event_loss(),
        crate::WorldReplayConfig::new(profile, verifier()),
    )
    .expect("actual owner journal");
    assert_eq!(replay.phase(), ReplayPhase::Completed);
}

#[test]
fn world_owner_scene_change_dispatches_only_stop_and_retains_failure() {
    let (mut owner, request, mut catalog, profile) = world_fixture(1.0, 800, 700, 64);
    owner
        .begin(
            request,
            authority(true),
            &snapshot(1_000),
            admission(3),
            world_projection(&catalog),
        )
        .expect("begin");
    let retained = request.proposal().intent().selection().record();
    catalog
        .publish(
            kinetra_core::WorldEntityRecord::new(
                retained.entity_id(),
                retained.class(),
                retained.geometry(),
                retained.confidence(),
                StateVersion::new(2),
                SOURCE,
                time(0),
                time(800),
            )
            .expect("new record"),
        )
        .expect("new scene revision");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    owner
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(1_000),
            policy_deadline(),
            cycle(),
            world_projection(&catalog),
            &mut device,
        )
        .expect("fault stop");
    assert_eq!(device.dispatch_count, 1);
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    owner.observe(&device, time(65)).expect("observe stop");
    assert!(matches!(
        owner.verify(
            world_projection(&catalog),
            verification_timing(),
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(70),
            &mut device
        ),
        Ok(MotionStepOutcome::Terminated(_))
    ));
    let replay = CausalReplay::replay_world(
        EXECUTION,
        owner.events(),
        owner.event_loss(),
        crate::WorldReplayConfig::new(profile, verifier()),
    )
    .expect("stop journal");
    assert_eq!(
        replay.termination(),
        owner
            .terminal_receipt()
            .map(kinetra_core::ExecutionTerminalReceipt::termination)
    );
}

#[test]
fn world_owner_rechecks_exclusive_expiry_at_actual_device_handoff() {
    let (mut owner, request, catalog, profile) = world_fixture(1.0, 55, 55, 64);
    let current = world_projection(&catalog);
    owner
        .begin(
            request,
            authority(true),
            &snapshot(1_000),
            admission(3),
            current,
        )
        .expect("begin");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    owner
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(1_000),
            policy_deadline(),
            cycle(),
            current,
            &mut device,
        )
        .expect("expiry stop");
    assert_eq!(device.dispatch_count, 1);
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    owner.observe(&device, time(65)).expect("observe");
    owner
        .verify(
            current,
            verification_timing(),
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(70),
            &mut device,
        )
        .expect("verify stop");
    CausalReplay::replay_world(
        EXECUTION,
        owner.events(),
        owner.event_loss(),
        crate::WorldReplayConfig::new(profile, verifier()),
    )
    .expect("handoff expiry replay");
}

#[test]
fn world_owner_rejects_coordinate_clamping_before_permit_activation() {
    let (mut owner, request, catalog, _) = world_fixture(6.0, 800, 700, 64);
    assert!(matches!(
        owner.begin(
            request,
            authority(true),
            &snapshot(1_000),
            admission(3),
            world_projection(&catalog)
        ),
        Ok(MotionStepOutcome::Terminated(_))
    ));
    assert!(
        !owner
            .events()
            .any(|e| matches!(e.payload(), ExecutionEventPayload::PermitIssued { .. }))
    );
}

#[test]
fn world_owner_insufficient_admission_reserve_is_atomic() {
    let (mut owner, request, catalog, _) = world_fixture(1.0, 800, 700, 18);
    assert!(matches!(
        owner.begin(
            request,
            authority(true),
            &snapshot(1_000),
            admission(3),
            world_projection(&catalog)
        ),
        Err(MotionExecutionError::Recording(
            crate::RecorderError::InsufficientCapacity
        ))
    ));
    assert_eq!(owner.phase(), MotionExecutionPhase::Ready);
    assert_eq!(owner.events().count(), 0);
    assert_eq!(owner.event_loss(), None);
}

#[test]
fn world_owner_short_task_deadline_stops_while_entity_remains_fresh() {
    let (mut owner, request, catalog, profile) = world_fixture(1.0, 800, 40, 64);
    let current = world_projection(&catalog);
    owner
        .begin(
            request,
            authority(true),
            &snapshot(1_000),
            admission(3),
            current,
        )
        .expect("begin");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    owner
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(1_000),
            policy_deadline(),
            cycle(),
            current,
            &mut device,
        )
        .expect("deadline stop");
    assert_eq!(device.dispatch_count, 1);
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    owner.observe(&device, time(65)).expect("observe");
    owner
        .verify(
            current,
            verification_timing(),
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(70),
            &mut device,
        )
        .expect("verify");
    let replay = CausalReplay::replay_world(
        EXECUTION,
        owner.events(),
        owner.event_loss(),
        crate::WorldReplayConfig::new(profile, verifier()),
    )
    .expect("exclusive task deadline replay");
    assert_eq!(
        replay.termination(),
        owner
            .terminal_receipt()
            .map(kinetra_core::ExecutionTerminalReceipt::termination)
    );
}

#[test]
fn world_owner_pressure_uses_reserved_journal_for_verified_stop() {
    let (mut owner, request, catalog, profile) = world_fixture(1.0, 800, 700, 19);
    let current = world_projection(&catalog);
    owner
        .begin(
            request,
            authority(true),
            &snapshot(1_000),
            admission(3),
            current,
        )
        .expect("begin");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    owner
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(1_000),
            policy_deadline(),
            cycle(),
            current,
            &mut device,
        )
        .expect("pressure stop");
    assert_eq!(device.dispatch_count, 1);
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    owner.observe(&device, time(65)).expect("observe");
    owner
        .verify(
            current,
            verification_timing(),
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(70),
            &mut device,
        )
        .expect("verify");
    assert_eq!(owner.event_loss(), None);
    CausalReplay::replay_world(
        EXECUTION,
        owner.events(),
        owner.event_loss(),
        crate::WorldReplayConfig::new(profile, verifier()),
    )
    .expect("reserved stop replay");
}

#[test]
fn world_owner_final_scene_change_cannot_complete_and_has_reserved_stop_use() {
    let (mut owner, request, catalog, profile) = world_fixture(0.0, 800, 700, 64);
    let current = world_projection(&catalog);
    owner
        .begin(
            request,
            authority(true),
            &snapshot(1_000),
            admission(2),
            current,
        )
        .expect("begin");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    owner
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(1_000),
            policy_deadline(),
            cycle(),
            current,
            &mut device,
        )
        .expect("ordinary stop");
    owner.observe(&device, time(65)).expect("observe");
    let absent =
        super::world_motion::WorldMotionProjection::from_evidence(current.scene_revision(), None);
    assert!(matches!(
        owner.verify(
            absent,
            verification_timing(),
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(70),
            &mut device
        ),
        Ok(MotionStepOutcome::Advanced(
            crate::WorldMotionVerificationProgress::StopDispatched(_)
        ))
    ));
    assert_eq!(device.dispatch_count, 2);
    assert!(owner.completed_receipt().is_none());
    device.observation = MotionObservation::new(
        DEVICE,
        time(90),
        pose(MAP, 0.0),
        PlanarVelocity::stationary(BODY),
    );
    owner
        .observe(&device, time(95))
        .expect("second stop observation");
    let final_timing = MotionVerificationTiming::new(time(100), time(105)).expect("timing");
    owner
        .verify(
            current,
            final_timing,
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(100),
            &mut device,
        )
        .expect("verify fault stop");
    assert!(owner.completed_receipt().is_none());
    CausalReplay::replay_world(
        EXECUTION,
        owner.events(),
        owner.event_loss(),
        crate::WorldReplayConfig::new(profile, verifier()),
    )
    .expect("arrival race replay");
}

#[test]
fn world_owner_task_deadline_at_activation_never_issues_permit() {
    let (mut owner, request, catalog, profile) = world_fixture(1.0, 800, 30, 64);
    assert!(matches!(
        owner.begin(
            request,
            authority(true),
            &snapshot(1_000),
            admission(3),
            world_projection(&catalog)
        ),
        Ok(MotionStepOutcome::Terminated(_))
    ));
    assert!(
        !owner
            .events()
            .any(|e| matches!(e.payload(), ExecutionEventPayload::PermitIssued { .. }))
    );
    CausalReplay::replay_world(
        EXECUTION,
        owner.events(),
        owner.event_loss(),
        crate::WorldReplayConfig::new(profile, verifier()),
    )
    .expect("expired admission journal");
}

#[test]
fn world_owner_final_assessment_rejects_backwards_time_before_writing() {
    let (mut owner, request, catalog, _) = world_fixture(0.0, 800, 700, 64);
    let current = world_projection(&catalog);
    owner
        .begin(
            request,
            authority(true),
            &snapshot(1_000),
            admission(3),
            current,
        )
        .expect("begin");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    owner
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(1_000),
            policy_deadline(),
            cycle(),
            current,
            &mut device,
        )
        .expect("stop");
    owner.observe(&device, time(65)).expect("observe");
    let count = owner.events().count();
    let backwards = MotionVerificationTiming::new(time(64), time(64)).expect("internally ordered");
    assert!(matches!(
        owner.verify(
            current,
            backwards,
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(70),
            &mut device
        ),
        Err(MotionExecutionError::InvalidTiming(_))
    ));
    assert_eq!(owner.events().count(), count);
    assert_eq!(device.dispatch_count, 1);
    assert_eq!(owner.phase(), MotionExecutionPhase::AwaitingVerification);
    owner
        .verify(
            current,
            verification_timing(),
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(70),
            &mut device,
        )
        .expect("valid retry");
}

#[test]
fn world_owner_repeated_cancellation_cannot_erase_reserved_stop_settlement() {
    let (mut owner, request, catalog, profile) = world_fixture(1.0, 800, 700, 19);
    let current = world_projection(&catalog);
    owner
        .begin(
            request,
            authority(true),
            &snapshot(1_000),
            admission(3),
            current,
        )
        .expect("begin");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    let cancellation = cancellation_request(CancellationReason::CallerRequested, 40);
    owner
        .cancel(cancellation, &snapshot(1_000), &mut device)
        .expect("cancel stop");
    let retained = owner.events().count();
    assert!(matches!(
        owner.cancel(cancellation, &snapshot(1_000), &mut device),
        Err(MotionExecutionError::Recording(
            crate::RecorderError::InsufficientCapacity
        ))
    ));
    assert_eq!(owner.events().count(), retained);
    assert_eq!(device.dispatch_count, 1);
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    owner.observe(&device, time(65)).expect("stop feedback");
    owner
        .verify(
            current,
            verification_timing(),
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(70),
            &mut device,
        )
        .expect("stop settlement");
    assert_eq!(owner.event_loss(), None);
    CausalReplay::replay_world(
        EXECUTION,
        owner.events(),
        owner.event_loss(),
        crate::WorldReplayConfig::new(profile, verifier()),
    )
    .expect("cancel replay");
}

#[test]
fn world_owner_final_task_expiry_requires_new_stop_despite_fresh_entity() {
    let (mut owner, request, catalog, profile) = world_fixture(0.0, 800, 70, 64);
    let current = world_projection(&catalog);
    owner
        .begin(
            request,
            authority(true),
            &snapshot(1_000),
            admission(2),
            current,
        )
        .expect("begin");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    owner
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(1_000),
            policy_deadline(),
            cycle(),
            current,
            &mut device,
        )
        .expect("ordinary stop");
    owner.observe(&device, time(65)).expect("observe");
    assert!(matches!(
        owner.verify(
            current,
            verification_timing(),
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(70),
            &mut device
        ),
        Ok(MotionStepOutcome::Advanced(
            crate::WorldMotionVerificationProgress::StopDispatched(_)
        ))
    ));
    assert_eq!(device.dispatch_count, 2);
    assert!(owner.completed_receipt().is_none());
    device.observation = MotionObservation::new(
        DEVICE,
        time(90),
        pose(MAP, 0.0),
        PlanarVelocity::stationary(BODY),
    );
    owner.observe(&device, time(95)).expect("stop feedback");
    owner
        .verify(
            current,
            MotionVerificationTiming::new(time(100), time(105)).expect("timing"),
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(100),
            &mut device,
        )
        .expect("stop verify");
    CausalReplay::replay_world(
        EXECUTION,
        owner.events(),
        owner.event_loss(),
        crate::WorldReplayConfig::new(profile, verifier()),
    )
    .expect("final task expiry replay");
}

fn world_agent_session(
    seed: &crate::WorldMotionSkillRequest,
    profile: crate::WorldMotionProfile,
    world: bool,
) -> (crate::AgentSession, crate::AgentInvocationHandle) {
    use kinetra_core::{
        CancellationSupport, CapabilityDescriptor, CapabilityEvidence, ConfigurationRevision,
        LifecycleState, OperatingMode, SkillDescriptor, SkillRequirementLimit,
    };
    let proposal = seed.proposal();
    let mut capabilities =
        crate::CapabilityRegistry::new(crate::RegistryCapacity::new(1).expect("capacity"));
    capabilities
        .register(CapabilityDescriptor::new(
            CAPABILITY,
            DEVICE,
            LifecycleState::Running,
            OperatingMode::Autonomous,
            true,
        ))
        .expect("capability");
    let descriptor = SkillDescriptor::new(
        proposal.skill_id(),
        proposal.revision(),
        &[CAPABILITY],
        SkillRequirementLimit::new(1).expect("limit"),
        CancellationSupport::Supported,
    )
    .expect("descriptor");
    let mut skills = crate::SkillRegistry::new(
        crate::RegistryCapacity::new(1).expect("capacity"),
        SkillRequirementLimit::new(1).expect("limit"),
    );
    skills.register(descriptor, &capabilities).expect("skill");
    let edge = crate::AgentEdge::new(
        capabilities,
        skills,
        crate::RegistryCapacity::new(1).expect("capacity"),
    )
    .expect("edge");
    let mut session = crate::AgentSession::new(
        edge,
        PRINCIPAL,
        SessionLease::new(SESSION, time(0), time(800)).expect("accepted lease"),
    );
    let evidence = CapabilityEvidence::new(
        Health::new(HealthStatus::Healthy, time(0)),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        Some(ConfigurationRevision::new(1)),
        time(1_000),
    )
    .expect("evidence");
    let handle = if world {
        session.invoke_world_motion(
            proposal.invocation_id(),
            proposal.skill_id(),
            proposal.revision(),
            CAPABILITY,
            crate::WorldMotionSkillInvocation::new(proposal.intent().selection()),
            profile,
            evidence,
            time(0),
            proposal.deadline(),
        )
    } else {
        session.invoke_motion(
            proposal.invocation_id(),
            proposal.skill_id(),
            proposal.revision(),
            CAPABILITY,
            crate::MotionSkillInvocation::move_to(proposal.intent().target()),
            evidence,
            time(0),
            proposal.deadline(),
        )
    }
    .expect("session admission");
    (session, handle)
}

#[test]
fn world_agent_owner_executes_the_retained_request_and_replays_measured_result() {
    let (mut owner, seed, catalog, profile) = world_fixture(0.0, 800, 700, 64);
    let (mut session, handle) = world_agent_session(&seed, profile, true);
    let current = world_projection(&catalog);
    assert!(matches!(
        owner.begin_agent(
            &mut session,
            handle,
            authority(true),
            &snapshot(1_000),
            admission(3),
            current
        ),
        Ok(MotionStepOutcome::Advanced(()))
    ));
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    owner
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(1_000),
            policy_deadline(),
            cycle(),
            current,
            &mut device,
        )
        .expect("dispatch");
    owner.observe(&device, time(65)).expect("observe");
    owner
        .verify(
            current,
            verification_timing(),
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(70),
            &mut device,
        )
        .expect("verify");
    assert_eq!(device.dispatch_count, 1);
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    assert!(owner.events().any(
        |e| matches!(e.payload(), ExecutionEventPayload::WorldIntentProposed { proposal }
        if proposal.execution_id() == ExecutionId::from_u128(1)
            && proposal.intent().selection() == seed.proposal().intent().selection())
    ));
    let replay = CausalReplay::replay_world(
        ExecutionId::from_u128(1),
        owner.events(),
        owner.event_loss(),
        crate::WorldReplayConfig::new(profile, verifier()),
    )
    .expect("Agent retained request journal");
    assert_eq!(replay.phase(), ReplayPhase::Completed);
}

#[test]
fn world_agent_owner_rejects_foreign_revoked_and_substituted_lease_before_recording() {
    let (mut owner, seed, catalog, profile) = world_fixture(0.0, 800, 700, 64);
    let (mut session, handle) = world_agent_session(&seed, profile, true);
    let foreign =
        crate::AgentInvocationHandle::new(handle.invocation_id(), SessionId::from_u128(99));
    assert!(matches!(
        owner.begin_agent(
            &mut session,
            foreign,
            authority(true),
            &snapshot(1_000),
            admission(3),
            world_projection(&catalog)
        ),
        Err(MotionExecutionError::AgentAdmission(
            crate::AgentSessionError::Edge(crate::AgentEdgeError::SessionMismatch { .. })
        ))
    ));
    let alternate = MotionAdmissionConfig::new(
        time(20),
        admission(3).permit_validity(),
        OrphanBehavior::ControlledStop,
        SessionLease::new(SESSION, time(0), time(799)).expect("different accepted lease"),
    );
    assert_eq!(
        owner.begin_agent(
            &mut session,
            handle,
            authority(true),
            &snapshot(1_000),
            alternate,
            world_projection(&catalog)
        ),
        Err(MotionExecutionError::AgentLeaseMismatch)
    );
    session
        .revoke(time(20))
        .expect("disconnect before owner activation");
    assert!(matches!(
        owner.begin_agent(
            &mut session,
            handle,
            authority(true),
            &snapshot(1_000),
            admission(3),
            world_projection(&catalog)
        ),
        Err(MotionExecutionError::AgentAdmission(
            crate::AgentSessionError::SessionRevoked { .. }
        ))
    ));
    assert_eq!(owner.events().count(), 0);
    assert_eq!(owner.phase(), MotionExecutionPhase::Ready);
}

#[test]
fn world_agent_owner_rejects_coordinate_request_and_already_started_invocation() {
    let (mut owner, seed, catalog, profile) = world_fixture(0.0, 800, 700, 64);
    let (mut coordinate, coordinate_handle) = world_agent_session(&seed, profile, false);
    assert_eq!(
        owner.begin_agent(
            &mut coordinate,
            coordinate_handle,
            authority(true),
            &snapshot(1_000),
            admission(3),
            world_projection(&catalog)
        ),
        Err(MotionExecutionError::AgentAdmission(
            crate::AgentSessionError::Edge(crate::AgentEdgeError::WorldRequestRequired)
        ))
    );
    let (mut session, handle) = world_agent_session(&seed, profile, true);
    let progress = kinetra_core::SkillRunProgress::new(
        ExecutionId::from_u128(1),
        handle.invocation_id(),
        kinetra_core::SkillProgressVersion::from_u64(1),
        time(20),
        kinetra_core::PlanStepCount::new(1),
        kinetra_core::PlanStepCount::new(0),
        None,
        None,
        kinetra_core::SkillRunPhase::Ready,
    );
    session
        .publish_progress(handle, progress)
        .expect("already executing");
    assert_eq!(
        owner.begin_agent(
            &mut session,
            handle,
            authority(true),
            &snapshot(1_000),
            admission(3),
            world_projection(&catalog)
        ),
        Err(MotionExecutionError::AgentAdmission(
            crate::AgentSessionError::Edge(crate::AgentEdgeError::RequestNotPending)
        ))
    );
    assert_eq!(owner.events().count(), 0);
}

#[test]
fn world_agent_owner_claim_prevents_second_owner_without_consuming_preflight_retry() {
    let (mut too_small, seed, catalog, profile) = world_fixture(0.0, 800, 700, 18);
    let (mut session, handle) = world_agent_session(&seed, profile, true);
    let current = world_projection(&catalog);
    assert!(matches!(
        too_small.begin_agent(
            &mut session,
            handle,
            authority(true),
            &snapshot(1_000),
            admission(3),
            current
        ),
        Err(MotionExecutionError::Recording(
            crate::RecorderError::InsufficientCapacity
        ))
    ));
    assert_eq!(too_small.events().count(), 0);
    let (mut owner, _, _, _) = world_fixture(0.0, 800, 700, 64);
    owner
        .begin_agent(
            &mut session,
            handle,
            authority(true),
            &snapshot(1_000),
            admission(3),
            current,
        )
        .expect("unclaimed preflight retry");
    let (mut second, _, _, _) = world_fixture(0.0, 800, 700, 64);
    assert_eq!(
        second.begin_agent(
            &mut session,
            handle,
            authority(true),
            &snapshot(1_000),
            admission(3),
            current
        ),
        Err(MotionExecutionError::AgentAdmission(
            crate::AgentSessionError::Edge(crate::AgentEdgeError::RequestNotPending)
        ))
    );
    assert_eq!(second.events().count(), 0);
    assert_eq!(second.phase(), MotionExecutionPhase::Ready);
}

#[test]
fn world_agent_owner_checks_exclusive_session_expiry_at_activation_instant() {
    let (mut owner, seed, catalog, profile) = world_fixture(0.0, 800, 700, 64);
    let (mut session, handle) = world_agent_session(&seed, profile, true);
    let late_validity =
        PermitValidity::new(time(800), time(900), PermitUseLimit::new(3).expect("uses"))
            .expect("validity");
    let config = MotionAdmissionConfig::new(
        time(20),
        late_validity,
        OrphanBehavior::ControlledStop,
        session.lease(),
    );
    assert!(matches!(
        owner.begin_agent(
            &mut session,
            handle,
            authority(true),
            &snapshot(1_000),
            config,
            world_projection(&catalog)
        ),
        Err(MotionExecutionError::AgentAdmission(
            crate::AgentSessionError::SessionExpired { .. }
        ))
    ));
    assert_eq!(owner.events().count(), 0);
    assert_eq!(owner.phase(), MotionExecutionPhase::Ready);
}

#[test]
fn world_session_heartbeat_renews_only_lease_and_rejects_foreign_or_late_updates() {
    let (mut owner, request, catalog, profile) = world_fixture(1.0, 80, 70, 64);
    owner
        .begin(
            request,
            authority(true),
            &snapshot(1_000),
            admission(3),
            world_projection(&catalog),
        )
        .expect("admitted World intent");
    owner
        .heartbeat(SESSION, time(40), time(850))
        .expect("live session extends");
    let original: Vec<_> = owner.events().copied().collect();
    for (session, at, until) in [
        (SessionId::from_u128(999), time(50), time(860)),
        (SESSION, time(850), time(900)),
        (SESSION, time(39), time(860)),
        (SESSION, time(50), time(840)),
    ] {
        assert!(owner.heartbeat(session, at, until).is_err());
        assert_eq!(owner.events().copied().collect::<Vec<_>>(), original);
        assert!(owner.event_loss().is_none());
    }
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    assert!(
        matches!(owner.check_watchdog(time(81),FALLBACK_ACTION,&snapshot(1_000),fallback_timing(81),&mut device)
        .expect("renewed session healthy"),MotionStepOutcome::Advanced(WatchdogStatus::Healthy{valid_until}) if valid_until==time(850))
    );
    assert_eq!(device.dispatch_count, 0);
    owner
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(1_000),
            policy_deadline(),
            MotionCycleTiming::new(time(81), time(82), time(83), time(84))
                .expect("late source command"),
            world_projection(&catalog),
            &mut device,
        )
        .expect("expired entity causes Stop");
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    assert!(owner.events().any(
        |e| matches!(e.payload(),ExecutionEventPayload::WorldMotionChecked{check,..}
        if check.decision()!=kinetra_core::WorldMotionCheckDecision::Allowed)
    ));
    CausalReplay::replay_world(
        EXECUTION,
        owner.events(),
        owner.event_loss(),
        crate::WorldReplayConfig::new(profile, verifier()),
    )
    .expect("World and lease history stays causal");
}

#[test]
fn world_session_watchdog_expires_exclusively_after_motion_and_settles_stop() {
    let (mut owner, request, catalog, profile) = world_fixture(1.0, 800, 700, 64);
    let permit = PermitValidity::new(time(30), time(900), PermitUseLimit::new(3).expect("uses"))
        .expect("permit");
    let config = MotionAdmissionConfig::new(
        time(20),
        permit,
        OrphanBehavior::ControlledStop,
        SessionLease::new(SESSION, time(0), time(80)).expect("finite lease"),
    );
    owner
        .begin(
            request,
            authority(true),
            &snapshot(1_000),
            config,
            world_projection(&catalog),
        )
        .expect("World begin");
    let mut device = TestDevice::healthy(MotionObservation::new(
        DEVICE,
        time(65),
        pose(MAP, 0.05),
        PlanarVelocity::new(BODY, 1.0, 0.0, 0.0).expect("moving feedback"),
    ));
    owner
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(1_000),
            policy_deadline(),
            cycle(),
            world_projection(&catalog),
            &mut device,
        )
        .expect("movement");
    assert!(matches!(
        device.last_action,
        Some(MotionAction::ApplyVelocity { .. })
    ));
    owner.observe(&device, time(65)).expect("movement observed");
    assert!(matches!(
        owner
            .check_watchdog(
                time(79),
                FALLBACK_ACTION,
                &snapshot(1_000),
                fallback_timing(79),
                &mut device
            )
            .expect("before boundary"),
        MotionStepOutcome::Advanced(WatchdogStatus::Healthy { .. })
    ));
    assert_eq!(device.dispatch_count, 1);
    assert!(matches!(
        owner
            .check_watchdog(
                time(80),
                FALLBACK_ACTION,
                &snapshot(1_000),
                fallback_timing(80),
                &mut device
            )
            .expect("exact boundary"),
        MotionStepOutcome::Advanced(WatchdogStatus::FallbackDispatched(_))
    ));
    assert_eq!(device.dispatch_count, 2);
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    device.observation = MotionObservation::new(
        DEVICE,
        time(100),
        pose(MAP, 0.05),
        PlanarVelocity::stationary(BODY),
    );
    owner
        .observe(&device, time(100))
        .expect("actual fixture Stop feedback");
    owner
        .verify(
            world_projection(&catalog),
            MotionVerificationTiming::new(time(105), time(110)).expect("verify"),
            ActionId::from_u128(99),
            &snapshot(1_000),
            fallback_timing(105),
            &mut device,
        )
        .expect("terminal Stop verification");
    let receipt = owner.terminal_receipt().expect("terminal receipt");
    assert!(
        matches!(receipt.termination(),ExecutionTermination::Cancelled{reason:CancellationReason::SessionEnded,occurred_at} if occurred_at==time(80))
    );
    assert!(owner.completed_receipt().is_none());
    let replay = CausalReplay::replay_world(
        EXECUTION,
        owner.events(),
        owner.event_loss(),
        crate::WorldReplayConfig::new(profile, verifier()),
    )
    .expect("watchdog World replay");
    assert_eq!(replay.phase(), ReplayPhase::Terminal);
}

#[test]
fn world_session_cross_clock_watchdog_preserves_original_source_times_and_replays() {
    let (mut owner, request, catalog, profile) = world_fixture(1.0, 800, 700, 64);
    let permit = PermitValidity::new(time(30), time(900), PermitUseLimit::new(2).expect("uses"))
        .expect("permit");
    owner
        .begin(
            request,
            authority(true),
            &snapshot(1_000),
            MotionAdmissionConfig::new_with_lease_check(
                time(20),
                permit,
                OrphanBehavior::ControlledStop,
                SessionLease::new(SESSION, watchdog_time(0), watchdog_time(80)).expect("lease"),
                watchdog_time(20),
            ),
            world_projection(&catalog),
        )
        .expect("source-clock admission");
    owner
        .heartbeat_observed(SESSION, watchdog_time(40), watchdog_time(100), time(40))
        .expect("separate application time");
    let mut device = TestDevice::healthy(MotionObservation::new(
        DEVICE,
        time(80),
        pose(MAP, 0.0),
        PlanarVelocity::stationary(BODY),
    ));
    owner
        .check_watchdog_observed(
            watchdog_time(99),
            time(50),
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(50),
            &mut device,
        )
        .expect("healthy source boundary");
    assert_eq!(device.dispatch_count, 0);
    owner
        .check_watchdog_observed(
            watchdog_time(100),
            time(60),
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(60),
            &mut device,
        )
        .expect("source-clock expiry");
    assert_eq!(device.last_action, Some(MotionAction::Stop));
    assert!(owner.events().any(
        |e| matches!(e.payload(),ExecutionEventPayload::WatchdogHeartbeat{received_at,applied_at,..}
        if received_at==watchdog_time(40)&&applied_at==time(40))
    ));
    assert!(owner.events().any(
        |e| matches!(e.payload(),ExecutionEventPayload::WatchdogExpired{detected_at,handled_at,..}
        if detected_at==watchdog_time(100)&&handled_at==time(60))
    ));
    owner.observe(&device, time(80)).expect("Stop feedback");
    owner
        .verify(
            world_projection(&catalog),
            MotionVerificationTiming::new(time(85), time(90)).expect("verify"),
            ActionId::from_u128(99),
            &snapshot(1_000),
            fallback_timing(85),
            &mut device,
        )
        .expect("terminal verification");
    let replay = CausalReplay::replay_world(
        EXECUTION,
        owner.events(),
        owner.event_loss(),
        crate::WorldReplayConfig::new(profile, verifier()),
    )
    .expect("original cross-clock World history");
    assert_eq!(replay.phase(), ReplayPhase::Terminal);
    assert!(owner.completed_receipt().is_none());
}

#[test]
fn world_session_heartbeat_pressure_preserves_reserved_stop_and_healthy_checks() {
    let (mut owner, request, catalog, profile) = world_fixture(1.0, 950, 850, 32);
    owner
        .begin(
            request,
            authority(true),
            &snapshot(1_000),
            admission(2),
            world_projection(&catalog),
        )
        .expect("bounded owner");
    let mut until = time(800);
    let mut stopped = false;
    for i in 0..32 {
        let before: Vec<_> = owner.events().copied().collect();
        match owner.heartbeat(SESSION, time(40 + i), time(810 + i)) {
            Ok(()) => until = time(810 + i),
            Err(MotionExecutionError::Recording(_)) => {
                assert_eq!(owner.events().copied().collect::<Vec<_>>(), before);
                assert!(owner.event_loss().is_none());
                stopped = true;
                break;
            }
            Err(error) => panic!("unexpected {error:?}"),
        }
    }
    assert!(
        stopped,
        "finite heartbeats must leave the Stop reserve intact"
    );
    let mut device = TestDevice::healthy(MotionObservation::new(
        DEVICE,
        time(until.as_nanos() + 20),
        pose(MAP, 0.0),
        PlanarVelocity::stationary(BODY),
    ));
    owner
        .check_watchdog(
            time(until.as_nanos() - 1),
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(until.as_nanos() - 1),
            &mut device,
        )
        .expect("healthy check needs no journal slot");
    assert_eq!(device.dispatch_count, 0);
    owner
        .check_watchdog(
            until,
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(until.as_nanos()),
            &mut device,
        )
        .expect("reserved watchdog Stop");
    owner
        .observe(&device, time(until.as_nanos() + 20))
        .expect("Stop feedback");
    owner
        .verify(
            world_projection(&catalog),
            MotionVerificationTiming::new(time(until.as_nanos() + 25), time(until.as_nanos() + 30))
                .expect("verify"),
            ActionId::from_u128(99),
            &snapshot(1_000),
            fallback_timing(until.as_nanos() + 25),
            &mut device,
        )
        .expect("reserved settlement");
    assert_eq!(owner.phase(), MotionExecutionPhase::Terminal);
    assert!(owner.event_loss().is_none());
    assert!(owner.completed_receipt().is_none());
    assert_eq!(
        CausalReplay::replay_world(
            EXECUTION,
            owner.events(),
            owner.event_loss(),
            crate::WorldReplayConfig::new(profile, verifier())
        )
        .expect("bounded complete journal")
        .phase(),
        ReplayPhase::Terminal
    );
}

// Accepted-source fixtures exercise replay consistency, not physical hardware.
fn settlement_world_source(record: kinetra_core::WorldEntityRecord) -> Vec<ExecutionEvent> {
    let mut catalog = crate::WorldEntityCatalog::<1>::new().expect("source catalog");
    let mut recorder = crate::BoundedEventRecorder::new(
        EpisodeId::from_u128(150),
        EventBufferCapacity::new(2).expect("two source events"),
    );
    catalog
        .publish_frame_with_full_recording(
            [record],
            [EventId::from_u128(152)],
            EventId::from_u128(153),
            &mut recorder,
            ExecutionId::from_u128(151),
            time(0),
        )
        .expect("original accepted frame");
    recorder.events().copied().collect()
}
fn completed_world_settlement_fixture() -> (
    Vec<ExecutionEvent>,
    Vec<ExecutionEvent>,
    crate::WorldReplayConfig,
) {
    let (mut owner, request, catalog, profile) = world_fixture(0.0, 800, 700, 64);
    let source = settlement_world_source(request.proposal().intent().selection().record());
    let current = world_projection(&catalog);
    owner
        .begin(
            request,
            authority(true),
            &snapshot(1_000),
            admission(3),
            current,
        )
        .expect("begin");
    let mut device = TestDevice::healthy(stationary_observation(MAP));
    owner
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(1_000),
            policy_deadline(),
            cycle(),
            current,
            &mut device,
        )
        .expect("trusted device dispatch");
    owner.observe(&device, time(65)).expect("feedback");
    owner
        .verify(
            current,
            verification_timing(),
            FALLBACK_ACTION,
            &snapshot(1_000),
            fallback_timing(70),
            &mut device,
        )
        .expect("verification");
    assert!(owner.completed_receipt().is_some());
    (
        owner.events().copied().collect(),
        source,
        crate::WorldReplayConfig::new(profile, verifier()),
    )
}
#[test]
fn world_child_settlement_requires_original_source_and_terminal_physical_evidence() {
    use crate::{
        ChildSettlementKind, MotionChildSettlementAdapter, WorldChildSettlementAdapter,
        WorldSourceHistory,
    };
    let (events, source, config) = completed_world_settlement_fixture();
    let settlement = WorldChildSettlementAdapter::from_world_sources::<1>(
        EXECUTION,
        &events,
        None,
        WorldSourceHistory::new(&source, source.len() as u64, None).expect("source"),
        config,
    )
    .expect("complete original joined execution");
    assert_eq!(settlement.execution_id(), EXECUTION);
    assert_eq!(settlement.intent_id(), INTENT);
    assert_eq!(settlement.kind(), ChildSettlementKind::VerifiedSuccess);
    assert!(MotionChildSettlementAdapter::from_events(EXECUTION, &events, None).is_err());
    let (mut owner, request, catalog, _) = world_fixture(0.0, 800, 700, 64);
    owner
        .begin(
            request,
            authority(true),
            &snapshot(1_000),
            admission(3),
            world_projection(&catalog),
        )
        .expect("pending execution");
    let pending: Vec<_> = owner.events().copied().collect();
    assert!(matches!(
        WorldChildSettlementAdapter::from_world_sources::<1>(
            EXECUTION,
            &pending,
            None,
            WorldSourceHistory::new(&source, source.len() as u64, None).expect("source"),
            config
        ),
        Err(crate::ChildSettlementError::NotTerminal(_))
    ));
}
#[test]
fn world_child_settlement_refuses_changed_partial_sources_and_preserves_error_cause() {
    use crate::{WorldChildSettlementAdapter, WorldSourceHistory};
    use std::error::Error;
    let (events, source, config) = completed_world_settlement_fixture();
    let record = events
        .iter()
        .find_map(|e| match e.payload() {
            ExecutionEventPayload::WorldIntentProposed { proposal } => {
                Some(proposal.intent().selection().record())
            }
            _ => None,
        })
        .expect("original proposal record");
    let substituted = kinetra_core::WorldEntityRecord::new(
        record.entity_id(),
        record.class(),
        kinetra_core::WorldEntityGeometry::point(pose(MAP, 0.5)),
        record.confidence(),
        record.version(),
        record.source(),
        record.observed_at(),
        record.valid_until(),
    )
    .expect("structurally valid changed source");
    let changed = settlement_world_source(substituted);
    for history in [&changed[..], &source[..1]] {
        let error = WorldChildSettlementAdapter::from_world_sources::<1>(
            EXECUTION,
            &events,
            None,
            WorldSourceHistory::new(history, history.len() as u64, None).expect("bounded source"),
            config,
        )
        .expect_err("source cannot substitute original selection");
        assert!(matches!(error, crate::ChildSettlementError::WorldReplay(_)));
        assert!(error.source().is_some());
    }
    WorldChildSettlementAdapter::from_world_sources::<1>(
        EXECUTION,
        &events,
        None,
        WorldSourceHistory::new(&source, source.len() as u64, None).expect("original source"),
        config,
    )
    .expect("original history remains valid after rejections");
}

#[test]
fn world_child_settlement_records_authority_refusal_before_any_device_effect() {
    let (mut owner, request, catalog, profile) = world_fixture(0.0, 800, 700, 64);
    let source = settlement_world_source(request.proposal().intent().selection().record());
    assert!(matches!(
        owner.begin(
            request,
            authority(false),
            &snapshot(1_000),
            admission(3),
            world_projection(&catalog)
        ),
        Ok(MotionStepOutcome::Terminated(_))
    ));
    let events: Vec<_> = owner.events().copied().collect();
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.payload(), ExecutionEventPayload::Dispatched { .. }))
    );
    let settlement = crate::WorldChildSettlementAdapter::from_world_sources::<1>(
        EXECUTION,
        &events,
        None,
        crate::WorldSourceHistory::new(&source, source.len() as u64, None).expect("source"),
        crate::WorldReplayConfig::new(profile, verifier()),
    )
    .expect("original refused execution");
    assert_eq!(
        settlement.kind(),
        crate::ChildSettlementKind::FailedBeforePhysicalEffect
    );
    assert_eq!(settlement.intent_id(), INTENT);
}
