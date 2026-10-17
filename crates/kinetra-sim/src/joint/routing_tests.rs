use super::tests::{DEVICE, command, flight_verifier, sim, time};
use super::*;
use kinetra_core::ActionId;
use kinetra_runtime::{
    JointCommandFlight, JointCompletionError, JointCompletionProgress, JointCompletionRouter,
    JointFlightPhase, JointVerificationGoal,
};
use std::cell::Cell;

struct InstrumentedJoint {
    inner: SimJoint,
    clock_calls: Cell<usize>,
    fail_sample: Cell<Option<usize>>,
    next_sample: Cell<Option<Timestamp>>,
    after_poll_sample: Option<Timestamp>,
    polls: usize,
    injected: Option<JointDeviceCompletion>,
    reject_submission: bool,
    submissions: usize,
    sample_override: Cell<Option<(usize, Timestamp)>>,
}
impl InstrumentedJoint {
    fn new() -> Self {
        Self {
            inner: sim(),
            clock_calls: Cell::new(0),
            fail_sample: Cell::new(None),
            next_sample: Cell::new(None),
            after_poll_sample: None,
            polls: 0,
            injected: None,
            reject_submission: false,
            submissions: 0,
            sample_override: Cell::new(None),
        }
    }
    fn flight(&mut self, action: JointAction, id: u128) -> JointCommandFlight {
        JointCommandFlight::submit(
            self,
            command(action, id, 0, 500),
            flight_verifier(),
            JointVerificationGoal::Stopped,
            time(100),
        )
        .expect("submission")
    }
}
impl Device for InstrumentedJoint {
    fn id(&self) -> DeviceId {
        self.inner.id()
    }
    fn health(&self) -> Health {
        self.inner.health()
    }
}
impl JointDevice for InstrumentedJoint {
    type Error = SimJointError;
    fn execution_timestamp(&self) -> Result<Timestamp, Self::Error> {
        let call = self.clock_calls.get() + 1;
        self.clock_calls.set(call);
        if self.fail_sample.get() == Some(call) {
            return Err(SimJointError::ClockDomain);
        }
        if let Some((target, at)) = self.sample_override.get() {
            if target == call {
                self.sample_override.set(None);
                return Ok(at);
            }
        }
        self.next_sample
            .take()
            .map_or_else(|| self.inner.execution_timestamp(), Ok)
    }
    fn submit_before(
        &mut self,
        action: PermittedAction<JointAction>,
        dispatch_before: Timestamp,
    ) -> Result<(), Self::Error> {
        self.submissions += 1;
        if self.reject_submission {
            return Err(SimJointError::ClockDomain);
        }
        self.inner.submit_before(action, dispatch_before)
    }
    fn poll_completion(&mut self) -> Result<Option<JointDeviceCompletion>, Self::Error> {
        self.polls += 1;
        if let Some(at) = self.after_poll_sample.take() {
            self.next_sample.set(Some(at));
        }
        if let Some(completion) = self.injected.take() {
            return Ok(Some(completion));
        }
        self.inner.poll_completion()
    }
    fn observe(&self) -> Result<JointObservation, Self::Error> {
        self.inner.observe()
    }
}

#[test]
fn router_dispatches_one_suppression_or_stop_ack_per_call() {
    let mut device = InstrumentedJoint::new();
    let mut ordinary = device.flight(
        JointAction::Velocity(JointVelocity::new(0.5).expect("speed")),
        10,
    );
    let mut stop = device.flight(JointAction::Stop, 11);
    let mut router = JointCompletionRouter::new(DEVICE);
    assert_eq!(
        router
            .route_one(&mut device, &mut ordinary, Some(&mut stop))
            .expect("empty"),
        JointCompletionProgress::Idle {
            checked_at: time(0)
        }
    );
    device
        .inner
        .advance_to(time(1))
        .expect("suppression and physical stop");
    let before = device.polls;
    assert!(matches!(
        router
            .route_one(&mut device, &mut ordinary, Some(&mut stop))
            .expect("first completion"),
        JointCompletionProgress::Routed {
            phase: JointFlightPhase::Superseded,
            ..
        }
    ));
    assert_eq!(device.polls, before + 1);
    assert_eq!(stop.phase(), JointFlightPhase::AwaitingCompletion);
    let progress = router
        .route_one(&mut device, &mut ordinary, Some(&mut stop))
        .expect("stop ACK");
    let JointCompletionProgress::Routed {
        evidence,
        received_at,
        phase,
    } = progress
    else {
        panic!("routed")
    };
    assert_eq!(phase, JointFlightPhase::AwaitingObservation);
    assert_eq!(received_at, time(1));
    assert_eq!(evidence.poll_started_at(), time(1));
    assert_eq!(Some(evidence.completion()), stop.completion());
    assert_eq!(router.pending(), None);
}

#[test]
fn post_poll_clock_failure_retains_exact_completion_without_repolling() {
    let mut device = InstrumentedJoint::new();
    let mut flight = device.flight(JointAction::Stop, 20);
    device.inner.advance_to(time(1)).expect("ACK");
    let mut router = JointCompletionRouter::new(DEVICE);
    device.fail_sample.set(Some(device.clock_calls.get() + 2));
    assert!(matches!(
        router.route_one(&mut device, &mut flight, None),
        Err(JointCompletionError::Device(_))
    ));
    let retained = router.pending().expect("consumed completion retained");
    assert_eq!(retained.poll_started_at(), time(1));
    assert_eq!(flight.completion(), None);
    assert_eq!(device.polls, 1);
    device.inner.advance_to(time(2)).expect("recover clock");
    let calls = device.clock_calls.get();
    let progress = router
        .route_one(&mut device, &mut flight, None)
        .expect("retry retained completion");
    assert_eq!(device.polls, 1);
    assert_eq!(device.clock_calls.get(), calls + 1);
    assert!(
        matches!(progress, JointCompletionProgress::Routed { evidence, received_at, .. } if evidence == retained && received_at == time(2))
    );
}

#[test]
fn invalid_pre_poll_clock_never_consumes_queue_and_post_poll_regression_retains_it() {
    for fault_before in [true, false] {
        let mut device = InstrumentedJoint::new();
        let mut flight = device.flight(JointAction::Stop, 30);
        device.inner.advance_to(time(1)).expect("ACK");
        let mut router = JointCompletionRouter::new(DEVICE);
        if fault_before {
            device.fail_sample.set(Some(device.clock_calls.get() + 1));
        } else {
            device.after_poll_sample = Some(time(0));
        }
        assert!(router.route_one(&mut device, &mut flight, None).is_err());
        assert_eq!(device.polls, usize::from(!fault_before));
        assert_eq!(router.pending().is_some(), !fault_before);
        assert!(matches!(
            router
                .route_one(&mut device, &mut flight, None)
                .expect("recovery"),
            JointCompletionProgress::Routed { .. }
        ));
        assert_eq!(device.polls, 1);
    }
}

#[test]
fn unknown_completion_requires_explicit_fault_handoff_before_following_stop_ack() {
    let mut device = InstrumentedJoint::new();
    let mut flight = device.flight(JointAction::Stop, 40);
    device.inner.advance_to(time(1)).expect("real ACK");
    let unexpected = JointDeviceCompletion::Failed {
        action_id: ActionId::from_u128(99),
        detected_at: time(1),
        reason: JointDeviceFailure::Transport,
    };
    device.injected = Some(unexpected);
    let mut router = JointCompletionRouter::new(DEVICE);
    assert!(matches!(
        router.route_one(&mut device, &mut flight, None),
        Err(JointCompletionError::UnknownAction(_))
    ));
    assert!(router.route_one(&mut device, &mut flight, None).is_err());
    assert_eq!(device.polls, 1, "fault cannot be silently skipped");
    let fault = router
        .take_pending()
        .expect("owner takes fault for recording");
    assert_eq!(fault.completion(), unexpected);
    assert!(router.take_pending().is_none());
    assert!(matches!(
        router
            .route_one(&mut device, &mut flight, None)
            .expect("actual stop ACK behind fault"),
        JointCompletionProgress::Routed { .. }
    ));
    assert_eq!(device.polls, 2);
}

#[test]
fn wrong_flight_set_is_rejected_before_shared_completion_queue_is_read() {
    let mut device = InstrumentedJoint::new();
    let mut ordinary = device.flight(
        JointAction::Velocity(JointVelocity::new(0.5).expect("speed")),
        50,
    );
    let mut stop = device.flight(JointAction::Stop, 51);
    device.inner.advance_to(time(1)).expect("completions");
    let mut foreign = JointCompletionRouter::new(DeviceId::from_u128(99));
    assert!(matches!(
        foreign.route_one(&mut device, &mut ordinary, Some(&mut stop)),
        Err(JointCompletionError::FlightSetMismatch)
    ));
    let mut router = JointCompletionRouter::new(DEVICE);
    let mut second_device = InstrumentedJoint::new();
    let mut duplicate_id = second_device.flight(JointAction::Stop, 50);
    assert!(matches!(
        router.route_one(&mut device, &mut ordinary, Some(&mut duplicate_id)),
        Err(JointCompletionError::FlightSetMismatch)
    ));
    assert!(matches!(
        router.route_one(&mut device, &mut stop, Some(&mut ordinary)),
        Err(JointCompletionError::FlightSetMismatch)
    ));
    assert_eq!(device.polls, 0);
    assert!(
        router
            .route_one(&mut device, &mut ordinary, Some(&mut stop))
            .is_ok()
    );
}

#[test]
fn duplicate_ack_is_retained_as_a_flight_fault_until_explicitly_taken() {
    let mut device = InstrumentedJoint::new();
    let mut flight = device.flight(JointAction::Stop, 70);
    device.inner.advance_to(time(1)).expect("ACK");
    let mut router = JointCompletionRouter::new(DEVICE);
    router
        .route_one(&mut device, &mut flight, None)
        .expect("first ACK");
    let original = flight.completion().expect("retained ACK");
    device.injected = Some(original);
    assert!(matches!(
        router.route_one(&mut device, &mut flight, None),
        Err(JointCompletionError::Flight(_))
    ));
    let polls = device.polls;
    assert!(router.route_one(&mut device, &mut flight, None).is_err());
    assert_eq!(device.polls, polls);
    assert_eq!(
        router.take_pending().expect("duplicate fault").completion(),
        original
    );
    assert_eq!(flight.completion(), Some(original));
}

#[test]
fn foreign_clock_after_poll_and_regression_after_fault_handoff_cannot_consume_more() {
    let mut device = InstrumentedJoint::new();
    let mut flight = device.flight(JointAction::Stop, 80);
    device.inner.advance_to(time(1)).expect("ACK");
    device.after_poll_sample = Some(Timestamp::from_nanos(
        kinetra_core::ClockDomain::simulation(99).expect("foreign clock"),
        1_000_000,
    ));
    let mut router = JointCompletionRouter::new(DEVICE);
    assert!(matches!(
        router.route_one(&mut device, &mut flight, None),
        Err(JointCompletionError::Clock(_))
    ));
    let fault = router
        .take_pending()
        .expect("record acquisition fault and exact ACK");
    assert_eq!(fault.poll_started_at(), time(1));
    device.next_sample.set(Some(time(0)));
    assert!(matches!(
        router.route_one(&mut device, &mut flight, None),
        Err(JointCompletionError::Clock(_))
    ));
    assert_eq!(
        device.polls, 1,
        "fault transfer must not reset the router clock floor"
    );
    assert!(matches!(
        router
            .route_one(&mut device, &mut flight, None)
            .expect("clock recovered; owner now holds ACK"),
        JointCompletionProgress::Idle { .. }
    ));
}

#[test]
fn routing_retry_after_deadline_preserves_ack_but_not_success_eligibility() {
    let mut device = InstrumentedJoint::new();
    let mut flight = device.flight(JointAction::Stop, 60);
    device.inner.advance_to(time(1)).expect("ACK");
    let mut router = JointCompletionRouter::new(DEVICE);
    device.fail_sample.set(Some(device.clock_calls.get() + 2));
    assert!(router.route_one(&mut device, &mut flight, None).is_err());
    device.inner.advance_to(time(100)).expect("late recovery");
    flight
        .check_deadline(time(100))
        .expect("independent supervision");
    assert!(matches!(
        router
            .route_one(&mut device, &mut flight, None)
            .expect("late evidence"),
        JointCompletionProgress::Routed {
            phase: JointFlightPhase::TimedOut,
            ..
        }
    ));
    assert_eq!(device.polls, 1);
    assert!(flight.completion().is_some());
    assert!(flight.receipt(time(101)).is_err());
}

#[test]
fn guarded_primary_admission_samples_once_and_never_retries_a_clock_failure() {
    use kinetra_core::SessionId;
    use kinetra_runtime::{JointExecutionWatchdog, JointWatchdogError, SessionLease};
    for fail_first in [false, true] {
        let mut device = InstrumentedJoint::new();
        device.fail_sample.set(Some(if fail_first { 1 } else { 2 }));
        let token = command(JointAction::Stop, 170, 0, 500);
        let mut watchdog = JointExecutionWatchdog::new(
            token.evidence(),
            command(JointAction::Stop, 171, 0, 500),
            SessionLease::new(SessionId::from_u128(44), time(0), time(50)).expect("lease"),
            Duration::from_millis(20),
            flight_verifier(),
            Duration::from_millis(100),
        )
        .expect("watchdog");
        let result = watchdog.submit_primary(
            &mut device,
            token,
            JointVerificationGoal::Stopped,
            time(100),
        );
        assert_eq!(
            device.clock_calls.get(),
            1,
            "admission and submission share a sample"
        );
        if fail_first {
            assert!(matches!(
                result,
                Err(JointWatchdogError::Submission(
                    kinetra_runtime::JointSubmissionError::Device(SimJointError::ClockDomain)
                ))
            ));
            device.fail_sample.set(None);
            assert!(matches!(
                watchdog.submit_primary(
                    &mut device,
                    command(JointAction::Stop, 170, 0, 500),
                    JointVerificationGoal::Stopped,
                    time(100),
                ),
                Err(JointWatchdogError::PrimaryAlreadySubmitted)
            ));
            device.inner.advance_to(time(1)).expect("advance");
            assert!(device.poll_completion().expect("no write").is_none());
        } else {
            assert!(
                result.is_ok(),
                "no second sample can cross admission boundary"
            );
            device.inner.advance_to(time(1)).expect("write");
            assert!(device.poll_completion().expect("ACK").is_some());
        }
        assert_eq!(device.clock_calls.get(), 1);
        assert!(
            watchdog.stop().is_none(),
            "primary admission does not submit the reserve"
        );
    }
}

#[test]
fn recorded_rejected_handoffs_preserve_first_raw_evidence_and_allow_stop_routing() {
    use kinetra_core::{EpisodeId, PolicyId};
    use kinetra_runtime::{EventBufferCapacity, JointExecution};
    for fail_after_poll in [false, true] {
        let mut device = InstrumentedJoint::new();
        let mut execution = JointExecution::start_recorded(
            super::skill_execution_tests::prepared_recording(0.025),
            &mut device,
            EpisodeId::from_u128(88),
            EventBufferCapacity::new(21).expect("capacity"),
            PolicyId::from_u128(12),
        )
        .expect("recorded execution");
        let raw = JointDeviceCompletion::Failed {
            action_id: ActionId::from_u128(999),
            detected_at: time(77),
            reason: JointDeviceFailure::Rejected,
        };
        device.injected = Some(raw);
        if fail_after_poll {
            device.fail_sample.set(Some(device.clock_calls.get() + 2));
        }
        assert!(execution.route_one(&mut device).is_err());
        let original = execution
            .pending_completion()
            .expect("original raw completion retained");
        assert_eq!(
            original.completion(),
            raw,
            "invalid identity and future time are not rewritten"
        );
        assert_eq!(original.poll_started_at(), time(0));
        let polls = device.polls;
        device.fail_sample.set(None);
        assert!(execution.route_one(&mut device).is_err());
        assert_eq!(
            device.polls, polls,
            "cached retry does not consume another completion"
        );
        assert_eq!(
            execution
                .recording()
                .expect("journal")
                .first_rejected_completion(),
            None
        );
        assert_eq!(
            execution
                .recording()
                .expect("journal")
                .unretained_rejected_completions(),
            0
        );
        execution
            .supervise(&mut device)
            .expect("Stop remains available before raw handoff");
        assert_eq!(execution.take_pending_completion(), Some(original));
        assert_eq!(
            execution.take_pending_completion(),
            None,
            "empty handoff does not count"
        );
        for count in 1..=2 {
            device.injected = Some(raw);
            assert!(execution.route_one(&mut device).is_err());
            assert_eq!(
                execution
                    .take_pending_completion()
                    .expect("another handoff")
                    .completion(),
                raw
            );
            let journal = execution.recording().expect("journal");
            assert_eq!(journal.first_rejected_completion(), Some(original));
            assert_eq!(
                journal.unretained_rejected_completions(),
                count,
                "separate identical completions are counted, cached retries are not"
            );
        }
        settle_after_rejected_handoffs(&mut device, &mut execution, original);
    }
}

fn settle_after_rejected_handoffs(
    device: &mut InstrumentedJoint,
    execution: &mut kinetra_runtime::JointExecution,
    original: kinetra_runtime::JointPendingCompletion,
) {
    use kinetra_core::{JointState, StateSourceId, StateVersion};
    use kinetra_runtime::{JointRecordingError, JointWatchdogStatus};
    device
        .inner
        .advance_to(time(0))
        .expect("priority Stop supersedes queued primary");
    execution
        .route_one(device)
        .expect("primary superseded completion");
    execution.route_one(device).expect("independent Stop ACK");
    let state = JointState::new(
        device.observe().expect("feedback"),
        StateSourceId::from_u128(5),
        StateVersion::new(2),
        time(100),
    )
    .expect("state provenance");
    execution
        .observe(device, state)
        .expect("stationary Stop verification");
    assert_eq!(
        execution.supervise(device).expect("Stop settlement"),
        JointWatchdogStatus::Stopped
    );
    execution
        .stop()
        .expect("Stop")
        .receipt(time(0))
        .expect("physical Stop evidence");
    let journal = execution.recording().expect("journal");
    assert_eq!(
        journal.failure(),
        Some(JointRecordingError::CompletionRejected)
    );
    assert_eq!(journal.first_rejected_completion(), Some(original));
    assert_eq!(journal.unretained_rejected_completions(), 2);
    assert_eq!(
        journal.events().len(),
        13,
        "normal event stream remains explicitly incomplete"
    );
    assert!(execution.successful_receipt(time(0)).is_err());
}

#[test]
fn coincident_timeouts_keep_distinct_action_identity_after_late_completions() {
    let mut device = InstrumentedJoint::new();
    let mut primary = device.flight(
        JointAction::Velocity(JointVelocity::new(0.5).expect("speed")),
        10,
    );
    let mut stop = device.flight(JointAction::Stop, 11);
    let primary_timeout = primary
        .check_deadline(time(100))
        .expect("deadline check")
        .expect("primary timeout");
    let stop_timeout = stop
        .check_deadline(time(100))
        .expect("deadline check")
        .expect("Stop timeout");
    assert_eq!(primary_timeout.deadline(), stop_timeout.deadline());
    assert_eq!(primary_timeout.detected_at(), stop_timeout.detected_at());
    assert_eq!(primary_timeout.phase(), stop_timeout.phase());
    assert_eq!(primary_timeout.action_id(), ActionId::from_u128(10));
    assert_eq!(stop_timeout.action_id(), ActionId::from_u128(11));
    assert_ne!(
        primary_timeout, stop_timeout,
        "different physical commands cannot share timeout identity"
    );
    device
        .inner
        .advance_to(time(100))
        .expect("late physical Stop");
    let mut router = JointCompletionRouter::new(DEVICE);
    router
        .route_one(&mut device, &mut primary, Some(&mut stop))
        .expect("late primary supersession");
    router
        .route_one(&mut device, &mut primary, Some(&mut stop))
        .expect("late Stop ACK");
    assert!(matches!(
        primary.completion(),
        Some(JointDeviceCompletion::Superseded { .. })
    ));
    assert!(matches!(
        stop.completion(),
        Some(JointDeviceCompletion::Acknowledged(_))
    ));
    assert_eq!(primary.phase(), JointFlightPhase::TimedOut);
    assert_eq!(stop.phase(), JointFlightPhase::TimedOut);
    assert_eq!(
        primary.check_deadline(time(101)).expect("later check"),
        Some(primary_timeout)
    );
    assert_eq!(
        stop.check_deadline(time(101)).expect("later check"),
        Some(stop_timeout)
    );
}

#[test]
fn recorded_owner_failure_retains_typed_reason_through_stop_binding() {
    use kinetra_core::{EpisodeId, ExecutionEventPayload, ExecutionId, PolicyId};
    use kinetra_runtime::{CausalReplay, EventBufferCapacity, JointExecution, ReplayPhase};
    for case in 0..3 {
        let mut device = InstrumentedJoint::new();
        let mut execution = JointExecution::start_recorded(
            super::skill_execution_tests::prepared_recording(0.025),
            &mut device,
            EpisodeId::from_u128(88),
            EventBufferCapacity::new(21).expect("capacity"),
            PolicyId::from_u128(12),
        )
        .expect("recorded execution");
        let at = if case == 2 { time(100) } else { time(0) };
        let completion = if case == 1 {
            JointDeviceCompletion::Superseded {
                action_id: ActionId::from_u128(10),
                superseded_at: time(0),
            }
        } else {
            JointDeviceCompletion::Failed {
                action_id: ActionId::from_u128(10),
                detected_at: at,
                reason: if case == 2 {
                    JointDeviceFailure::Expired
                } else {
                    JointDeviceFailure::Transport
                },
            }
        };
        if case == 2 {
            device
                .inner
                .advance_to(at)
                .expect("owner rejects expired queued command");
        } else {
            device.injected = Some(completion);
        }
        execution
            .route_one(&mut device)
            .expect("accepted owner result");
        let journal = execution.recording().expect("journal");
        assert_eq!(journal.failure(), None);
        assert_eq!(journal.events().len(), 14);
        assert_eq!(
            journal.events().last().expect("completion").payload_ref(),
            &ExecutionEventPayload::JointCompletionReceived {
                completion,
                received_at: at
            }
        );
        let replay = CausalReplay::replay_joint(
            ExecutionId::from_u128(6),
            journal.events(),
            None,
            flight_verifier(),
        )
        .expect("validated failure prefix");
        assert_eq!(replay.phase(), ReplayPhase::JointCompletionEnded);
        assert!(execution.successful_receipt(at).is_err());
        execution
            .supervise(&mut device)
            .expect("reserved Stop requested");
        assert!(execution.stop().is_some());
        assert_eq!(execution.recording().expect("journal").events().len(), 16);
    }
}

#[test]
fn every_owner_failure_preserves_reception_and_first_supervision_cause() {
    use kinetra_core::{CancellationReason, EpisodeId, PolicyId, SessionId};
    use kinetra_runtime::{EventBufferCapacity, JointExecution, JointWatchdogCause};

    for reason in [
        JointDeviceFailure::Transport,
        JointDeviceFailure::Timeout,
        JointDeviceFailure::Clock,
        JointDeviceFailure::Expired,
        JointDeviceFailure::Rejected,
    ] {
        for detected_ms in [1, 100, 200, 300] {
            let mut device = InstrumentedJoint::new();
            let mut execution = JointExecution::start_recorded(
                super::skill_execution_tests::prepared_recording(0.025),
                &mut device,
                EpisodeId::from_u128(88),
                EventBufferCapacity::new(32).expect("capacity"),
                PolicyId::from_u128(12),
            )
            .expect("recorded execution");
            let completion = JointDeviceCompletion::Failed {
                action_id: ActionId::from_u128(10),
                detected_at: time(0),
                reason,
            };
            device.injected = Some(completion);
            device.after_poll_sample = Some(time(1));
            execution.route_one(&mut device).expect("owner failure");
            device.inner.advance_to(time(detected_ms)).expect("clock");
            execution.supervise(&mut device).expect("fault Stop");
            let expected = match detected_ms {
                1 => JointWatchdogCause::OwnerCompletion {
                    completion,
                    detected_at: time(1),
                },
                300 => JointWatchdogCause::SessionExpired {
                    session_id: SessionId::from_u128(44),
                    expired_at: time(300),
                    detected_at: time(300),
                },
                _ => JointWatchdogCause::HoldingDeadline {
                    deadline: time(100),
                    detected_at: time(detected_ms),
                },
            };
            assert_eq!(execution.cause(), Some(expected));
            let snapshot = execution
                .recording()
                .expect("journal")
                .fault_snapshot()
                .expect("snapshot");
            assert_eq!(snapshot.cause(), expected);
            assert_eq!(snapshot.primary().completion(), Some(completion));
            assert_eq!(snapshot.primary().completion_received_at(), Some(time(1)));
            let stop = execution.stop().expect("independent Stop");
            let submitted = stop.submitted_at();
            let deadline = stop.deadline();
            assert_eq!(submitted, time(detected_ms));
            assert_eq!(deadline, time(detected_ms + 20));
            execution
                .cancel(
                    &mut device,
                    SessionId::from_u128(44),
                    CancellationReason::CallerRequested,
                )
                .expect("later cancellation");
            assert_eq!(execution.cause(), Some(expected));
            assert_eq!(
                execution.stop().expect("same Stop").submitted_at(),
                submitted
            );
            assert_eq!(execution.stop().expect("same Stop").deadline(), deadline);
            assert!(execution.successful_receipt(time(detected_ms)).is_err());
            assert!(
                execution
                    .recording()
                    .expect("incomplete history")
                    .export_events()
                    .is_err()
            );
        }
    }
}

#[test]
fn fault_snapshot_preserves_cause_when_stop_submission_is_rejected() {
    use kinetra_core::{CancellationReason, EpisodeId, PolicyId, SessionId};
    use kinetra_runtime::{EventBufferCapacity, JointExecution, JointRecordingError};
    let mut device = InstrumentedJoint::new();
    let mut execution = JointExecution::start_recorded(
        super::skill_execution_tests::prepared_recording(0.025),
        &mut device,
        EpisodeId::from_u128(88),
        EventBufferCapacity::new(21).expect("capacity"),
        PolicyId::from_u128(12),
    )
    .expect("start");
    device.reject_submission = true;
    device
        .sample_override
        .set(Some((device.clock_calls.get() + 2, time(1))));
    let submissions = device.submissions;
    assert!(
        execution
            .cancel(
                &mut device,
                SessionId::from_u128(44),
                CancellationReason::CallerRequested
            )
            .is_err()
    );
    let journal = execution.recording().expect("journal");
    let fault = journal
        .fault_snapshot()
        .expect("latched cause despite owner error");
    assert_eq!(fault.cause(), execution.cause().expect("cause"));
    assert!(
        fault.stop().is_none(),
        "rejected submission cannot create a Stop claim"
    );
    assert_eq!(
        fault.primary().phase(),
        JointFlightPhase::AwaitingCompletion
    );
    assert_eq!(journal.failure(), Some(JointRecordingError::FaultPath));
    let attempt = fault
        .stop_admission_failure()
        .expect("actual rejected attempt");
    assert_eq!(attempt.attempted_at(), time(1));
    assert_eq!(attempt.completion_deadline(), time(20));
    assert_eq!(attempt.action_id(), ActionId::from_u128(11));
    assert_eq!(fault.supervised_at(), time(1));
    assert_eq!(device.submissions, submissions + 1);
    assert!(
        execution.supervise(&mut device).is_err(),
        "clock cannot regress behind owner entry"
    );
    assert_eq!(device.submissions, submissions + 1);
    device.inner.advance_to(time(100)).expect("later time");
    assert!(execution.supervise(&mut device).is_err());
    let later = execution
        .recording()
        .expect("journal")
        .fault_snapshot()
        .expect("snapshot");
    assert_eq!(later.stop_admission_failure(), Some(attempt));
    assert_eq!(later.cause(), fault.cause());
    assert!(later.stop().is_none());
    assert_eq!(
        device.submissions,
        submissions + 1,
        "no retry after consumed token"
    );
    assert!(execution.successful_receipt(time(0)).is_err());
}

#[test]
fn holding_recovery_waits_for_delayed_primary_after_stop_measurement() {
    use kinetra_core::{
        EpisodeId, ExecutionEventKind, ExecutionId, JointState, PolicyId, StateSourceId,
        StateVersion,
    };
    use kinetra_runtime::{
        CausalReplay, EventBufferCapacity, JointExecution, JointReplayConfig, JointWatchdogStatus,
        ReplayPhase,
    };
    let mut device = InstrumentedJoint::new();
    let mut execution = JointExecution::start_recorded(
        super::skill_execution_tests::prepared_recording(0.025),
        &mut device,
        EpisodeId::from_u128(88),
        EventBufferCapacity::new(32).expect("capacity"),
        PolicyId::from_u128(12),
    )
    .expect("start");
    device.inner.advance_to(time(0)).expect("primary write");
    let primary = device
        .inner
        .poll_completion()
        .expect("poll")
        .expect("delayed primary ACK");
    device
        .inner
        .advance_to(time(100))
        .expect("holding deadline");
    execution.supervise(&mut device).expect("fault Stop");
    device.inner.advance_to(time(100)).expect("Stop write");
    execution
        .route_one(&mut device)
        .expect("Stop ACK overtakes primary ACK");
    let state = JointState::new(
        device.observe().expect("feedback"),
        StateSourceId::from_u128(5),
        StateVersion::new(2),
        time(150),
    )
    .expect("state");
    execution.observe(&device, state).expect("measured Stop");
    assert_eq!(
        execution.supervise(&mut device).expect("physical stopping"),
        JointWatchdogStatus::Stopped
    );
    let journal = execution.recording().expect("journal");
    assert_eq!(journal.failure(), None);
    assert!(
        journal
            .events()
            .all(|event| event.kind() != ExecutionEventKind::Terminal)
    );
    device
        .inner
        .advance_to(time(101))
        .expect("later primary reception");
    device.injected = Some(primary);
    execution
        .route_one(&mut device)
        .expect("deferred primary receipt");
    execution
        .supervise(&mut device)
        .expect("complete causal history");
    let journal = execution.recording().expect("journal");
    assert_eq!(journal.failure(), None);
    let config = JointReplayConfig::new(
        flight_verifier(),
        std::time::Duration::from_millis(100),
        std::time::Duration::from_millis(20),
    )
    .expect("timing");
    let summary = CausalReplay::replay_joint_with_timing(
        ExecutionId::from_u128(6),
        journal.events(),
        None,
        config,
    )
    .expect("deferred proof time retains causal order");
    assert_eq!(summary.phase(), ReplayPhase::Terminal);
    assert!(summary.termination().is_some());
    assert!(execution.successful_receipt(time(101)).is_err());
}

#[test]
fn holding_stop_submission_sample_does_not_extend_detection_based_budget() {
    use kinetra_core::{
        EpisodeId, ExecutionEventPayload, ExecutionId, JointState, PolicyId, StateSourceId,
        StateVersion,
    };
    use kinetra_runtime::{
        CausalReplay, EventBufferCapacity, JointExecution, JointReplayConfig, ReplayPhase,
    };
    let mut device = InstrumentedJoint::new();
    let mut execution = JointExecution::start_recorded(
        super::skill_execution_tests::prepared_recording(0.025),
        &mut device,
        EpisodeId::from_u128(88),
        EventBufferCapacity::new(32).expect("capacity"),
        PolicyId::from_u128(12),
    )
    .expect("start");
    device.inner.advance_to(time(0)).expect("primary write");
    execution.route_one(&mut device).expect("primary ACK");
    device
        .inner
        .advance_to(time(100))
        .expect("holding detection");
    device
        .sample_override
        .set(Some((device.clock_calls.get() + 2, time(101))));
    execution
        .supervise(&mut device)
        .expect("later Stop entry sample");
    let stop = execution.stop().expect("Stop");
    assert_eq!(stop.submitted_at(), time(101));
    assert_eq!(stop.deadline(), time(120));
    assert!(execution.recording().expect("journal").events().any(|event| matches!(event.payload_ref(),
        ExecutionEventPayload::JointFaultStopBound { submitted_at, complete_before, bound_at, .. }
            if *submitted_at == time(101) && *complete_before == time(120) && *bound_at == time(101))));
    device
        .inner
        .advance_to(time(101))
        .expect("Stop physical write");
    execution.route_one(&mut device).expect("Stop ACK");
    let state = JointState::new(
        device.observe().expect("feedback"),
        StateSourceId::from_u128(5),
        StateVersion::new(2),
        time(150),
    )
    .expect("state");
    execution.observe(&device, state).expect("measured Stop");
    execution.supervise(&mut device).expect("settled");
    let journal = execution.recording().expect("journal");
    assert_eq!(journal.failure(), None);
    let config = JointReplayConfig::new(
        flight_verifier(),
        std::time::Duration::from_millis(100),
        std::time::Duration::from_millis(20),
    )
    .expect("timing");
    assert_eq!(
        CausalReplay::replay_joint_with_timing(
            ExecutionId::from_u128(6),
            journal.events(),
            None,
            config
        )
        .expect("independent detection/submission replay")
        .phase(),
        ReplayPhase::Terminal
    );
}

#[test]
fn holding_failed_stop_keeps_delayed_primary_evidence_without_success() {
    use kinetra_core::{EpisodeId, ExecutionEventPayload, ExecutionId, PolicyId};
    use kinetra_runtime::{
        CausalReplay, EventBufferCapacity, JointExecution, JointReplayConfig, ReplayPhase,
    };
    for superseded in [false, true] {
        let mut device = InstrumentedJoint::new();
        let mut execution = JointExecution::start_recorded(
            super::skill_execution_tests::prepared_recording(0.025),
            &mut device,
            EpisodeId::from_u128(88),
            EventBufferCapacity::new(32).expect("capacity"),
            PolicyId::from_u128(12),
        )
        .expect("start");
        device.inner.advance_to(time(0)).expect("primary write");
        let primary = device
            .inner
            .poll_completion()
            .expect("poll")
            .expect("primary ACK");
        device.inner.advance_to(time(100)).expect("holding expiry");
        execution.supervise(&mut device).expect("Stop admitted");
        let action_id = execution.stop().expect("Stop").evidence().action_id();
        let failed = if superseded {
            JointDeviceCompletion::Superseded {
                action_id,
                superseded_at: time(100),
            }
        } else {
            JointDeviceCompletion::Failed {
                action_id,
                detected_at: time(100),
                reason: kinetra_core::JointDeviceFailure::Transport,
            }
        };
        device.injected = Some(failed);
        execution.route_one(&mut device).expect("Stop result");
        execution.supervise(&mut device).expect("unverified Stop");
        device.injected = Some(primary);
        execution
            .route_one(&mut device)
            .expect("delayed primary result");
        execution.supervise(&mut device).expect("still unverified");
        let journal = execution.recording().expect("journal");
        assert_eq!(journal.failure(), None);
        let events: Vec<_> = journal.events().copied().collect();
        assert!(
            matches!(events.last().expect("primary result").payload_ref(),
            ExecutionEventPayload::JointCompletionReceived { completion, .. } if *completion == primary)
        );
        let config = JointReplayConfig::new(
            flight_verifier(),
            std::time::Duration::from_millis(100),
            std::time::Duration::from_millis(20),
        )
        .expect("timing");
        let replay = CausalReplay::replay_joint_with_timing(
            ExecutionId::from_u128(6),
            events.iter(),
            None,
            config,
        )
        .expect("failure prefix with deferred primary");
        assert_eq!(replay.phase(), ReplayPhase::Terminal);
        assert_eq!(replay.conclusion(), None);
        assert_eq!(
            replay.termination(),
            journal
                .terminal_receipt()
                .map(kinetra_core::ExecutionTerminalReceipt::termination)
        );
        assert!(journal.terminal_receipt().is_some());
        reject_failed_stop_history_extensions(&events, primary, failed, config);
        assert!(execution.successful_receipt(time(100)).is_err());
    }
}

fn reject_failed_stop_history_extensions(
    events: &[kinetra_core::ExecutionEvent],
    primary: JointDeviceCompletion,
    failed: JointDeviceCompletion,
    config: kinetra_runtime::JointReplayConfig,
) {
    use kinetra_core::{EpisodeId, ExecutionEventPayload, ExecutionId};
    use kinetra_runtime::CausalReplay;
    for payload in [
        ExecutionEventPayload::JointCompletionReceived {
            completion: primary,
            received_at: time(100),
        },
        ExecutionEventPayload::JointCompletionReceived {
            completion: failed,
            received_at: time(100),
        },
        ExecutionEventPayload::VerificationCompleted {
            conclusion: kinetra_core::VerificationConclusion::Verified,
            verified_at: time(100),
        },
    ] {
        let mut forged = events.to_vec();
        forged.push(
            kinetra_core::ExecutionEvent::new(
                kinetra_core::EventId::from_u128(999),
                EpisodeId::from_u128(88),
                ExecutionId::from_u128(6),
                kinetra_core::EventSequence::new(events.len() as u64 + 1),
                time(100),
                payload,
            )
            .expect("well-formed mutation"),
        );
        assert!(
            CausalReplay::replay_joint_with_timing(
                ExecutionId::from_u128(6),
                forged.iter(),
                None,
                config
            )
            .is_err(),
            "duplicates and invented success remain invalid"
        );
    }
}

#[test]
fn holding_stop_timeout_records_first_detection_and_retains_late_ack() {
    use kinetra_core::{
        ExecutionEventPayload, ExecutionId, ExecutionStage, JointState, StateSourceId, StateVersion,
    };
    use kinetra_runtime::{CausalReplay, ReplayPhase};
    for mode in 0..3 {
        let (mut device, mut execution) = recorded_instrumented_joint();
        device.inner.advance_to(time(0)).expect("primary write");
        execution.route_one(&mut device).expect("primary ACK");
        device
            .inner
            .advance_to(time(100))
            .expect("holding deadline");
        execution.supervise(&mut device).expect("Stop submission");
        device.inner.advance_to(time(100)).expect("Stop write");
        let ack = device
            .inner
            .poll_completion()
            .expect("poll")
            .expect("Stop ACK");
        if mode == 2 {
            device.injected = Some(ack);
            execution.route_one(&mut device).expect("timely ACK");
        }
        device.inner.advance_to(time(120)).expect("Stop deadline");
        match mode {
            0 => {
                execution
                    .supervise(&mut device)
                    .expect("missing ACK timeout");
            }
            1 => {
                device.injected = Some(ack);
                execution
                    .route_one(&mut device)
                    .expect("late ACK detects timeout");
            }
            _ => {
                let state = JointState::new(
                    device.observe().expect("feedback"),
                    StateSourceId::from_u128(5),
                    StateVersion::new(2),
                    time(150),
                )
                .expect("state");
                assert!(
                    execution.observe(&device, state).is_err(),
                    "late feedback cannot verify Stop"
                );
            }
        }
        let journal = execution.recording().expect("journal");
        assert_eq!(journal.failure(), None);
        assert!(journal.events().any(|event| matches!(event.payload_ref(), ExecutionEventPayload::DeadlineExceeded { deadline_at, detected_at, .. } if *deadline_at == time(120) && *detected_at == time(120))));
        device
            .inner
            .advance_to(time(121))
            .expect("later supervision");
        if mode == 0 {
            device.injected = Some(ack);
            execution
                .route_one(&mut device)
                .expect("late ACK retained after timeout");
        }
        execution
            .supervise(&mut device)
            .expect("timeout stays latched");
        let journal = execution.recording().expect("journal");
        assert_eq!(journal.failure(), None);
        let events: Vec<_> = journal.events().copied().collect();
        let stage = if mode == 2 {
            ExecutionStage::Observation
        } else {
            ExecutionStage::Acknowledgement
        };
        assert_eq!(events.iter().filter(|event| matches!(event.payload_ref(), ExecutionEventPayload::DeadlineExceeded { stage: actual, .. } if *actual == stage)).count(), 1);
        let config = holding_replay_config();
        let summary = CausalReplay::replay_joint_with_timing(
            ExecutionId::from_u128(6),
            &events,
            None,
            config,
        )
        .expect("timeout prefix");
        assert_eq!(summary.phase(), ReplayPhase::Terminal);
        assert_eq!(summary.conclusion(), None);
        assert_eq!(
            summary.termination(),
            journal
                .terminal_receipt()
                .map(kinetra_core::ExecutionTerminalReceipt::termination)
        );
        assert!(journal.terminal_receipt().is_some());
        assert_eq!(execution.stop().expect("Stop").completion(), Some(ack));
        assert!(execution.successful_receipt(time(121)).is_err());
        reject_joint_timeout_mutations(&events, config);
    }
}

fn reject_joint_timeout_mutations(
    events: &[kinetra_core::ExecutionEvent],
    config: kinetra_runtime::JointReplayConfig,
) {
    use kinetra_core::{ExecutionEvent, ExecutionEventPayload, ExecutionId, ExecutionStage};
    use kinetra_runtime::CausalReplay;
    let index = events
        .iter()
        .position(|event| {
            matches!(
                event.payload_ref(),
                ExecutionEventPayload::DeadlineExceeded { .. }
            )
        })
        .expect("timeout");
    let original = events[index];
    let ExecutionEventPayload::DeadlineExceeded { stage, .. } = *original.payload_ref() else {
        panic!("timeout")
    };
    for payload in [
        ExecutionEventPayload::DeadlineExceeded {
            stage,
            deadline_at: time(119),
            detected_at: time(120),
        },
        ExecutionEventPayload::DeadlineExceeded {
            stage,
            deadline_at: time(120),
            detected_at: time(119),
        },
        ExecutionEventPayload::DeadlineExceeded {
            stage: ExecutionStage::Supervisor,
            deadline_at: time(120),
            detected_at: time(120),
        },
    ] {
        let mut changed = events[..=index].to_vec();
        changed[index] = ExecutionEvent::new(
            original.event_id(),
            original.episode_id(),
            original.execution_id(),
            original.sequence(),
            original.recorded_at(),
            payload,
        )
        .expect("structural event");
        assert!(
            CausalReplay::replay_joint_with_timing(
                ExecutionId::from_u128(6),
                &changed,
                None,
                config
            )
            .is_err()
        );
    }
    for payload in [
        *original.payload_ref(),
        ExecutionEventPayload::VerificationCompleted {
            conclusion: kinetra_core::VerificationConclusion::Verified,
            verified_at: time(121),
        },
    ] {
        let mut changed = events.to_vec();
        changed.push(
            ExecutionEvent::new(
                kinetra_core::EventId::from_u128(999),
                original.episode_id(),
                original.execution_id(),
                kinetra_core::EventSequence::new(events.len() as u64 + 1),
                time(121),
                payload,
            )
            .expect("extension"),
        );
        assert!(
            CausalReplay::replay_joint_with_timing(
                ExecutionId::from_u128(6),
                &changed,
                None,
                config
            )
            .is_err()
        );
    }
}

fn recorded_instrumented_joint() -> (InstrumentedJoint, kinetra_runtime::JointExecution) {
    let mut device = InstrumentedJoint::new();
    let execution = kinetra_runtime::JointExecution::start_recorded(
        super::skill_execution_tests::prepared_recording(0.025),
        &mut device,
        kinetra_core::EpisodeId::from_u128(88),
        kinetra_runtime::EventBufferCapacity::new(32).expect("capacity"),
        kinetra_core::PolicyId::from_u128(12),
    )
    .expect("start");
    (device, execution)
}

#[test]
fn holding_failure_terminal_does_not_wait_for_owner_results_or_change_after_them() {
    use kinetra_core::{ExecutionFailureReason, ExecutionId, ExecutionStage, ExecutionTermination};
    use kinetra_runtime::{CausalReplay, ReplayPhase};
    for late_failure in [false, true] {
        let (mut device, mut execution) = recorded_instrumented_joint();
        device.inner.advance_to(time(0)).expect("primary write");
        let primary = device
            .inner
            .poll_completion()
            .expect("poll")
            .expect("primary ACK");
        device.inner.advance_to(time(100)).expect("holding expiry");
        execution.supervise(&mut device).expect("Stop accepted");
        device.inner.advance_to(time(100)).expect("Stop write");
        let stop = device
            .inner
            .poll_completion()
            .expect("poll")
            .expect("Stop ACK");
        device
            .inner
            .advance_to(time(120))
            .expect("Stop completion deadline");
        execution
            .supervise(&mut device)
            .expect("bounded terminal decision");
        let config = holding_replay_config();
        let journal = execution.recording().expect("journal");
        let receipt = journal
            .terminal_receipt()
            .expect("task terminal without owner results");
        assert_eq!(receipt.recorded_at(), time(120));
        assert_eq!(
            receipt.termination(),
            ExecutionTermination::Failed {
                stage: ExecutionStage::Acknowledgement,
                reason: ExecutionFailureReason::FallbackFailed,
                occurred_at: time(120)
            }
        );
        assert!(execution.primary().completion().is_none());
        assert!(execution.stop().expect("Stop").completion().is_none());
        let summary = CausalReplay::replay_joint_with_timing(
            ExecutionId::from_u128(6),
            journal.events(),
            None,
            config,
        )
        .expect("terminal without fabricated completions");
        assert_eq!(summary.phase(), ReplayPhase::Terminal);
        assert_eq!(summary.conclusion(), None);
        reject_joint_failure_terminal_mutations(
            &journal.events().copied().collect::<Vec<_>>(),
            config,
        );
        device.inner.advance_to(time(121)).expect("late reception");
        device.injected = Some(if late_failure {
            JointDeviceCompletion::Failed {
                action_id: execution.stop().expect("Stop").evidence().action_id(),
                detected_at: time(121),
                reason: kinetra_core::JointDeviceFailure::Transport,
            }
        } else {
            stop
        });
        execution.route_one(&mut device).expect("late Stop result");
        device.injected = Some(primary);
        execution
            .route_one(&mut device)
            .expect("late primary result");
        execution
            .supervise(&mut device)
            .expect("terminal remains immutable");
        let journal = execution.recording().expect("journal");
        assert_eq!(journal.failure(), None);
        assert_eq!(journal.terminal_receipt(), Some(receipt));
        let summary = CausalReplay::replay_joint_with_timing(
            ExecutionId::from_u128(6),
            journal.events(),
            None,
            config,
        )
        .expect("late evidence after terminal");
        assert_eq!(summary.phase(), ReplayPhase::Terminal);
        assert_eq!(summary.termination(), Some(receipt.termination()));
        assert_eq!(summary.conclusion(), None);
        assert_eq!(
            journal
                .events()
                .filter(|event| matches!(
                    event.payload_ref(),
                    kinetra_core::ExecutionEventPayload::Terminal { .. }
                ))
                .count(),
            1
        );
    }
}

fn reject_joint_failure_terminal_mutations(
    events: &[kinetra_core::ExecutionEvent],
    config: kinetra_runtime::JointReplayConfig,
) {
    use kinetra_core::{
        ExecutionEvent, ExecutionEventPayload, ExecutionFailureReason, ExecutionStage,
        ExecutionTerminalReceipt, ExecutionTermination, IntentId,
    };
    use kinetra_runtime::CausalReplay;
    let index = events
        .iter()
        .position(|event| matches!(event.payload_ref(), ExecutionEventPayload::Terminal { .. }))
        .expect("terminal");
    let original = events[index];
    let ExecutionEventPayload::Terminal { receipt } = *original.payload_ref() else {
        panic!("terminal")
    };
    for (intent, stage, reason, occurred_at) in [
        (
            IntentId::from_u128(999),
            ExecutionStage::Acknowledgement,
            ExecutionFailureReason::FallbackFailed,
            time(120),
        ),
        (
            receipt.intent_id(),
            ExecutionStage::Observation,
            ExecutionFailureReason::FallbackFailed,
            time(120),
        ),
        (
            receipt.intent_id(),
            ExecutionStage::Acknowledgement,
            ExecutionFailureReason::DeadlineExceeded,
            time(120),
        ),
        (
            receipt.intent_id(),
            ExecutionStage::Acknowledgement,
            ExecutionFailureReason::FallbackFailed,
            time(119),
        ),
    ] {
        let mut changed = events.to_vec();
        changed[index] = ExecutionEvent::new(
            original.event_id(),
            original.episode_id(),
            original.execution_id(),
            original.sequence(),
            original.recorded_at(),
            ExecutionEventPayload::Terminal {
                receipt: ExecutionTerminalReceipt::new(
                    receipt.execution_id(),
                    intent,
                    ExecutionTermination::Failed {
                        stage,
                        reason,
                        occurred_at,
                    },
                    receipt.recorded_at(),
                )
                .expect("receipt"),
            },
        )
        .expect("event");
        assert!(
            CausalReplay::replay_joint_with_timing(receipt.execution_id(), &changed, None, config)
                .is_err()
        );
    }
}

fn holding_replay_config() -> kinetra_runtime::JointReplayConfig {
    kinetra_runtime::JointReplayConfig::new(
        flight_verifier(),
        std::time::Duration::from_millis(100),
        std::time::Duration::from_millis(20),
    )
    .expect("timing")
}

#[test]
fn rejected_stop_after_owner_failure_preserves_cause_without_submission_claim() {
    use kinetra_core::{EpisodeId, ExecutionEventPayload, PolicyId};
    use kinetra_runtime::{EventBufferCapacity, JointExecution, JointWatchdogCause};
    let mut device = InstrumentedJoint::new();
    let mut execution = JointExecution::start_recorded(
        super::skill_execution_tests::prepared_recording(0.025),
        &mut device,
        EpisodeId::from_u128(88),
        EventBufferCapacity::new(32).expect("capacity"),
        PolicyId::from_u128(12),
    )
    .expect("start");
    let completion = JointDeviceCompletion::Failed {
        action_id: ActionId::from_u128(10),
        detected_at: time(0),
        reason: JointDeviceFailure::Transport,
    };
    device.injected = Some(completion);
    execution
        .route_one(&mut device)
        .expect("accepted owner failure");
    device.reject_submission = true;
    assert!(execution.supervise(&mut device).is_err());
    assert_eq!(
        execution.cause(),
        Some(JointWatchdogCause::OwnerCompletion {
            completion,
            detected_at: time(0)
        })
    );
    let journal = execution.recording().expect("journal");
    assert_eq!(journal.failure(), None);
    assert!(journal.fault_snapshot().expect("snapshot").stop().is_none());
    assert!(journal.events().any(|event| matches!(
        event.payload_ref(),
        ExecutionEventPayload::JointOwnerFailureDetected { .. }
    )));
    assert!(!journal.events().any(|event| matches!(
        event.payload_ref(),
        ExecutionEventPayload::JointFaultStopBound { .. }
    )));
    assert!(journal.events().any(|event| matches!(
        event.payload_ref(),
        ExecutionEventPayload::JointStopAdmissionRejected { .. }
    )));
    assert!(journal.export_events().is_ok());
    assert!(journal.terminal_receipt().is_some());
    assert!(execution.successful_receipt(time(0)).is_err());
}

#[test]
fn submission_diagnostics_distinguish_clock_failure_from_actual_owner_rejection() {
    use kinetra_runtime::JointSubmissionError;
    use std::error::Error;
    let mut device = InstrumentedJoint::new();
    device.fail_sample.set(Some(1));
    let clock_error = JointCommandFlight::submit(
        &mut device,
        command(JointAction::Stop, 20, 0, 500),
        flight_verifier(),
        JointVerificationGoal::Stopped,
        time(100),
    )
    .expect_err("clock unavailable");
    assert!(matches!(
        clock_error,
        JointSubmissionError::Device(SimJointError::ClockDomain)
    ));
    assert_eq!(device.submissions, 0);
    device.reject_submission = true;
    device.next_sample.set(Some(time(3)));
    let rejection = JointCommandFlight::submit(
        &mut device,
        command(JointAction::Stop, 21, 0, 500),
        flight_verifier(),
        JointVerificationGoal::Stopped,
        time(100),
    )
    .expect_err("owner rejected");
    assert!(
        rejection
            .source()
            .expect("typed source")
            .is::<SimJointError>()
    );
    let JointSubmissionError::OwnerAdmission { attempt, error } = rejection else {
        panic!("must distinguish owner admission");
    };
    assert!(matches!(error, SimJointError::ClockDomain));
    assert_eq!(attempt.attempted_at(), time(3));
    assert_eq!(attempt.completion_deadline(), time(100));
    assert_eq!(attempt.action_id(), ActionId::from_u128(21));
    assert_eq!(device.submissions, 1);
    assert!(
        device
            .inner
            .poll_completion()
            .expect("no accepted action")
            .is_none()
    );
}

#[test]
fn stop_clock_failure_does_not_fabricate_owner_admission_evidence() {
    use kinetra_core::{CancellationReason, EpisodeId, PolicyId, SessionId};
    use kinetra_runtime::{EventBufferCapacity, JointExecution, JointRecordingError};
    let mut device = InstrumentedJoint::new();
    let mut execution = JointExecution::start_recorded(
        super::skill_execution_tests::prepared_recording(0.025),
        &mut device,
        EpisodeId::from_u128(88),
        EventBufferCapacity::new(21).expect("capacity"),
        PolicyId::from_u128(12),
    )
    .expect("start");
    let submissions = device.submissions;
    device.fail_sample.set(Some(device.clock_calls.get() + 2));
    assert!(
        execution
            .cancel(
                &mut device,
                SessionId::from_u128(44),
                CancellationReason::CallerRequested
            )
            .is_err()
    );
    let journal = execution.recording().expect("journal");
    let fault = journal.fault_snapshot().expect("cause retained");
    assert!(fault.stop_admission_failure().is_none());
    assert!(fault.stop().is_none());
    assert_eq!(device.submissions, submissions);
    assert_eq!(journal.failure(), Some(JointRecordingError::FaultPath));
    assert!(journal.export_events().is_err());
    assert!(execution.successful_receipt(time(0)).is_err());
}
