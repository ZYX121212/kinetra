use super::*;
use crate::{CausalReplay, ReplayPhase};
use kinetra_core::{
    AuthorityEvaluation, ClockDomain, Device, DeviceDispatchAck, DeviceDispatchAckError, DeviceId,
    DispatchableAction, EventId, GripperAction, GripperDevice, GripperForce, GripperObservation,
    GripperVelocity, GripperWidth, Health, HealthStatus, PermitUseLimit, PrincipalId,
    ResourceCapacity, ResourceGeneration, ResourceId, ResourceLease, ResourceRequest, SafetyRuleId,
    StateSourceId, StateVersion, VerificationConclusion,
};
use std::time::Duration;
use std::{error::Error, fmt};

const DEVICE: DeviceId = DeviceId::from_u128(11);
const EXECUTION: ExecutionId = ExecutionId::from_u128(12);
const INTENT: IntentId = IntentId::from_u128(13);
const PRINCIPAL: PrincipalId = PrincipalId::from_u128(14);
const CAPABILITY: CapabilityId = CapabilityId::from_u128(15);
const AUTHORITY: kinetra_core::AuthorityId = kinetra_core::AuthorityId::from_u128(16);
const SOURCE: StateSourceId = StateSourceId::from_u128(17);
const POLICY: PolicyId = PolicyId::from_u128(18);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FakeGripperError {
    Acknowledgement(DeviceDispatchAckError),
    DeviceMismatch,
    ClockUnavailable,
}

impl fmt::Display for FakeGripperError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Acknowledgement(error) => write!(f, "fake acknowledgement: {error}"),
            Self::ClockUnavailable => f.write_str("fake clock unavailable"),
            Self::DeviceMismatch => f.write_str("fake gripper device mismatch"),
        }
    }
}
impl Error for FakeGripperError {}

#[derive(Debug, Clone, PartialEq)]
struct FakeGripper {
    device_id: DeviceId,
    health: Health,
    observation: GripperObservation,
    clock_sample: Option<Result<Timestamp, FakeGripperError>>,
    dispatch_count: usize,
    read_count: std::cell::Cell<usize>,
    fail_read: bool,
}

impl FakeGripper {
    fn new() -> Self {
        Self {
            device_id: DEVICE,
            health: Health::new(HealthStatus::Healthy, time(0)),
            observation: observation(time(0)),
            clock_sample: None,
            dispatch_count: 0,
            read_count: std::cell::Cell::new(0),
            fail_read: false,
        }
    }
}

impl Device for FakeGripper {
    fn id(&self) -> DeviceId {
        self.device_id
    }

    fn health(&self) -> Health {
        self.health
    }
}

impl GripperDevice for FakeGripper {
    type Error = FakeGripperError;

    fn dispatch_timestamp(&self, not_before: Timestamp) -> Result<Timestamp, Self::Error> {
        self.clock_sample.unwrap_or(Ok(not_before))
    }

    fn dispatch(
        &mut self,
        dispatchable: DispatchableAction<GripperAction>,
    ) -> Result<DeviceDispatchAck, Self::Error> {
        self.dispatch_count += 1;
        if dispatchable.scope().device_id() != self.device_id {
            return Err(FakeGripperError::DeviceMismatch);
        }
        let dispatched_at = dispatchable.dispatched_at();
        self.observation = match *dispatchable.action() {
            GripperAction::MoveTo {
                width, force_limit, ..
            } => GripperObservation::new(
                self.device_id,
                dispatched_at,
                width,
                force_limit,
                GripperVelocity::ZERO,
                false,
            ),
            GripperAction::Stop => GripperObservation::new(
                self.device_id,
                dispatched_at,
                self.observation.width(),
                self.observation.force(),
                GripperVelocity::ZERO,
                false,
            ),
        };
        self.health = Health::new(HealthStatus::Healthy, dispatched_at);
        DeviceDispatchAck::new(
            self.device_id,
            dispatchable.subject().execution_id(),
            dispatchable.subject().intent_id(),
            dispatchable.action_id(),
            dispatched_at,
            dispatched_at,
        )
        .map_err(FakeGripperError::Acknowledgement)
    }

    fn observe(&self) -> Result<GripperObservation, Self::Error> {
        self.read_count.set(self.read_count.get() + 1);
        if self.fail_read {
            Err(FakeGripperError::DeviceMismatch)
        } else {
            Ok(self.observation)
        }
    }
}

fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::simulation(21).expect("test clock identity is non-zero"),
        nanos,
    )
}

fn observation(at: Timestamp) -> GripperObservation {
    GripperObservation::new(
        DEVICE,
        at,
        GripperWidth::new(10.0).expect("test width is valid"),
        GripperForce::ZERO,
        GripperVelocity::ZERO,
        false,
    )
}

fn snapshot() -> StateSnapshot<GripperObservation> {
    snapshot_with_ttl(100)
}

fn snapshot_with_ttl(valid_for: u64) -> StateSnapshot<GripperObservation> {
    StateSnapshot::with_ttl(
        observation(time(0)),
        StateVersion::new(1),
        SOURCE,
        time(0),
        Duration::from_nanos(valid_for),
    )
    .expect("test state snapshot is coherent")
}

fn authority() -> AuthorityDecision {
    AuthorityDecision::Allow {
        evaluation: AuthorityEvaluation::new(
            AUTHORITY,
            PRINCIPAL,
            CAPABILITY,
            DEVICE,
            time(0),
            time(100),
        )
        .expect("test authority evidence is coherent"),
    }
}

fn safety() -> GripperSafetyRuntime {
    GripperSafetyRuntime::new(
        SafetyRuleId::from_u128(31),
        SafetyRuleId::from_u128(32),
        30.0,
        8.0,
        10.0,
        2.0,
    )
    .expect("test gripper safety is coherent")
}

fn verifier() -> GripperVerifier {
    GripperVerifier::new(
        crate::GripperVerificationConfig::new(0.01, 0.1, 0.01)
            .expect("test gripper verifier is coherent"),
    )
}

fn request() -> GripperExecutionRequest {
    GripperExecutionRequest::new(
        EXECUTION,
        INTENT,
        PRINCIPAL,
        CAPABILITY,
        DEVICE,
        time(0),
        GripperIntent::Open,
    )
}

#[test]
fn open_intent_reaches_verified_receipt_and_replays() {
    let mut device = FakeGripper::new();
    let permit_validity = PermitValidity::new(
        time(1),
        time(100),
        PermitUseLimit::new(2).expect("permit uses are non-zero"),
    )
    .expect("permit validity is coherent");
    let resource_request = ResourceRequest::new(
        ResourceId::from_u128(71),
        ResourceGeneration::new(1).expect("resource generation is non-zero"),
        EXECUTION,
        ResourceCapacity::new(1).expect("resource capacity is non-zero"),
        0,
        time(1),
        time(100),
    )
    .expect("resource request is coherent");
    let resource_lease = ResourceLease::from_request(resource_request, time(1));
    let config =
        GripperAdmissionConfig::new(time(1), permit_validity, OrphanBehavior::ControlledStop)
            .with_resource_lease(resource_lease);
    let mut orchestrator = GripperExecutionOrchestrator::new(
        EpisodeId::from_u128(41),
        EventBufferCapacity::new(32).expect("event capacity is non-zero"),
        EventId::from_u128(50),
        POLICY,
        safety(),
        verifier(),
    );

    assert!(matches!(
        orchestrator.begin(request(), authority(), &snapshot(), config),
        Ok(GripperStepOutcome::Advanced(()))
    ));
    let dispatch_timing = GripperDispatchTiming::new(time(2), time(3), time(4), time(5))
        .expect("dispatch timing is coherent");
    assert!(matches!(
        orchestrator.dispatch(
            ActionId::from_u128(51),
            &snapshot(),
            dispatch_timing,
            &mut device
        ),
        Ok(GripperStepOutcome::Advanced(_))
    ));
    assert!(matches!(
        orchestrator.observe(&device, time(8)),
        Ok(GripperStepOutcome::Advanced(_))
    ));
    let verification_timing =
        GripperVerificationTiming::new(time(9), time(10)).expect("verification timing is coherent");
    let receipt = match orchestrator.verify(verification_timing) {
        Ok(GripperStepOutcome::Advanced(receipt)) => receipt,
        other => panic!("unexpected gripper result: {other:?}"),
    };
    assert_eq!(receipt.conclusion(), VerificationConclusion::Verified);
    assert_eq!(orchestrator.phase(), GripperExecutionPhase::Completed);
    assert!(orchestrator.terminal_receipt().is_none());
    assert!(orchestrator.events().any(|event| matches!(
        event.payload(),
        kinetra_core::ExecutionEventPayload::PermitUsed { evidence, .. }
            if evidence.resource_lease() == Some(resource_lease)
    )));

    let summary = CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("gripper event stream must replay");
    assert_eq!(summary.phase(), ReplayPhase::Completed);
    assert_eq!(summary.conclusion(), Some(VerificationConclusion::Verified));
}

#[test]
fn rejected_intent_never_reaches_the_device() {
    let device = FakeGripper::new();
    let before = device.health();
    let mut orchestrator = GripperExecutionOrchestrator::new(
        EpisodeId::from_u128(42),
        EventBufferCapacity::new(16).expect("event capacity is non-zero"),
        EventId::from_u128(60),
        POLICY,
        safety(),
        verifier(),
    );
    let rejected = AuthorityDecision::Reject {
        evaluation: AuthorityEvaluation::new(
            AUTHORITY,
            PRINCIPAL,
            CAPABILITY,
            DEVICE,
            time(0),
            time(100),
        )
        .expect("test authority evidence is coherent"),
        reason: kinetra_core::AuthorityReason::CapabilityNotAllowed,
    };
    let validity = PermitValidity::new(
        time(1),
        time(10),
        PermitUseLimit::new(2).expect("permit uses are non-zero"),
    )
    .expect("permit validity is coherent");
    let outcome = orchestrator
        .begin(
            request(),
            rejected,
            &snapshot(),
            GripperAdmissionConfig::new(time(1), validity, OrphanBehavior::ControlledStop),
        )
        .expect("authority rejection is a recorded terminal outcome");
    assert!(matches!(outcome, GripperStepOutcome::Terminated(_)));
    assert_eq!(orchestrator.phase(), GripperExecutionPhase::Terminal);
    assert_eq!(device.health(), before);
}

#[test]
fn stale_command_dispatches_controlled_stop_fallback() {
    let mut device = FakeGripper::new();
    let before = device.health();
    let validity = PermitValidity::new(
        time(1),
        time(100),
        PermitUseLimit::new(2).expect("permit uses are non-zero"),
    )
    .expect("permit validity is coherent");
    let mut orchestrator = GripperExecutionOrchestrator::new(
        EpisodeId::from_u128(43),
        EventBufferCapacity::new(16).expect("event capacity is non-zero"),
        EventId::from_u128(70),
        POLICY,
        safety(),
        verifier(),
    );
    assert!(matches!(
        orchestrator.begin(
            request(),
            authority(),
            &snapshot_with_ttl(2),
            GripperAdmissionConfig::new(time(1), validity, OrphanBehavior::ControlledStop),
        ),
        Ok(GripperStepOutcome::Advanced(()))
    ));
    let timing = GripperDispatchTiming::new(time(2), time(3), time(4), time(5))
        .expect("dispatch timing is coherent");
    let outcome = orchestrator
        .dispatch(
            ActionId::from_u128(71),
            &snapshot_with_ttl(2),
            timing,
            &mut device,
        )
        .expect("stale command dispatches a bounded stop fallback");
    assert!(matches!(outcome, GripperStepOutcome::Advanced(_)));
    assert_ne!(device.health(), before);
    assert_eq!(
        orchestrator.phase(),
        GripperExecutionPhase::AwaitingObservation
    );
    assert!(matches!(
        orchestrator.observe(&device, time(8)),
        Ok(GripperStepOutcome::Advanced(_))
    ));
    let receipt = match orchestrator.verify(
        GripperVerificationTiming::new(time(9), time(10)).expect("verification timing is coherent"),
    ) {
        Ok(GripperStepOutcome::Terminated(receipt)) => receipt,
        other => panic!("unexpected fallback result: {other:?}"),
    };
    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Interrupted { .. }
    ));
    assert_eq!(orchestrator.phase(), GripperExecutionPhase::Terminal);
    assert!(orchestrator.events().any(|event| matches!(
        event.payload(),
        kinetra_core::ExecutionEventPayload::FallbackVerified { .. }
    )));
    let summary = CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("fallback event stream must replay");
    assert_eq!(summary.phase(), ReplayPhase::Terminal);
}

#[test]
fn permit_reserve_dispatches_stop_before_primary_action() {
    let mut device = FakeGripper::new();
    let validity = PermitValidity::new(
        time(1),
        time(100),
        PermitUseLimit::new(1).expect("permit uses are non-zero"),
    )
    .expect("permit validity is coherent");
    let mut orchestrator = GripperExecutionOrchestrator::new(
        EpisodeId::from_u128(44),
        EventBufferCapacity::new(16).expect("event capacity is non-zero"),
        EventId::from_u128(80),
        POLICY,
        safety(),
        verifier(),
    );
    assert!(matches!(
        orchestrator.begin(
            request(),
            authority(),
            &snapshot(),
            GripperAdmissionConfig::new(time(1), validity, OrphanBehavior::ControlledStop),
        ),
        Ok(GripperStepOutcome::Advanced(()))
    ));
    let timing = GripperDispatchTiming::new(time(2), time(3), time(4), time(5))
        .expect("dispatch timing is coherent");
    assert!(matches!(
        orchestrator.dispatch(ActionId::from_u128(81), &snapshot(), timing, &mut device,),
        Ok(GripperStepOutcome::Advanced(_))
    ));
    assert!(orchestrator.events().any(|event| matches!(
        event.payload(),
        kinetra_core::ExecutionEventPayload::FallbackStarted {
            trigger: kinetra_core::FallbackTrigger::PermitReserve,
            ..
        }
    )));
}

#[test]
fn cancellation_uses_controlled_stop_and_retains_cancelled_receipt() {
    let mut device = FakeGripper::new();
    let validity = PermitValidity::new(
        time(1),
        time(100),
        PermitUseLimit::new(2).expect("permit uses are non-zero"),
    )
    .expect("permit validity is coherent");
    let mut orchestrator = GripperExecutionOrchestrator::new(
        EpisodeId::from_u128(45),
        EventBufferCapacity::new(24).expect("event capacity is non-zero"),
        EventId::from_u128(90),
        POLICY,
        safety(),
        verifier(),
    );
    assert!(matches!(
        orchestrator.begin(
            request(),
            authority(),
            &snapshot(),
            GripperAdmissionConfig::new(time(1), validity, OrphanBehavior::ControlledStop),
        ),
        Ok(GripperStepOutcome::Advanced(()))
    ));
    let fallback_timing = GripperFallbackTiming::new(time(3), time(3), time(4), time(5))
        .expect("fallback timing is coherent");
    let cancellation = GripperCancellationRequest::new(
        kinetra_core::CancellationReason::CallerRequested,
        time(3),
        ActionId::from_u128(91),
        fallback_timing,
    );
    assert!(matches!(
        orchestrator.cancel(cancellation, &snapshot(), &mut device),
        Ok(GripperStepOutcome::Advanced(
            GripperCancellationStatus::FallbackDispatched(_)
        ))
    ));
    assert!(matches!(
        orchestrator.observe(&device, time(8)),
        Ok(GripperStepOutcome::Advanced(_))
    ));
    let receipt = match orchestrator.verify(
        GripperVerificationTiming::new(time(9), time(10)).expect("verification timing is coherent"),
    ) {
        Ok(GripperStepOutcome::Terminated(receipt)) => receipt,
        other => panic!("unexpected cancellation result: {other:?}"),
    };
    assert!(matches!(
        receipt.termination(),
        kinetra_core::ExecutionTermination::Cancelled {
            reason: kinetra_core::CancellationReason::CallerRequested,
            ..
        }
    ));
    let summary = CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("cancellation event stream must replay");
    assert_eq!(summary.phase(), ReplayPhase::Terminal);
}

#[test]
fn watchdog_expiry_enters_controlled_stop_and_replays() {
    let mut device = FakeGripper::new();
    let validity = PermitValidity::new(
        time(1),
        time(100),
        PermitUseLimit::new(2).expect("permit uses are non-zero"),
    )
    .expect("permit validity is coherent");
    let lease = SessionLease::new(kinetra_core::SessionId::from_u128(92), time(1), time(10))
        .expect("session lease is coherent");
    let mut orchestrator = GripperExecutionOrchestrator::new(
        EpisodeId::from_u128(46),
        EventBufferCapacity::new(24).expect("event capacity is non-zero"),
        EventId::from_u128(100),
        POLICY,
        safety(),
        verifier(),
    );
    assert!(matches!(
        orchestrator.begin(
            request(),
            authority(),
            &snapshot(),
            GripperAdmissionConfig::new(time(1), validity, OrphanBehavior::ControlledStop)
                .with_session_lease(lease),
        ),
        Ok(GripperStepOutcome::Advanced(()))
    ));
    assert!(matches!(
        orchestrator.watchdog_tick(
            time(2),
            ActionId::from_u128(101),
            &snapshot(),
            GripperFallbackTiming::new(time(2), time(2), time(2), time(2))
                .expect("healthy watchdog timing is coherent"),
            &mut device,
        ),
        Ok(GripperStepOutcome::Advanced(GripperWatchdogStatus::Healthy {
            valid_until
        })) if valid_until == time(10)
    ));
    let watchdog_outcome = orchestrator.watchdog_tick(
        time(10),
        ActionId::from_u128(101),
        &snapshot(),
        GripperFallbackTiming::new(time(11), time(11), time(12), time(13))
            .expect("expired watchdog timing is coherent"),
        &mut device,
    );
    if !matches!(
        watchdog_outcome,
        Ok(GripperStepOutcome::Advanced(
            GripperWatchdogStatus::FallbackDispatched(_)
        ))
    ) {
        panic!("unexpected watchdog outcome: {watchdog_outcome:?}");
    }
    assert!(matches!(
        orchestrator.observe(&device, time(15)),
        Ok(GripperStepOutcome::Advanced(_))
    ));
    let receipt = match orchestrator.verify(
        GripperVerificationTiming::new(time(16), time(17))
            .expect("verification timing is coherent"),
    ) {
        Ok(GripperStepOutcome::Terminated(receipt)) => receipt,
        other => panic!("unexpected watchdog result: {other:?}"),
    };
    assert!(matches!(
        receipt.termination(),
        kinetra_core::ExecutionTermination::Cancelled {
            reason: kinetra_core::CancellationReason::SessionEnded,
            ..
        }
    ));
    let summary = CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("watchdog event stream must replay");
    assert_eq!(summary.phase(), ReplayPhase::Terminal);
}

#[test]
fn resource_lease_expiry_enters_bounded_fallback_and_replays() {
    let mut device = FakeGripper::new();
    let validity = PermitValidity::new(
        time(1),
        time(10),
        PermitUseLimit::new(2).expect("permit uses are non-zero"),
    )
    .expect("permit validity is coherent");
    let resource_request = ResourceRequest::new(
        ResourceId::from_u128(73),
        ResourceGeneration::new(2).expect("resource generation is non-zero"),
        EXECUTION,
        ResourceCapacity::new(1).expect("resource capacity is non-zero"),
        0,
        time(1),
        time(10),
    )
    .expect("resource request is coherent");
    let resource_lease = ResourceLease::from_request(resource_request, time(1));
    let mut orchestrator = GripperExecutionOrchestrator::new(
        EpisodeId::from_u128(47),
        EventBufferCapacity::new(24).expect("event capacity is non-zero"),
        EventId::from_u128(120),
        POLICY,
        safety(),
        verifier(),
    );
    assert!(matches!(
        orchestrator.begin(
            request(),
            authority(),
            &snapshot(),
            GripperAdmissionConfig::new(time(1), validity, OrphanBehavior::ControlledStop)
                .with_resource_lease(resource_lease),
        ),
        Ok(GripperStepOutcome::Advanced(()))
    ));
    let outcome = orchestrator.resource_lease_tick(
        time(10),
        ActionId::from_u128(121),
        &snapshot(),
        GripperFallbackTiming::new(time(11), time(11), time(12), time(13))
            .expect("resource fallback timing is coherent"),
        &mut device,
    );
    let receipt = match outcome {
        Ok(GripperStepOutcome::Terminated(receipt)) => receipt,
        other => panic!("unexpected resource lease outcome: {other:?}"),
    };
    assert!(matches!(
        receipt.termination(),
        kinetra_core::ExecutionTermination::Failed {
            stage: kinetra_core::ExecutionStage::Permit,
            reason: kinetra_core::ExecutionFailureReason::FallbackUnavailable,
            ..
        }
    ));
    assert!(orchestrator.events().any(|event| matches!(
        event.payload(),
        kinetra_core::ExecutionEventPayload::ResourceLeaseExpired {
            resource_id,
            generation,
            valid_until,
            detected_at,
            handled_at,
        } if resource_id == resource_lease.resource_id()
            && generation == resource_lease.generation()
            && valid_until == resource_lease.valid_until()
            && detected_at == time(10)
            && handled_at == time(11)
    )));
    let summary = CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("resource lease event stream must replay");
    assert_eq!(summary.phase(), ReplayPhase::Terminal);
}

#[test]
fn cancellation_preempts_an_in_flight_gripper_action() {
    let mut device = FakeGripper::new();
    let validity = PermitValidity::new(
        time(1),
        time(100),
        PermitUseLimit::new(3).expect("permit uses are non-zero"),
    )
    .expect("permit validity is coherent");
    let mut orchestrator = GripperExecutionOrchestrator::new(
        EpisodeId::from_u128(47),
        EventBufferCapacity::new(32).expect("event capacity is non-zero"),
        EventId::from_u128(110),
        POLICY,
        safety(),
        verifier(),
    );
    assert!(matches!(
        orchestrator.begin(
            request(),
            authority(),
            &snapshot(),
            GripperAdmissionConfig::new(time(1), validity, OrphanBehavior::ControlledStop),
        ),
        Ok(GripperStepOutcome::Advanced(()))
    ));
    assert!(matches!(
        orchestrator.dispatch(
            ActionId::from_u128(111),
            &snapshot(),
            GripperDispatchTiming::new(time(2), time(3), time(4), time(5))
                .expect("dispatch timing is coherent"),
            &mut device,
        ),
        Ok(GripperStepOutcome::Advanced(_))
    ));
    let cancellation = GripperCancellationRequest::new(
        kinetra_core::CancellationReason::Superseded,
        time(6),
        ActionId::from_u128(112),
        GripperFallbackTiming::new(time(6), time(6), time(7), time(8))
            .expect("fallback timing is coherent"),
    );
    assert!(matches!(
        orchestrator.cancel(cancellation, &snapshot(), &mut device),
        Ok(GripperStepOutcome::Advanced(
            GripperCancellationStatus::FallbackDispatched(_)
        ))
    ));
    assert!(matches!(
        orchestrator.observe(&device, time(10)),
        Ok(GripperStepOutcome::Advanced(_))
    ));
    let receipt = match orchestrator.verify(
        GripperVerificationTiming::new(time(11), time(12))
            .expect("verification timing is coherent"),
    ) {
        Ok(GripperStepOutcome::Terminated(receipt)) => receipt,
        other => panic!("unexpected in-flight cancellation result: {other:?}"),
    };
    assert!(matches!(
        receipt.termination(),
        kinetra_core::ExecutionTermination::Cancelled {
            reason: kinetra_core::CancellationReason::Superseded,
            ..
        }
    ));
    let summary = CausalReplay::replay(EXECUTION, orchestrator.events(), orchestrator.event_loss())
        .expect("in-flight cancellation event stream must replay");
    assert_eq!(summary.phase(), ReplayPhase::Terminal);
}

fn clock_test_orchestrator() -> GripperExecutionOrchestrator {
    let mut runtime = GripperExecutionOrchestrator::new(
        EpisodeId::from_u128(45),
        EventBufferCapacity::new(32).expect("capacity"),
        EventId::from_u128(90),
        POLICY,
        safety(),
        verifier(),
    );
    let validity = PermitValidity::new(time(1), time(100), PermitUseLimit::new(3).expect("uses"))
        .expect("validity");
    assert!(matches!(
        runtime.begin(
            request(),
            authority(),
            &snapshot(),
            GripperAdmissionConfig::new(time(1), validity, OrphanBehavior::ControlledStop),
        ),
        Ok(GripperStepOutcome::Advanced(()))
    ));
    runtime
}

#[test]
fn dispatch_clock_faults_and_expiry_never_reach_gripper() {
    let foreign = Timestamp::from_nanos(ClockDomain::monotonic(99).expect("clock"), 6);
    for sample in [
        Ok(time(3)),
        Ok(time(4)),
        Ok(foreign),
        Err(FakeGripperError::ClockUnavailable),
        Ok(time(100)),
        Ok(time(101)),
    ] {
        for fallback in [false, true] {
            let mut runtime = clock_test_orchestrator();
            let mut device = FakeGripper::new();
            device.clock_sample = Some(sample);
            let terminal = if fallback {
                let request = GripperCancellationRequest::new(
                    kinetra_core::CancellationReason::CallerRequested,
                    time(3),
                    ActionId::from_u128(91),
                    GripperFallbackTiming::new(time(3), time(3), time(4), time(5)).expect("timing"),
                );
                match runtime
                    .cancel(request, &snapshot(), &mut device)
                    .expect("cancel")
                {
                    GripperStepOutcome::Terminated(receipt) => receipt,
                    other @ GripperStepOutcome::Advanced(_) => {
                        panic!("clock fault must terminate: {other:?}")
                    }
                }
            } else {
                match runtime
                    .dispatch(
                        ActionId::from_u128(91),
                        &snapshot(),
                        GripperDispatchTiming::new(time(2), time(3), time(4), time(5))
                            .expect("timing"),
                        &mut device,
                    )
                    .expect("dispatch")
                {
                    GripperStepOutcome::Terminated(receipt) => receipt,
                    other @ GripperStepOutcome::Advanced(_) => {
                        panic!("clock fault must terminate: {other:?}")
                    }
                }
            };
            assert_eq!(device.dispatch_count, 0);
            let expired = matches!(sample, Ok(at) if at == time(100) || at == time(101));
            let expected_stage = if expired {
                ExecutionStage::Permit
            } else {
                ExecutionStage::Dispatch
            };
            let expected_reason = if fallback {
                ExecutionFailureReason::FallbackUnavailable
            } else if expired {
                ExecutionFailureReason::PermitInvalid
            } else {
                ExecutionFailureReason::DeviceFailed
            };
            let at = if expired {
                sample.expect("expiry has a clock")
            } else {
                time(4)
            };
            assert_eq!(
                terminal.termination(),
                ExecutionTermination::Failed {
                    stage: expected_stage,
                    reason: expected_reason,
                    occurred_at: at,
                }
            );
            let replay = CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss())
                .expect("failure replays");
            assert_eq!(replay.phase(), ReplayPhase::Terminal);
        }
    }
}

#[test]
fn observed_gripper_dispatch_time_binds_ack_and_replay_for_motion_and_stop() {
    for fallback in [false, true] {
        let mut runtime = clock_test_orchestrator();
        let mut device = FakeGripper::new();
        device.clock_sample = Some(Ok(time(6)));
        if fallback {
            let request = GripperCancellationRequest::new(
                kinetra_core::CancellationReason::CallerRequested,
                time(3),
                ActionId::from_u128(91),
                GripperFallbackTiming::new(time(3), time(3), time(4), time(5)).expect("timing"),
            );
            assert!(matches!(
                runtime
                    .cancel(request, &snapshot(), &mut device)
                    .expect("cancel"),
                GripperStepOutcome::Advanced(GripperCancellationStatus::FallbackDispatched(_))
            ));
        } else {
            let ack = match runtime
                .dispatch(
                    ActionId::from_u128(91),
                    &snapshot(),
                    GripperDispatchTiming::new(time(2), time(3), time(4), time(5)).expect("timing"),
                    &mut device,
                )
                .expect("dispatch")
            {
                GripperStepOutcome::Advanced(ack) => ack,
                other @ GripperStepOutcome::Terminated(_) => {
                    panic!("valid clock must dispatch: {other:?}")
                }
            };
            assert_eq!(ack.dispatched_at(), time(6));
        }
        assert_eq!(device.dispatch_count, 1);
        assert_eq!(device.observation.observed_at(), time(6));
        runtime.observe(&device, time(8)).expect("observe");
        runtime
            .verify(GripperVerificationTiming::new(time(9), time(10)).expect("timing"))
            .expect("verify");
        let replay = CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss())
            .expect("actual dispatch replays");
        assert_eq!(
            replay.phase(),
            if fallback {
                ReplayPhase::Terminal
            } else {
                ReplayPhase::Completed
            }
        );
    }
}

#[test]
fn gripper_observation_time_is_validated_before_recording_for_actions_and_stops() {
    let foreign = Timestamp::from_nanos(ClockDomain::monotonic(99).expect("clock"), 6);
    for fallback in [false, true] {
        for observed_at in [time(4), time(5), time(7), time(8), time(9), foreign] {
            let mut runtime = clock_test_orchestrator();
            let mut device = FakeGripper::new();
            if fallback {
                runtime
                    .cancel(
                        GripperCancellationRequest::new(
                            CancellationReason::CallerRequested,
                            time(3),
                            ActionId::from_u128(91),
                            GripperFallbackTiming::new(time(3), time(3), time(4), time(5))
                                .expect("timing"),
                        ),
                        &snapshot(),
                        &mut device,
                    )
                    .expect("cancel dispatch");
            } else {
                runtime
                    .dispatch(
                        ActionId::from_u128(91),
                        &snapshot(),
                        GripperDispatchTiming::new(time(2), time(3), time(4), time(5))
                            .expect("timing"),
                        &mut device,
                    )
                    .expect("dispatch");
            }
            device.observation = observation(observed_at);
            let result = runtime
                .observe(&device, time(8))
                .expect("observation outcome");
            let valid = [time(5), time(7), time(8)].contains(&observed_at);
            if valid {
                assert_eq!(result, GripperStepOutcome::Advanced(device.observation));
                assert_eq!(runtime.phase(), GripperExecutionPhase::AwaitingVerification);
            } else {
                let GripperStepOutcome::Terminated(receipt) = result else {
                    panic!("invalid observation must terminate: {observed_at:?}");
                };
                assert_eq!(
                    receipt.termination(),
                    ExecutionTermination::Failed {
                        stage: ExecutionStage::Observation,
                        reason: ExecutionFailureReason::ObservationInvalid,
                        occurred_at: time(8),
                    }
                );
                assert!(!runtime.events().any(|event| matches!(
                    event.payload(),
                    ExecutionEventPayload::GripperObserved { .. }
                )));
            }
            assert_eq!(device.dispatch_count, 1);
            let replay = CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss())
                .expect("observation boundary evidence replays");
            assert_eq!(
                replay.phase(),
                if valid {
                    ReplayPhase::Observed
                } else {
                    ReplayPhase::Terminal
                }
            );
        }
    }
}

fn observing_gripper() -> (GripperExecutionOrchestrator, FakeGripper) {
    let mut runtime = clock_test_orchestrator();
    let mut device = FakeGripper::new();
    runtime
        .dispatch(
            ActionId::from_u128(91),
            &snapshot(),
            GripperDispatchTiming::new(time(2), time(3), time(4), time(5)).expect("timing"),
            &mut device,
        )
        .expect("dispatch");
    (runtime, device)
}

#[test]
fn observed_gripper_read_retains_success_and_failure_across_clock_faults() {
    let foreign = Timestamp::from_nanos(ClockDomain::monotonic(99).expect("clock"), 9);
    for failed in [false, true] {
        for bad_completion in [time(6), foreign] {
            let (mut runtime, mut device) = observing_gripper();
            device.fail_read = failed;
            device.observation = observation(time(8));
            let mut clock = [time(7), bad_completion].into_iter();
            assert!(matches!(
                runtime.observe_observed(&device, || clock.next().expect("two samples")),
                Err(GripperExecutionError::Timing(_))
            ));
            assert_eq!(device.read_count.get(), 1);
            assert_eq!(runtime.pending_observation_started_at(), Some(time(7)));
            device.fail_read = false;
            device.observation = observation(time(10));
            assert_eq!(
                runtime.observe(&device, time(10)),
                Err(GripperExecutionError::ObservationCompletionPending)
            );
            assert_eq!(
                runtime.observe_observed(&device, || panic!("must not sample")),
                Err(GripperExecutionError::ObservationCompletionPending)
            );
            assert!(matches!(
                runtime.finish_observation_observed(|| time(6)),
                Err(GripperExecutionError::Timing(_))
            ));
            let result = runtime
                .finish_observation_observed(|| time(11))
                .expect("recovered clock");
            assert_eq!(device.read_count.get(), 1);
            assert_eq!(runtime.pending_observation_started_at(), None);
            if failed {
                let GripperStepOutcome::Terminated(receipt) = result else {
                    panic!("read failure preserved");
                };
                assert_eq!(
                    receipt.termination(),
                    ExecutionTermination::Failed {
                        stage: ExecutionStage::Observation,
                        reason: ExecutionFailureReason::ObservationInvalid,
                        occurred_at: time(11),
                    }
                );
            } else {
                assert_eq!(result, GripperStepOutcome::Advanced(observation(time(8))));
                let event = runtime.events().last().expect("recorded observation");
                assert_eq!(event.recorded_at(), time(11));
                runtime
                    .verify(GripperVerificationTiming::new(time(12), time(13)).expect("timing"))
                    .expect("verify");
            }
            let replay = CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss())
                .expect("replay");
            assert_eq!(
                replay.phase(),
                if failed {
                    ReplayPhase::Terminal
                } else {
                    ReplayPhase::Completed
                }
            );
        }
    }
}

#[test]
fn observed_gripper_entry_faults_never_read_and_absent_completion_never_samples() {
    for at in [
        time(4),
        Timestamp::from_nanos(ClockDomain::monotonic(99).expect("clock"), 8),
    ] {
        let (mut runtime, device) = observing_gripper();
        assert_eq!(
            runtime.finish_observation_observed(|| panic!("no pending read")),
            Err(GripperExecutionError::NoObservationCompletionPending)
        );
        assert!(matches!(
            runtime.observe_observed(&device, || at),
            Err(GripperExecutionError::Timing(_))
        ));
        assert_eq!(device.read_count.get(), 0);
        assert_eq!(runtime.pending_observation_started_at(), None);
        assert_eq!(runtime.phase(), GripperExecutionPhase::AwaitingObservation);
    }
}

#[test]
fn pending_gripper_acquisition_fences_backdated_cancellation_and_is_superseded_by_stop() {
    let (mut runtime, mut device) = observing_gripper();
    let mut clock = [time(7), time(6)].into_iter();
    runtime
        .observe_observed(&device, || clock.next().expect("sample"))
        .expect_err("clock fault");
    assert!(matches!(
        runtime.execute_fallback(
            ActionId::from_u128(92),
            FallbackTrigger::PermitReserve,
            ExecutionTermination::Failed {
                stage: ExecutionStage::Permit,
                reason: ExecutionFailureReason::PermitInvalid,
                occurred_at: time(6)
            },
            &snapshot(),
            GripperFallbackTiming::new(time(6), time(6), time(6), time(6)).expect("timing"),
            &mut device,
        ),
        Err(GripperExecutionError::Timing(_))
    ));
    assert_eq!(runtime.pending_observation_started_at(), Some(time(7)));
    let cancel = |at| {
        GripperCancellationRequest::new(
            CancellationReason::CallerRequested,
            time(at),
            ActionId::from_u128(92),
            GripperFallbackTiming::new(time(at), time(at), time(at), time(at)).expect("timing"),
        )
    };
    assert!(matches!(
        runtime.cancel(cancel(6), &snapshot(), &mut device),
        Err(GripperExecutionError::Timing(_))
    ));
    assert_eq!(device.dispatch_count, 1);
    assert_eq!(runtime.pending_observation_started_at(), Some(time(7)));
    runtime
        .cancel(cancel(8), &snapshot(), &mut device)
        .expect("stop supersedes old read");
    assert_eq!(runtime.pending_observation_started_at(), None);
    let mut clock = [time(9), time(10)].into_iter();
    runtime
        .observe_observed(&device, || clock.next().expect("sample"))
        .expect("stop observation");
    assert_eq!(device.read_count.get(), 2);
    runtime
        .verify(GripperVerificationTiming::new(time(11), time(12)).expect("timing"))
        .expect("verify stop");
    assert_eq!(
        CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss())
            .expect("replay")
            .phase(),
        ReplayPhase::Terminal
    );
}

#[test]
fn deferred_gripper_observation_preserves_source_time_after_intervening_heartbeat() {
    let session = kinetra_core::SessionId::from_u128(92);
    let mut runtime = GripperExecutionOrchestrator::new(
        EpisodeId::from_u128(46),
        EventBufferCapacity::new(32).expect("capacity"),
        EventId::from_u128(100),
        POLICY,
        safety(),
        verifier(),
    );
    let validity = PermitValidity::new(time(1), time(100), PermitUseLimit::new(3).expect("uses"))
        .expect("validity");
    runtime
        .begin(
            request(),
            authority(),
            &snapshot(),
            GripperAdmissionConfig::new(time(1), validity, OrphanBehavior::ControlledStop)
                .with_session_lease(SessionLease::new(session, time(1), time(20)).expect("lease")),
        )
        .expect("admission");
    let mut device = FakeGripper::new();
    runtime
        .dispatch(
            ActionId::from_u128(91),
            &snapshot(),
            GripperDispatchTiming::new(time(2), time(3), time(4), time(5)).expect("timing"),
            &mut device,
        )
        .expect("dispatch");
    device.observation = observation(time(8));
    let mut clock = [time(7), time(6)].into_iter();
    runtime
        .observe_observed(&device, || clock.next().expect("sample"))
        .expect_err("clock fault");
    runtime
        .heartbeat(session, time(10), time(30))
        .expect("heartbeat during clock recovery");
    assert!(matches!(
        runtime.finish_observation_observed(|| time(9)),
        Err(GripperExecutionError::Timing(_))
    ));
    let result = runtime
        .finish_observation_observed(|| time(11))
        .expect("deferred observation");
    assert_eq!(result, GripperStepOutcome::Advanced(observation(time(8))));
    assert_eq!(device.read_count.get(), 1);
    assert!(matches!(
        runtime.verify(GripperVerificationTiming::new(time(9), time(12)).expect("timing")),
        Err(GripperExecutionError::Timing(_))
    ));
    runtime
        .verify(GripperVerificationTiming::new(time(12), time(13)).expect("timing"))
        .expect("verify");
    assert_eq!(
        CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss())
            .expect("deferred replay")
            .phase(),
        ReplayPhase::Completed
    );
}

#[test]
fn observed_gripper_dispatch_samples_each_stage_and_replays_actual_times() {
    let mut runtime = clock_test_orchestrator();
    let mut device = FakeGripper::new();
    let mut clock = [time(6), time(7), time(8)].into_iter();
    let result = runtime
        .dispatch_observed(
            ActionId::from_u128(91),
            &snapshot(),
            time(2),
            &mut device,
            || clock.next().expect("three stage samples"),
        )
        .expect("dispatch");
    let GripperStepOutcome::Advanced(ack) = result else {
        panic!("valid dispatch");
    };
    assert_eq!(ack.dispatched_at(), time(8));
    assert!(clock.next().is_none());
    let events: Vec<_> = runtime.events().collect();
    assert!(events.iter().any(|event| matches!(event.payload(), ExecutionEventPayload::PolicyProduced { produced_at, .. } if produced_at == time(6))));
    assert!(events.iter().any(|event| matches!(event.payload(), ExecutionEventPayload::CommandAllowed { evaluation, .. } if evaluation.evaluated_at() == time(7))));
    assert!(events.iter().any(|event| matches!(
        event.payload(),
        ExecutionEventPayload::PermitUsed { .. }
    ) && event.recorded_at() == time(8)));
    runtime.observe(&device, time(9)).expect("observe");
    runtime
        .verify(GripperVerificationTiming::new(time(10), time(11)).expect("timing"))
        .expect("verify");
    assert_eq!(
        CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss())
            .expect("replay")
            .phase(),
        ReplayPhase::Completed
    );
}

#[test]
fn observed_gripper_stage_clock_faults_never_dispatch() {
    let foreign = Timestamp::from_nanos(ClockDomain::monotonic(99).expect("clock"), 9);
    for bad_at in [time(0), foreign] {
        for (index, stage, reason, terminal_at) in [
            (
                0,
                ExecutionStage::Policy,
                ExecutionFailureReason::PolicyFailed,
                time(1),
            ),
            (
                1,
                ExecutionStage::CommandSafety,
                ExecutionFailureReason::CommandRejected,
                time(2),
            ),
            (
                2,
                ExecutionStage::Permit,
                ExecutionFailureReason::PermitInvalid,
                time(3),
            ),
        ] {
            let mut runtime = clock_test_orchestrator();
            let mut device = FakeGripper::new();
            let mut samples = [time(2), time(3), time(4)];
            samples[index] = bad_at;
            let mut clock = samples.into_iter();
            let result = runtime
                .dispatch_observed(
                    ActionId::from_u128(91),
                    &snapshot(),
                    time(2),
                    &mut device,
                    || clock.next().expect("bounded samples"),
                )
                .expect("clock failure receipt");
            let GripperStepOutcome::Terminated(receipt) = result else {
                panic!("clock fault must terminate");
            };
            assert_eq!(
                receipt.termination(),
                ExecutionTermination::Failed {
                    stage,
                    reason,
                    occurred_at: terminal_at
                }
            );
            assert_eq!(device.dispatch_count, 0);
            assert_eq!(
                CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss())
                    .expect("failure replays")
                    .phase(),
                ReplayPhase::Terminal
            );
        }
    }
}

#[test]
fn observed_gripper_late_safety_uses_fresh_time_and_samples_stop_stages() {
    let mut runtime = clock_test_orchestrator();
    let mut device = FakeGripper::new();
    let mut clock = [time(2), time(6), time(7), time(8)].into_iter();
    runtime
        .dispatch_observed(
            ActionId::from_u128(91),
            &snapshot_with_ttl(5),
            time(2),
            &mut device,
            || clock.next().expect("policy safety fallback safety permit"),
        )
        .expect("stop dispatch");
    assert!(clock.next().is_none());
    assert_eq!(device.dispatch_count, 1);
    assert_eq!(device.observation.observed_at(), time(8));
    assert_eq!(device.observation.width(), observation(time(0)).width());
    runtime.observe(&device, time(9)).expect("observe stop");
    let GripperStepOutcome::Terminated(receipt) = runtime
        .verify(GripperVerificationTiming::new(time(10), time(11)).expect("timing"))
        .expect("verify stop")
    else {
        panic!("interrupted receipt");
    };
    assert!(
        matches!(receipt.termination(), ExecutionTermination::Interrupted { occurred_at, .. } if occurred_at == time(6))
    );
    CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss()).expect("stop replay");
}

#[test]
fn observed_gripper_permit_expiry_and_fallback_clock_failure_are_not_success() {
    for fallback in [false, true] {
        let mut runtime = clock_test_orchestrator();
        let mut device = FakeGripper::new();
        let mut clock = if fallback {
            [time(2), time(6), time(5)]
        } else {
            [time(2), time(3), time(100)]
        }
        .into_iter();
        let state = if fallback {
            snapshot_with_ttl(5)
        } else {
            snapshot()
        };
        let result = runtime
            .dispatch_observed(
                ActionId::from_u128(91),
                &state,
                time(2),
                &mut device,
                || clock.next().expect("three samples"),
            )
            .expect("failure");
        let GripperStepOutcome::Terminated(receipt) = result else {
            panic!("failure receipt");
        };
        assert_eq!(
            receipt.termination(),
            ExecutionTermination::Failed {
                stage: if fallback {
                    ExecutionStage::CommandSafety
                } else {
                    ExecutionStage::Permit
                },
                reason: if fallback {
                    ExecutionFailureReason::FallbackUnavailable
                } else {
                    ExecutionFailureReason::PermitInvalid
                },
                occurred_at: if fallback { time(6) } else { time(100) },
            }
        );
        assert_eq!(device.dispatch_count, 0);
        CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss())
            .expect("failed dispatch replay");
    }
}

#[test]
fn observed_gripper_session_expiry_at_each_stage_dispatches_only_stop() {
    for expiry in [2, 3, 4] {
        let session = kinetra_core::SessionId::from_u128(92);
        let mut runtime = GripperExecutionOrchestrator::new(
            EpisodeId::from_u128(46),
            EventBufferCapacity::new(32).expect("capacity"),
            EventId::from_u128(100),
            POLICY,
            safety(),
            verifier(),
        );
        let validity =
            PermitValidity::new(time(1), time(100), PermitUseLimit::new(3).expect("uses"))
                .expect("validity");
        runtime
            .begin(
                request(),
                authority(),
                &snapshot(),
                GripperAdmissionConfig::new(time(1), validity, OrphanBehavior::ControlledStop)
                    .with_session_lease(
                        SessionLease::new(session, time(1), time(expiry)).expect("lease"),
                    ),
            )
            .expect("admit");
        let mut device = FakeGripper::new();
        let mut next = 2;
        runtime
            .dispatch_observed(
                ActionId::from_u128(91),
                &snapshot(),
                time(2),
                &mut device,
                || {
                    let at = time(next);
                    next += 1;
                    at
                },
            )
            .expect("expiry dispatches stop");
        assert_eq!(next, expiry + 3);
        assert_eq!(device.dispatch_count, 1);
        assert_eq!(device.observation.width(), observation(time(0)).width());
        assert_eq!(device.observation.observed_at(), time(expiry + 2));
        runtime.observe(&device, time(9)).expect("stop observation");
        let GripperStepOutcome::Terminated(receipt) = runtime
            .verify(GripperVerificationTiming::new(time(10), time(11)).expect("timing"))
            .expect("stop verification")
        else {
            panic!("session cancellation");
        };
        assert_eq!(
            receipt.termination(),
            ExecutionTermination::Cancelled {
                reason: CancellationReason::SessionEnded,
                occurred_at: time(expiry)
            }
        );
        assert_eq!(
            CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss())
                .expect("session stop replay")
                .phase(),
            ReplayPhase::Terminal
        );
    }
}

#[test]
fn observed_gripper_fallback_permit_clock_fault_or_expiry_never_dispatches() {
    let foreign = Timestamp::from_nanos(ClockDomain::monotonic(99).expect("clock"), 9);
    for final_sample in [time(6), foreign, time(100)] {
        let mut runtime = clock_test_orchestrator();
        let mut device = FakeGripper::new();
        let mut clock = [time(2), time(6), time(7), final_sample].into_iter();
        let result = runtime
            .dispatch_observed(
                ActionId::from_u128(91),
                &snapshot_with_ttl(5),
                time(2),
                &mut device,
                || clock.next().expect("four samples"),
            )
            .expect("failed fallback");
        let GripperStepOutcome::Terminated(receipt) = result else {
            panic!("failed fallback must terminate");
        };
        assert_eq!(
            receipt.termination(),
            ExecutionTermination::Failed {
                stage: ExecutionStage::Permit,
                reason: ExecutionFailureReason::FallbackUnavailable,
                occurred_at: if final_sample == time(100) {
                    time(100)
                } else {
                    time(7)
                },
            }
        );
        assert_eq!(device.dispatch_count, 0);
        CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss())
            .expect("failed fallback replay");
    }
}

#[test]
fn observed_gripper_foreign_session_rejected_before_clock_and_policy() {
    let mut runtime = clock_test_orchestrator();
    let foreign = ClockDomain::monotonic(99).expect("clock");
    let lease = SessionLease::new(
        kinetra_core::SessionId::from_u128(92),
        Timestamp::from_nanos(foreign, 1),
        Timestamp::from_nanos(foreign, 20),
    )
    .expect("lease");
    runtime
        .active
        .as_mut()
        .expect("admitted fixture")
        .session_lease = Some(lease);
    let count = runtime.events().count();
    let mut device = FakeGripper::new();
    assert!(matches!(
        runtime.dispatch_observed(
            ActionId::from_u128(91),
            &snapshot(),
            time(2),
            &mut device,
            || panic!("foreign session cannot sample execution stages")
        ),
        Err(GripperExecutionError::Watchdog(_))
    ));
    assert_eq!(runtime.events().count(), count);
    assert_eq!(device.dispatch_count, 0);
    assert_eq!(runtime.phase(), GripperExecutionPhase::Active);
}

#[test]
fn observed_execution_deadline_stops_and_replays_failure_after_verification() {
    let (mut runtime, mut device) = observing_gripper();
    runtime
        .observe(&device, time(8))
        .expect("primary observation");
    runtime
        .expire_observed_execution(
            time(9),
            time(9),
            ActionId::from_u128(92),
            &snapshot(),
            GripperFallbackTiming::new(time(9), time(9), time(9), time(9)).expect("timing"),
            &mut device,
        )
        .expect("deadline stop");
    assert_eq!(device.dispatch_count, 2);
    assert_eq!(runtime.phase(), GripperExecutionPhase::AwaitingObservation);
    runtime
        .observe(&device, time(10))
        .expect("stop observation");
    assert_eq!(
        runtime.expire_observed_execution(
            time(10),
            time(10),
            ActionId::from_u128(93),
            &snapshot(),
            GripperFallbackTiming::new(time(10), time(10), time(10), time(10)).expect("timing"),
            &mut device
        ),
        Err(GripperExecutionError::ExecutionDeadlineDuringFallback)
    );
    let GripperStepOutcome::Terminated(receipt) = runtime
        .verify(GripperVerificationTiming::new(time(11), time(12)).expect("timing"))
        .expect("verified stop")
    else {
        panic!("timeout receipt");
    };
    assert_eq!(
        receipt.termination(),
        ExecutionTermination::Failed {
            stage: ExecutionStage::Policy,
            reason: ExecutionFailureReason::DeadlineExceeded,
            occurred_at: time(9)
        }
    );
    assert_eq!(
        CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss())
            .expect("deadline replay")
            .phase(),
        ReplayPhase::Terminal
    );
}

#[test]
fn execution_deadline_rejects_invalid_boundaries_without_losing_observation() {
    let foreign = Timestamp::from_nanos(ClockDomain::monotonic(99).expect("clock"), 9);
    for (deadline, detected, start) in [
        (time(0), time(9), time(9)),
        (time(100), time(100), time(100)),
        (foreign, time(9), time(9)),
        (time(9), time(8), time(9)),
        (time(9), time(9), time(8)),
    ] {
        let (mut runtime, mut device) = observing_gripper();
        runtime.observe(&device, time(8)).expect("observation");
        let events = runtime.events().count();
        assert!(
            runtime
                .expire_observed_execution(
                    deadline,
                    detected,
                    ActionId::from_u128(92),
                    &snapshot(),
                    GripperFallbackTiming::new(start, start, start, start).expect("timing"),
                    &mut device
                )
                .is_err()
        );
        assert_eq!(device.dispatch_count, 1);
        assert_eq!(runtime.events().count(), events);
        assert_eq!(runtime.phase(), GripperExecutionPhase::AwaitingVerification);
    }
}
