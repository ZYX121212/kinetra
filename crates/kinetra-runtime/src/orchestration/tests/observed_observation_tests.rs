use std::{cell::Cell, rc::Rc};

use super::*;

struct CountingDevice {
    inner: TestDevice,
    reads: Rc<Cell<usize>>,
}

impl Device for CountingDevice {
    fn id(&self) -> DeviceId {
        self.inner.id()
    }
    fn health(&self) -> Health {
        self.inner.health()
    }
}

impl MotionDevice for CountingDevice {
    type Error = TestDeviceError;

    fn dispatch_timestamp(&self, not_before: Timestamp) -> Result<Timestamp, Self::Error> {
        self.inner.dispatch_timestamp(not_before)
    }
    fn dispatch(
        &mut self,
        action: kinetra_core::DispatchableAction<MotionAction>,
    ) -> Result<DeviceDispatchAck, Self::Error> {
        self.inner.dispatch(action)
    }
    fn observe(&self) -> Result<MotionObservation, Self::Error> {
        self.reads.set(self.reads.get() + 1);
        self.inner.observe()
    }
}

fn dispatched(intent: MotionIntent) -> (MotionExecutionOrchestrator, CountingDevice) {
    let mut execution = orchestrator(EventId::from_u128(1));
    execution
        .begin(
            request(intent),
            authority(true),
            &snapshot(1_000),
            admission(3),
        )
        .expect("admitted fixture");
    let mut device = CountingDevice {
        inner: TestDevice::healthy(stationary_observation(MAP)),
        reads: Rc::new(Cell::new(0)),
    };
    execution
        .dispatch(
            ACTION,
            FALLBACK_ACTION,
            &snapshot(1_000),
            policy_deadline(),
            cycle(),
            &mut device,
        )
        .expect("fixture dispatch");
    (execution, device)
}

fn clock<const N: usize>(times: [Timestamp; N]) -> impl FnMut() -> Timestamp {
    let mut times = times.into_iter();
    move || {
        times
            .next()
            .expect("only the declared bounded clock samples are allowed")
    }
}

fn tick(at: u64) -> MotionSupervisorTick {
    MotionSupervisorTick::new(time(at), FALLBACK_ACTION, fallback_timing(at), None)
}

fn local_loop() -> (MotionControlLoop<CountingDevice>, Rc<Cell<usize>>) {
    let (execution, device) = dispatched(MotionIntent::Stop);
    let reads = Rc::clone(&device.reads);
    let supervisor = MotionSupervisor::new(
        time(55),
        MotionSupervisorCadence::new(Duration::from_nanos(100)).expect("cadence"),
    )
    .expect("supervisor");
    (
        MotionControlLoop::new(execution, supervisor, device).expect("control owner"),
        reads,
    )
}

#[test]
fn records_after_read_without_retiming_source_and_replays_to_completion() {
    let (mut execution, device) = dispatched(MotionIntent::Stop);
    execution
        .observe_observed(&device, clock([time(58), time(65)]))
        .expect("actual recording after acquisition");
    assert_eq!(device.reads.get(), 1);
    let event = execution.events().last().expect("observation event");
    assert_eq!(event.recorded_at(), time(65));
    assert_eq!(event.evidence_at(), time(60));
    assert_eq!(execution.pending_observation_started_at(), None);
    execution
        .verify(verification_timing())
        .expect("verified stop");
    let replay = CausalReplay::replay(EXECUTION, execution.events(), execution.event_loss())
        .expect("causal observed execution");
    assert_eq!(replay.phase(), ReplayPhase::Completed);
}

#[test]
fn invalid_entry_clock_never_calls_the_device() {
    for at in [time(54), watchdog_time(60)] {
        let (mut execution, device) = dispatched(MotionIntent::Stop);
        assert!(matches!(
            execution.observe_observed(&device, clock([at])),
            Err(MotionExecutionError::InvalidTiming(_))
        ));
        assert_eq!(device.reads.get(), 0);
        assert_eq!(execution.pending_observation_started_at(), None);
        assert_eq!(execution.phase(), MotionExecutionPhase::AwaitingObservation);
    }
}

#[test]
fn completion_clock_fault_retains_original_read_and_recovery_never_reads_again() {
    for completion in [time(59), watchdog_time(70)] {
        let (mut execution, mut device) = dispatched(MotionIntent::Stop);
        let previous_count = execution.event_count();
        assert!(matches!(
            execution.observe_observed(&device, clock([time(60), completion])),
            Err(MotionExecutionError::InvalidTiming(_))
        ));
        assert_eq!(execution.pending_observation_started_at(), Some(time(60)));
        assert_eq!(execution.event_count(), previous_count);
        assert_eq!(
            execution.observe(&device, time(65)),
            Err(MotionExecutionError::ObservationCompletionPending)
        );
        assert_eq!(
            execution.observe_observed(&device, clock([])),
            Err(MotionExecutionError::ObservationCompletionPending)
        );
        assert!(
            execution
                .finish_observation_observed(clock([time(59)]))
                .is_err()
        );
        device.inner.observation = MotionObservation::new(
            DEVICE,
            time(68),
            pose(MAP, 4.0),
            PlanarVelocity::stationary(BODY),
        );
        execution
            .finish_observation_observed(clock([time(70)]))
            .expect("recover original read");
        assert_eq!(device.reads.get(), 1);
        let event = execution.events().last().expect("recorded original");
        assert_eq!(event.recorded_at(), time(70));
        assert_eq!(
            event.payload(),
            ExecutionEventPayload::Observed {
                observation: stationary_observation(MAP),
            }
        );
        assert_eq!(
            execution.finish_observation_observed(clock([])),
            Err(MotionExecutionError::NoObservationCompletionPending)
        );
    }
}

#[test]
fn failed_device_read_survives_clock_recovery_as_failure_not_a_new_success() {
    let (mut execution, mut device) = dispatched(MotionIntent::Stop);
    device.inner.observe_fails = true;
    assert!(
        execution
            .observe_observed(&device, clock([time(60), time(59)]))
            .is_err()
    );
    device.inner.observe_fails = false;
    let MotionStepOutcome::Terminated(receipt) = execution
        .finish_observation_observed(clock([time(70)]))
        .expect("retained failure recorded")
    else {
        panic!("read failure cannot become physical success");
    };
    assert_eq!(device.reads.get(), 1);
    assert_eq!(receipt.recorded_at(), time(70));
    assert!(matches!(
        receipt.termination(),
        ExecutionTermination::Failed {
            stage: ExecutionStage::Observation,
            reason: ExecutionFailureReason::ObservationInvalid,
            ..
        }
    ));
}

#[test]
fn foreign_source_observation_is_not_made_fresh_by_host_recording_time() {
    let (mut execution, mut device) = dispatched(MotionIntent::Stop);
    device.inner.observation = MotionObservation::new(
        DEVICE,
        watchdog_time(60),
        pose(MAP, 0.0),
        PlanarVelocity::stationary(BODY),
    );
    assert!(matches!(
        execution
            .observe_observed(&device, clock([time(60), time(65)]))
            .expect("coherent host read interval"),
        MotionStepOutcome::Terminated(_)
    ));
    assert_eq!(device.reads.get(), 1);
}

#[test]
fn new_fallback_dispatch_supersedes_cached_old_observation() {
    let (mut execution, mut device) = dispatched(MotionIntent::MoveTo {
        target: pose(MAP, 1.0),
    });
    assert!(
        execution
            .observe_observed(&device, clock([time(60), time(59)]))
            .is_err()
    );
    execution
        .cancel(
            cancellation_request(CancellationReason::CallerRequested, 65),
            &snapshot(1_000),
            &mut device,
        )
        .expect("stronger controlled stop");
    assert_eq!(execution.pending_observation_started_at(), None);
    assert_eq!(
        execution.finish_observation_observed(clock([])),
        Err(MotionExecutionError::NoObservationCompletionPending)
    );
    device.inner.observation = MotionObservation::new(
        DEVICE,
        time(85),
        pose(MAP, 0.1),
        PlanarVelocity::stationary(BODY),
    );
    execution
        .observe_observed(&device, clock([time(85), time(90)]))
        .expect("new stop observation");
    assert_eq!(device.reads.get(), 2);
    let event = execution
        .events()
        .last()
        .expect("fresh fallback observation");
    assert_eq!(event.evidence_at(), time(85));
}

#[test]
fn local_loop_uses_actual_completion_as_its_next_tick_floor() {
    let (mut control, reads) = local_loop();
    control
        .cycle_with_observed_observation(tick(58), &snapshot(1_000), clock([time(59), time(65)]))
        .expect("supervised acquisition");
    assert_eq!(reads.get(), 1);
    assert_eq!(control.last_local_event_at(), Some(time(65)));
    assert_eq!(control.supervisor().last_tick_at(), time(58));
    assert!(matches!(
        control.cycle(
            MotionControlCycle::new(
                tick(64),
                MotionControlOperation::Verify {
                    timing: verification_timing()
                }
            ),
            &snapshot(1_000)
        ),
        Err(MotionControlLoopError::Timing(_))
    ));
}

#[test]
fn recovery_cycle_keeps_cadence_and_read_ownership_separate() {
    let (mut control, reads) = local_loop();
    assert!(
        control
            .cycle_with_observed_observation(
                tick(58),
                &snapshot(1_000),
                clock([time(60), time(59)])
            )
            .is_err()
    );
    assert_eq!(control.supervisor().last_tick_at(), time(55));
    assert_eq!(control.last_local_event_at(), Some(time(60)));
    assert!(
        control
            .cycle_with_observed_observation(tick(59), &snapshot(1_000), clock([]))
            .is_err()
    );
    control
        .cycle_with_observed_observation(tick(65), &snapshot(1_000), clock([time(70)]))
        .expect("supervised recovery uses one clock read and no device call");
    assert_eq!(reads.get(), 1);
    assert_eq!(control.last_local_event_at(), Some(time(70)));
    assert_eq!(control.supervisor().last_tick_at(), time(65));
}

#[test]
fn observed_entry_cannot_predate_the_current_supervisor_tick() {
    let (mut control, reads) = local_loop();
    assert!(
        control
            .cycle_with_observed_observation(tick(60), &snapshot(1_000), clock([time(59)]))
            .is_err()
    );
    assert_eq!(reads.get(), 0);
    assert_eq!(control.supervisor().last_tick_at(), time(55));
}

#[test]
fn emergency_preempts_observed_read_and_does_not_sample_its_clock() {
    let (mut control, reads) = local_loop();
    let tick = MotionSupervisorTick::new(
        time(60),
        FALLBACK_ACTION,
        fallback_timing(60),
        Some(kinetra_core::EmergencyStopLatch::new(
            SafetyRuleId::from_u128(99),
            time(59),
        )),
    );
    let result = control
        .cycle_with_observed_observation(tick, &snapshot(1_000), clock([]))
        .expect("emergency owns the cycle");
    assert!(matches!(
        result,
        MotionStepOutcome::Advanced(MotionControlCycleStatus::SupervisorFallbackDispatched {
            trigger: FallbackTrigger::EmergencyStop,
            ..
        })
    ));
    assert_eq!(reads.get(), 0);
}

#[test]
fn direct_cancellation_cannot_rewind_past_the_unrecorded_read_start() {
    let (mut execution, mut device) = dispatched(MotionIntent::MoveTo {
        target: pose(MAP, 1.0),
    });
    assert!(
        execution
            .observe_observed(&device, clock([time(60), time(59)]))
            .is_err()
    );
    let previous_count = execution.event_count();
    assert!(matches!(execution.cancel(
        cancellation_request(CancellationReason::CallerRequested, 59), &snapshot(1_000), &mut device,
    ), Err(MotionExecutionError::InvalidTiming(error))
        if error.relation() == MotionTimingRelation::EventAfterObservationStart));
    assert_eq!(execution.event_count(), previous_count);
    assert_eq!(execution.pending_observation_started_at(), Some(time(60)));
    assert_eq!(device.inner.dispatch_count, 1);
}

#[test]
fn cancelling_an_existing_stop_preserves_its_cached_observation() {
    let (mut execution, mut device) = dispatched(MotionIntent::Stop);
    assert!(
        execution
            .observe_observed(&device, clock([time(60), time(59)]))
            .is_err()
    );
    execution
        .cancel(
            cancellation_request(CancellationReason::CallerRequested, 65),
            &snapshot(1_000),
            &mut device,
        )
        .expect("adopt existing stop");
    assert_eq!(execution.pending_observation_started_at(), Some(time(60)));
    execution
        .finish_observation_observed(clock([time(70)]))
        .expect("record original stopped state");
    let outcome = execution
        .verify(MotionVerificationTiming::new(time(75), time(80)).expect("timing"))
        .expect("verify cancellation");
    assert!(matches!(outcome, MotionStepOutcome::Terminated(_)));
    assert_eq!(device.reads.get(), 1);
    assert_eq!(device.inner.dispatch_count, 1);
    CausalReplay::replay(EXECUTION, execution.events(), execution.event_loss())
        .expect("adopted stop retains coherent physical proof");
}

#[test]
fn overlong_read_does_not_extend_cadence_and_next_tick_preempts_verification() {
    let (mut control, reads) = local_loop();
    control
        .cycle_with_observed_observation(tick(60), &snapshot(1_000), clock([time(60), time(200)]))
        .expect("late read is recorded honestly");
    assert_eq!(control.supervisor().next_tick_deadline(), time(160));
    assert_eq!(control.last_local_event_at(), Some(time(200)));
    let outcome = control
        .cycle_with_observed_observation(tick(201), &snapshot(1_000), clock([]))
        .expect("cadence failure preempts the wrong phase operation");
    assert!(matches!(
        outcome,
        MotionStepOutcome::Advanced(MotionControlCycleStatus::SupervisorFallbackDispatched {
            trigger: FallbackTrigger::DeadlineExceeded,
            ..
        })
    ));
    assert_eq!(reads.get(), 1);
}

#[test]
fn recording_exhaustion_halts_recovery_without_another_read() {
    let (mut execution, device) = dispatched(MotionIntent::Stop);
    assert!(
        execution
            .observe_observed(&device, clock([time(60), time(59)]))
            .is_err()
    );
    execution.event_ids_exhausted = true;
    assert_eq!(
        execution.finish_observation_observed(clock([time(65)])),
        Err(MotionExecutionError::EventIdExhausted)
    );
    assert_eq!(execution.phase(), MotionExecutionPhase::RecordingFailed);
    assert_eq!(execution.pending_observation_started_at(), None);
    assert!(execution.observe_observed(&device, clock([])).is_err());
    assert_eq!(device.reads.get(), 1);
}

#[test]
fn recovery_cannot_precede_an_intervening_local_heartbeat() {
    let (mut execution, device) = dispatched(MotionIntent::Stop);
    assert!(
        execution
            .observe_observed(&device, clock([time(60), time(59)]))
            .is_err()
    );
    execution
        .heartbeat(SESSION, time(70), time(850))
        .expect("later local event");
    assert!(
        execution
            .finish_observation_observed(clock([time(65)]))
            .is_err()
    );
    assert_eq!(execution.pending_observation_started_at(), Some(time(60)));
    execution
        .finish_observation_observed(clock([time(75)]))
        .expect("ordered recovery");
    assert_eq!(device.reads.get(), 1);
    assert_eq!(execution.latest_recorded_at(), Some(time(75)));
}

#[test]
fn deferred_observation_replay_still_checks_ack_and_later_decision_times() {
    let (mut execution, device) = dispatched(MotionIntent::Stop);
    assert!(
        execution
            .observe_observed(&device, clock([time(60), time(59)]))
            .is_err()
    );
    execution
        .heartbeat(SESSION, time(65), time(850))
        .expect("intervening control event");
    execution
        .finish_observation_observed(clock([time(70)]))
        .expect("deferred read");
    execution
        .verify(MotionVerificationTiming::new(time(75), time(80)).expect("timing"))
        .expect("verified");
    let original = execution.events().copied().collect::<Vec<_>>();
    CausalReplay::replay(EXECUTION, &original, None).expect("honest delayed observation");
    for kind in [
        ExecutionEventKind::Observed,
        ExecutionEventKind::VerificationCompleted,
    ] {
        let mut events = original.clone();
        let event = events
            .iter_mut()
            .find(|event| event.kind() == kind)
            .expect("fixture event");
        let (payload, start, end) = if kind == ExecutionEventKind::Observed {
            (
                ExecutionEventPayload::Observed {
                    observation: MotionObservation::new(
                        DEVICE,
                        time(54),
                        pose(MAP, 0.0),
                        PlanarVelocity::stationary(BODY),
                    ),
                },
                55,
                54,
            )
        } else {
            (
                ExecutionEventPayload::VerificationCompleted {
                    conclusion: VerificationConclusion::Verified,
                    verified_at: time(62),
                },
                65,
                62,
            )
        };
        *event = ExecutionEvent::new(
            event.event_id(),
            event.episode_id(),
            event.execution_id(),
            event.sequence(),
            event.recorded_at(),
            payload,
        )
        .expect("forged local record remains ordered");
        assert_eq!(
            CausalReplay::replay(EXECUTION, &events, None),
            Err(ReplayError::InvalidEvidenceTime(TimeError::BeforeStart {
                start_nanos: start,
                end_nanos: end
            }))
        );
    }
}
