//! Qualification of the executable's actual host motion owner, without a parent validator.

use super::*;
use crate::motion::{
    ActiveMotion, ActiveMotionConfig, MAP, MotionAdvance, MotionInterruption, MotionStart,
    new_event_storage,
};
use kinetra_core::{
    CancellationReason, ExecutionEvent, ExecutionEventKind, ExecutionId, InvocationId, PlanarPose,
    SessionId,
};
use kinetra_runtime::{CausalReplay, ReplayPhase};

const CLOCK: u128 = 801;

fn start(origin: Instant, client: &mut InferenceClient, target: f64) -> ActiveMotion {
    let clock = ClockId::new(CLOCK).expect("clock");
    let at = crate::app::control_timestamp(origin, clock);
    let config = ActiveMotionConfig {
        target: PlanarPose::new(MAP, target, 0.0, 0.0).expect("target"),
        max_duration_nanos: 2_000_000_000,
        invocation_id: InvocationId::from_u128(802),
        execution_id: ExecutionId::from_u128(803),
        session_id: SessionId::from_u128(804),
        simulation_clock_id: ClockId::new(805).expect("unused simulation identity"),
        lease_heartbeat_at: at,
        lease_checked_at: at,
    };
    let prepared = crate::motion_support::prepare_live_device(origin, clock).expect("live device");
    let descriptor = super::super::descriptor().expect("pinned descriptor");
    let MotionStart::Active(mut active) = ActiveMotion::start_live_prepared(
        config,
        new_event_storage(),
        prepared,
        origin,
        &descriptor,
        client,
    )
    .expect("host admission") else {
        panic!("fresh invocation should be admitted");
    };
    active.take_pending_events().expect("bounded initial batch");
    active
}

fn run(
    active: ActiveMotion,
    client: &mut InferenceClient,
    cancel: bool,
) -> (Vec<ExecutionEvent>, ReplayPhase) {
    run_with_period(active, client, cancel, Duration::from_millis(20))
}

fn run_with_period(
    mut active: ActiveMotion,
    client: &mut InferenceClient,
    cancel: bool,
    period: Duration,
) -> (Vec<ExecutionEvent>, ReplayPhase) {
    // This is host pacing in the test harness, not an inference wait. The
    // production cycle must return even when the model endpoint never responds.
    for step in 0..150 {
        thread::sleep(period);
        let interruption = (cancel && step == 1).then_some(MotionInterruption::Cancellation(
            CancellationReason::Shutdown,
        ));
        let (advance, next) = active
            .advance_live(interruption, client)
            .expect("one bounded host phase");
        let (events, phase) = match advance {
            MotionAdvance::Running(delta) => {
                assert!(delta.event_count <= crate::motion::MAX_EVENT_DELTA);
                active = next.expect("active owner retained");
                continue;
            }
            MotionAdvance::Completed { outcome, .. } => {
                assert!(next.is_none());
                assert!(outcome.receipt.observation().velocity().is_stationary());
                (outcome.events, ReplayPhase::Completed)
            }
            MotionAdvance::Terminated { outcome, .. } => {
                assert!(next.is_none());
                (outcome.events, ReplayPhase::Terminal)
            }
        };
        let events: Vec<_> = events.iter().flatten().copied().collect();
        let replay = CausalReplay::replay(ExecutionId::from_u128(803), &events, None)
            .expect("strict causal replay of actual executable events");
        assert_eq!(replay.phase(), phase);
        return (events, phase);
    }
    panic!("bounded qualification did not terminate");
}

#[test]
fn executable_host_owner_completes_without_waiting_for_missing_model_result() {
    let (mut client, mut worker) = single_flight();
    let active = start(Instant::now(), &mut client, 0.02);
    assert!(worker.try_receive().expect("single flight").is_some());
    let (events, phase) = run(active, &mut client, false);
    assert_eq!(phase, ReplayPhase::Completed);
    assert!(
        events
            .iter()
            .any(|event| event.kind() == ExecutionEventKind::ModelInferenceRequested)
    );
    assert!(
        !events
            .iter()
            .any(|event| event.kind() == ExecutionEventKind::ModelPolicySelected)
    );
}

#[test]
fn executable_host_owner_records_controlled_cancellation_with_model_still_running() {
    let (mut client, mut worker) = single_flight();
    let active = start(Instant::now(), &mut client, 0.25);
    assert!(worker.try_receive().expect("single flight").is_some());
    let (events, phase) = run(active, &mut client, true);
    assert_eq!(phase, ReplayPhase::Terminal);
    assert!(
        events
            .iter()
            .any(|event| event.kind() == ExecutionEventKind::Dispatched)
    );
    assert!(
        !events
            .iter()
            .any(|event| event.kind() == ExecutionEventKind::ModelPolicySelected)
    );
}

#[test]
fn executable_host_owner_stops_when_model_endpoint_disappears() {
    let (mut client, worker) = single_flight();
    let active = start(Instant::now(), &mut client, 0.25);
    drop(worker);
    let (events, phase) = run(active, &mut client, false);
    assert_eq!(phase, ReplayPhase::Terminal);
    assert!(
        !events
            .iter()
            .any(|event| event.kind() == ExecutionEventKind::ModelPolicySelected)
    );
}

#[test]
fn executable_host_owner_preserves_stop_after_repeated_recording_pressure() {
    let (mut client, _worker) = single_flight();
    let mut active = start(Instant::now(), &mut client, 1.0);
    for _ in 0..2 {
        let (progress, next) = active
            .advance_live(Some(MotionInterruption::RecordingDegraded), &mut client)
            .expect("bounded pressure handling");
        assert!(matches!(progress, MotionAdvance::Running(_)));
        active = next.expect("original Stop recovery");
    }
    let (events, phase) = run(active, &mut client, false);
    assert_eq!(phase, ReplayPhase::Terminal);
    for kind in [
        ExecutionEventKind::RecordingDegraded,
        ExecutionEventKind::FallbackStarted,
    ] {
        assert_eq!(
            events.iter().filter(|event| event.kind() == kind).count(),
            1,
            "delayed pressure cannot replace the original Stop"
        );
    }
}

#[test]
fn executable_host_owner_preserves_terminal_recording_reserve() {
    let (mut client, _worker) = single_flight();
    let active = start(Instant::now(), &mut client, 1.0);
    // Exercise capacity well before the independent two-second deadline.
    let (events, phase) = run_with_period(active, &mut client, false, Duration::from_millis(1));
    assert_eq!(phase, ReplayPhase::Terminal);
    assert!(
        events.len() > 220,
        "exercise retained capacity, not early cancellation"
    );
    assert!(events.len() < crate::motion::EVENT_CAPACITY);
    assert!(
        events
            .iter()
            .any(|event| event.kind() == ExecutionEventKind::RecordingDegraded)
    );
    assert_eq!(
        events.last().expect("terminal evidence").kind(),
        ExecutionEventKind::Terminal
    );
}

#[test]
fn executable_host_owner_stops_on_manager_error_without_fabricating_model_output() {
    let (mut client, mut worker) = single_flight();
    let active = start(Instant::now(), &mut client, 0.25);
    assert!(worker.try_receive().expect("request").is_some());
    worker
        .respond(&Err(ModelDeploymentManagerError::NoActiveRevision))
        .expect("manager failure");
    let (events, phase) = run(active, &mut client, false);
    assert_eq!(phase, ReplayPhase::Terminal);
    assert!(
        events
            .iter()
            .any(|event| event.kind() == ExecutionEventKind::CancellationRequested)
    );
    assert!(
        !events
            .iter()
            .any(|event| event.kind() == ExecutionEventKind::ModelInferenceCompleted)
    );
}

#[test]
fn executable_host_owner_retires_late_flight_before_submitting_a_new_identity() {
    let origin = Instant::now();
    let (mut client, mut worker) = single_flight();
    let mut active = start(origin, &mut client, 0.25);
    let first = worker
        .try_receive()
        .expect("first request")
        .expect("one request");
    // No result at the selection boundary: this invocation must use the rule.
    let (_, next) = active
        .advance_live(None, &mut client)
        .expect("local abandonment");
    active = next.expect("still moving");
    let late = MotionModelReceipt::new(
        first,
        kinetra_core::ModelInferenceOutcome::Cancelled {
            cancelled_at: crate::app::control_timestamp(
                origin,
                ClockId::new(CLOCK).expect("clock"),
            ),
        },
    );
    worker.respond(&Ok(late)).expect("late paired result");
    let mut replacement = None;
    for _ in 0..20 {
        thread::sleep(Duration::from_millis(20));
        let (_, next) = active
            .advance_live(None, &mut client)
            .expect("bounded phase");
        active = next.expect("not yet at target");
        if let Some(input) = worker.try_receive().expect("retired prior flight") {
            replacement = Some(input);
            break;
        }
    }
    let replacement = replacement.expect("new cadence admitted after late retirement");
    assert_ne!(replacement.inference_id(), first.inference_id());
    assert!(replacement.requested_at().as_nanos() > first.requested_at().as_nanos());
    let (events, phase) = run(active, &mut client, true);
    assert_eq!(phase, ReplayPhase::Terminal);
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind() == ExecutionEventKind::ModelInferenceRequested)
            .count(),
        2
    );
    assert!(
        !events
            .iter()
            .any(|event| event.kind() == ExecutionEventKind::ModelPolicySelected)
    );
}

#[test]
fn executable_host_owner_selects_native_model_and_joins_durable_deployment() {
    let Some(config) = super::live_tests::configuration() else {
        return;
    };
    let origin = Instant::now();
    let clock = ClockId::new(CLOCK).expect("clock");
    let generation = RuntimeGenerationId::new(806).expect("generation");
    let mut task = ModelTask::start(&config, generation, origin, clock).expect("native startup");
    let mut client = task.take_client().expect("unique control endpoint");
    let active = start(origin, &mut client, 0.25);
    let (events, phase) = run(active, &mut client, false);
    drop(client);
    task.finish().expect("native cleanup after control exit");
    let recording = kinetra_protocol::DeploymentStreamRecovery::<4>::read_from(
        &mut std::fs::File::open(&config.recording).expect("native recording"),
    )
    .expect("deployment history");
    assert_eq!(
        recording.status(),
        kinetra_protocol::DeploymentStreamStatus::Complete
    );
    assert_eq!(recording.generation(), generation);
    assert_eq!(phase, ReplayPhase::Completed);
    let replay = CausalReplay::replay_with_deployment_history(
        ExecutionId::from_u128(803),
        &events,
        None,
        crate::motion::EPISODE,
        recording.history(),
        2,
    )
    .expect("real model selections join committed native deployment");
    assert!(replay.selections_validated() > 0);
    assert!(
        events
            .iter()
            .any(|event| event.kind() == ExecutionEventKind::CommandAllowed)
    );
}
