use std::{
    env,
    error::Error,
    fmt, io,
    num::NonZeroU128,
    path::PathBuf,
    sync::mpsc,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use kinetra_core::{
    CancellationReason, ClockDomain, ClockId, ClockKind, ExecutionEventKind, ExecutionId,
    InvocationId, RuntimeGenerationId, RuntimeId, SessionId, Timestamp,
};
use kinetra_platform::process::{
    LaneCapacity, LaneConsumer, LaneProducer, LanePushError, OsIdentitySource,
    WorkerEndpointConfig, WorkerEndpointError, bounded_lane, run_worker_endpoint,
};
use kinetra_protocol::{FrameIoError, HandshakeManifest, ManifestError, wire};

use crate::evidence_window::{EvidencePressure, EvidenceWindow, worker_evidence_budget};
use crate::transport::{
    CriticalCommand, EgressChannels, EgressResponse, EvidenceCompletion, EvidenceDelta,
    EvidenceEnvelope, EvidenceStatus, EvidenceStatusFailureSignal, InvocationRequest,
    LeaseHeartbeat, ingress_loop, spawn_egress,
};

#[cfg(not(feature = "mujoco-worker-shared"))]
#[path = "model_bootstrap.rs"]
mod model_bootstrap;

#[cfg(not(feature = "mujoco-worker-shared"))]
pub(crate) use model_bootstrap::InferenceClient;

#[path = "control_schedule.rs"]
mod control_schedule;

const ROLE: &str = crate::WORKER_ROLE;
const INVOCATION_BUDGET: u16 = 1;
const EVENT_CAPACITY: u16 = 64;
pub(crate) const COMPILED_EVIDENCE_MAX: usize = 64;
const CONTROL_PERIOD: Duration = Duration::from_millis(1);
const CRITICAL_COMMAND_BUDGET: usize = 2;
const WORKER_HEARTBEAT_CYCLES: u64 = 4;

#[expect(
    clippy::too_many_lines,
    reason = "startup endpoint transfer and ordered control/egress/native cleanup stay visible"
)]
pub(crate) fn run() -> Result<(), AppError> {
    let arguments = Arguments::parse(env::args().skip(1))?;
    let manifest = HandshakeManifest::new(
        ROLE,
        env!("CARGO_PKG_VERSION"),
        INVOCATION_BUDGET,
        arguments.event_capacity(),
        usize::from(arguments.event_capacity()),
    )?;
    let configuration_digest = manifest.digest();
    let capability_snapshot = crate::motion::capability_snapshot()?;
    let capability_digest = capability_snapshot.digest();
    let mut identities = OsIdentitySource;
    let endpoint = arguments.endpoint(configuration_digest, capability_digest);
    let (mut ingress_stream, mut reader, writer, clock_ids, session_id) =
        run_worker_endpoint(&endpoint, &mut identities)?;
    let egress_stream = ingress_stream.try_clone().map_err(AppError::Transport)?;
    let control_origin = Instant::now();

    #[cfg(not(feature = "mujoco-worker-shared"))]
    let mut model = arguments
        .model
        .as_ref()
        .map(|configuration| {
            model_bootstrap::ModelTask::start(
                configuration,
                arguments.generation_id,
                control_origin,
                clock_ids.control,
            )
        })
        .transpose()
        .map_err(AppError::Model)?;

    let session_result = (|| {
        let (mut critical_tx, critical_rx) =
            bounded_lane(LaneCapacity::new(CRITICAL_COMMAND_BUDGET)?);
        let (mut lease_tx, lease_rx) = bounded_lane(LaneCapacity::new(4)?);
        let (mut invocation_tx, invocation_rx) = bounded_lane(LaneCapacity::new(1)?);
        let (mut discovery_tx, discovery_rx) = bounded_lane(LaneCapacity::new(1)?);
        let (mut evidence_credit_tx, evidence_credit_rx) =
            bounded_lane(LaneCapacity::new(COMPILED_EVIDENCE_MAX)?);
        let (response_tx, response_rx) = bounded_lane(LaneCapacity::new(4)?);
        let (evidence_tx, evidence_rx) = bounded_lane(LaneCapacity::new(COMPILED_EVIDENCE_MAX)?);
        let (evidence_status_tx, evidence_status_rx) =
            bounded_lane(LaneCapacity::new(COMPILED_EVIDENCE_MAX)?);
        let (protocol_state_tx, mut protocol_state_rx) = bounded_lane(LaneCapacity::new(2)?);
        let evidence_status_failure = EvidenceStatusFailureSignal::new();
        let egress = spawn_egress(
            egress_stream,
            writer,
            EgressChannels {
                discovery_rx,
                response_rx,
                evidence_rx,
                evidence_credit_rx,
                evidence_status_tx,
                protocol_state_tx,
                evidence_status_failure: evidence_status_failure.clone(),
                capability_digest,
                capability_snapshot: Some(capability_snapshot),
            },
        )?;
        let control = spawn_control(
            critical_rx,
            lease_rx,
            invocation_rx,
            evidence_status_rx,
            response_tx,
            evidence_tx,
            clock_ids.simulation,
            clock_ids.control,
            session_id,
            control_origin,
            evidence_status_failure,
            #[cfg(not(feature = "mujoco-worker-shared"))]
            model
                .as_mut()
                .map(model_bootstrap::ModelTask::take_client)
                .transpose()
                .map_err(AppError::Model)?,
            #[cfg(not(feature = "mujoco-worker-shared"))]
            arguments.host_model,
        )?;
        let result = ingress_loop(
            &mut ingress_stream,
            &mut reader,
            &mut critical_tx,
            &mut lease_tx,
            &mut discovery_tx,
            &mut invocation_tx,
            &mut evidence_credit_tx,
            &mut protocol_state_rx,
            session_id,
            clock_ids.control,
            control_origin,
        );
        drop(critical_tx);
        drop(lease_tx);
        drop(discovery_tx);
        drop(invocation_tx);
        drop(evidence_credit_tx);
        let control_result = join_worker_thread(control, AppError::ControlPanicked)?;
        let egress_result = join_worker_thread(egress, AppError::EgressPanicked)?;
        result.and(control_result).and(egress_result)
    })();
    #[cfg(not(feature = "mujoco-worker-shared"))]
    return finish_model_session(session_result, model);
    #[cfg(feature = "mujoco-worker-shared")]
    session_result
}

#[cfg(not(feature = "mujoco-worker-shared"))]
fn finish_model_session(
    session_result: Result<(), AppError>,
    model: Option<model_bootstrap::ModelTask>,
) -> Result<(), AppError> {
    let Some(model) = model else {
        return session_result;
    };
    match (session_result, model.finish().map_err(AppError::Model)) {
        (Err(primary), Err(cleanup)) => Err(AppError::Cleanup {
            primary: Box::new(primary),
            cleanup: Box::new(cleanup),
        }),
        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
        (Ok(()), Ok(())) => Ok(()),
    }
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "the control owner receives each independent SPSC lane explicitly"
)]
fn spawn_control(
    mut critical_rx: LaneConsumer<CriticalCommand>,
    mut lease_rx: LaneConsumer<LeaseHeartbeat>,
    mut invocation_rx: LaneConsumer<InvocationRequest>,
    mut evidence_status_rx: LaneConsumer<EvidenceStatus>,
    mut response_tx: LaneProducer<EgressResponse>,
    mut evidence_tx: LaneProducer<EvidenceEnvelope>,
    simulation_clock_id: ClockId,
    control_clock_id: ClockId,
    session_id: SessionId,
    control_origin: Instant,
    evidence_status_failure: EvidenceStatusFailureSignal,
    #[cfg(not(feature = "mujoco-worker-shared"))] mut model_client: Option<
        model_bootstrap::InferenceClient,
    >,
    #[cfg(not(feature = "mujoco-worker-shared"))] host_model: bool,
) -> Result<JoinHandle<Result<(), AppError>>, AppError> {
    let (startup_tx, startup_rx) = mpsc::sync_channel(1);
    let worker = thread::Builder::new()
        .name("kinetra-motion-control".into())
        .spawn(move || {
            #[cfg(not(feature = "mujoco-worker-shared"))]
            let preparation = if host_model {
                crate::motion_support::prepare_live_device(control_origin, control_clock_id)
            } else {
                crate::motion_support::prepare_device(simulation_clock_id)
            };
            #[cfg(feature = "mujoco-worker-shared")]
            let preparation = crate::motion_support::prepare_device(simulation_clock_id);
            let prepared_device = match preparation {
                Ok(prepared) => prepared,
                Err(error) => {
                    let _ = startup_tx.send(Err(error));
                    return Ok(());
                }
            };
            let mut state = ControlState::new()?;
            #[cfg(not(feature = "mujoco-worker-shared"))]
            if host_model {
                state.evidence_window = EvidenceWindow::new(
                    crate::evidence_window::EvidenceCapacityBudget::new(
                        COMPILED_EVIDENCE_MAX,
                        crate::motion::MAX_EVENT_DELTA,
                        crate::evidence_window::MAXIMUM_CONTROLLED_STOP_TERMINAL_EVENT_BURST,
                    )
                    .map_err(|_| AppError::Evidence)?,
                );
            }
            let period = CONTROL_PERIOD;
            #[cfg(not(feature = "mujoco-worker-shared"))]
            let period = if host_model {
                Duration::from_millis(20)
            } else {
                period
            };
            let mut schedule = control_schedule::ControlSchedule::new(Instant::now(), period)
                .map_err(AppError::ControlSchedule)?;
            let mut identities = GenerationIdentityAllocator::new(
                NonZeroU128::new(1).expect("first generation-local identity is non-zero"),
            );
            let mut budget = INVOCATION_BUDGET;
            let mut completed_control_cycles = 0_u64;
            let mut event_storage = Some(crate::motion::new_event_storage());
            #[cfg(not(feature = "mujoco-worker-shared"))]
            let mut gripper_event_storage = Some(crate::motion::new_event_storage_with_capacity::<
                { crate::gripper::EVENT_CAPACITY },
            >());
            let mut prepared_device = Some(prepared_device);
            // Readiness covers fixed storage and schedule preparation as well
            // as the device; no invocation can precede these startup steps.
            startup_tx.send(Ok(())).map_err(|_| AppError::MotionState)?;
            loop {
                if evidence_status_failure.take_publication_failure() {
                    mark_evidence_status_failure(&mut state);
                }
                let mut emitted_initial_this_cycle = false;
                // A bounded queue can still be replenished concurrently. Limit
                // work, not just storage, before servicing watchdogs and motion.
                for _ in 0..CRITICAL_COMMAND_BUDGET {
                    let Some(command) = critical_rx.pop() else {
                        break;
                    };
                    match command {
                        CriticalCommand::Shutdown { correlation } => {
                            if has_active_execution(&state) {
                                state.cancellation = Some(CancellationReason::Shutdown);
                                state.drain_correlation = Some(correlation);
                            } else if state.evidence_window.outstanding_events() != 0 {
                                state.terminal_evidence_pending = true;
                                state.terminal_drain =
                                    Some((correlation, wire::DrainReason::Requested));
                            } else {
                                response_tx.push(EgressResponse::Draining {
                                    correlation,
                                    reason: wire::DrainReason::Requested,
                                })?;
                                return Ok(());
                            }
                        }
                        CriticalCommand::Cancel { invocation_id } => {
                            if state.settled_invocation_id == Some(invocation_id) {
                                // The exact invocation already has immutable terminal evidence.
                            } else if state.active_invocation_id != Some(invocation_id) {
                                return Err(AppError::ProtocolState);
                            } else {
                                state.cancellation = Some(CancellationReason::CallerRequested);
                            }
                        }
                    }
                }
                let ingress_abandoned = critical_rx.is_abandoned()
                    || lease_rx.is_abandoned()
                    || invocation_rx.is_abandoned();
                if ingress_abandoned || evidence_status_rx.is_abandoned() {
                    if has_active_execution(&state) {
                        mark_parent_lost(&mut state);
                    } else {
                        return Ok(());
                    }
                }
                if let Some(status) = evidence_status_rx.pop() {
                    if handle_evidence_status(status, &mut state, &mut response_tx)? {
                        return Ok(());
                    }
                }
                if let Some(heartbeat) = lease_rx.pop() {
                    if heartbeat.session_id != session_id
                        || state.last_heartbeat_at.is_some_and(|previous| {
                            heartbeat
                                .received_at
                                .checked_duration_since(previous)
                                .is_err()
                        })
                    {
                        return Err(AppError::ProtocolState);
                    }
                    state.last_heartbeat_at = Some(heartbeat.received_at);
                    // Once cancellation has been dispatched, the execution is
                    // irrevocably stopping. Consume later lease responses so
                    // the bounded ingress lane remains live, but do not insert
                    // renewal evidence into the already-timed fallback path.
                    if !state.cancellation_dispatched {
                        if state.invocation_visible && !state.initial_evidence_emitted {
                            emit_initial_evidence(&mut state, &mut evidence_tx)?;
                            emitted_initial_this_cycle = true;
                        }
                        if state.active_motion.is_some() {
                            let delta = state
                                .active_motion
                                .as_mut()
                                .ok_or(AppError::MotionState)?
                                .heartbeat(heartbeat.session_id, heartbeat.received_at)?;
                            if let Some(delta) = delta {
                                emit_evidence(
                                    &mut state,
                                    &mut evidence_tx,
                                    EvidenceDelta::Motion(delta),
                                    None,
                                )?;
                            }
                        }
                        #[cfg(not(feature = "mujoco-worker-shared"))]
                        if state.active_gripper.is_some() {
                            let delta = state
                                .active_gripper
                                .as_mut()
                                .ok_or(AppError::GripperState)?
                                .heartbeat(heartbeat.session_id, heartbeat.received_at)?;
                            emit_evidence(
                                &mut state,
                                &mut evidence_tx,
                                EvidenceDelta::Gripper(delta),
                                None,
                            )?;
                        }
                    }
                }
                if has_active_execution(&state)
                    && (state.invocation_visible
                        || state.cancellation.is_some()
                        || state.cancellation_dispatched
                        || state.recording_degraded)
                {
                    if state.invocation_visible && !state.initial_evidence_emitted {
                        emit_initial_evidence(&mut state, &mut evidence_tx)?;
                    } else if !emitted_initial_this_cycle {
                        if state.active_motion.is_some() {
                            advance_active_motion(
                                &mut state,
                                &mut evidence_tx,
                                control_timestamp(control_origin, control_clock_id),
                                #[cfg(not(feature = "mujoco-worker-shared"))]
                                model_client.as_mut(),
                            )?;
                        }
                        #[cfg(not(feature = "mujoco-worker-shared"))]
                        if state.active_gripper.is_some() {
                            advance_active_gripper(&mut state, &mut evidence_tx)?;
                        }
                        completed_control_cycles = completed_control_cycles
                            .checked_add(1)
                            .ok_or(AppError::IdentityExhausted)?;
                        crate::qualification::after_control_cycle(completed_control_cycles);
                        if completed_control_cycles % WORKER_HEARTBEAT_CYCLES == 0
                            && has_active_execution(&state)
                            && response_tx
                                .push(EgressResponse::Heartbeat {
                                    correlation: state
                                        .active_correlation
                                        .ok_or(AppError::MotionState)?,
                                    completed_control_cycles,
                                })
                                .is_err()
                        {
                            mark_parent_lost(&mut state);
                        }
                    }
                } else if budget > 0 {
                    if let Some(request) = invocation_rx.pop() {
                        let (invocation_id, execution_id) = identities.reserve_pair()?;
                        match request {
                            InvocationRequest::Move(request) => {
                                let active = start_motion(
                                    crate::motion::ActiveMotionConfig {
                                        target: request.target,
                                        max_duration_nanos: request.max_duration_nanos,
                                        invocation_id,
                                        execution_id,
                                        session_id,
                                        simulation_clock_id,
                                        lease_heartbeat_at: request.received_at,
                                        lease_checked_at: control_timestamp(
                                            control_origin,
                                            control_clock_id,
                                        ),
                                    },
                                    event_storage.take().ok_or(AppError::Evidence)?,
                                    prepared_device.take().ok_or(AppError::MotionState)?,
                                    #[cfg(not(feature = "mujoco-worker-shared"))]
                                    (host_model, control_origin, model_client.as_mut()),
                                )?;
                                response_tx.push(EgressResponse::Accepted {
                                    correlation: request.correlation,
                                    invocation_id,
                                    execution_id,
                                })?;
                                match active {
                                    crate::motion::MotionStart::Active(active) => {
                                        state.active_motion = Some(active);
                                    }
                                    crate::motion::MotionStart::Terminated(outcome) => {
                                        state.admission_terminal = Some(outcome);
                                    }
                                }
                                state.active_invocation_id = Some(invocation_id);
                                state.active_execution_id = Some(execution_id);
                                state.active_correlation = Some(request.correlation);
                                budget -= 1;
                            }
                            #[cfg(not(feature = "mujoco-worker-shared"))]
                            InvocationRequest::Gripper(request) => {
                                let active = crate::gripper::ActiveGripper::start(
                                    crate::gripper::ActiveGripperConfig {
                                        invocation: request.invocation,
                                        invocation_id,
                                        execution_id,
                                        session_id,
                                        simulation_clock_id,
                                        lease_heartbeat_at: request.received_at,
                                        lease_checked_at: control_timestamp(
                                            control_origin,
                                            control_clock_id,
                                        ),
                                    },
                                    gripper_event_storage.take().ok_or(AppError::Evidence)?,
                                )?;
                                response_tx.push(EgressResponse::Accepted {
                                    correlation: request.correlation,
                                    invocation_id,
                                    execution_id,
                                })?;
                                state.active_gripper = Some(active);
                                state.active_invocation_id = Some(invocation_id);
                                state.active_execution_id = Some(execution_id);
                                state.active_correlation = Some(request.correlation);
                                budget -= 1;
                            }
                            #[cfg(feature = "mujoco-worker-shared")]
                            InvocationRequest::Gripper(_) => return Err(AppError::Unsupported),
                        }
                    }
                }
                let now = Instant::now();
                let next_tick = schedule.complete(now).map_err(AppError::ControlSchedule)?;
                thread::sleep(next_tick.saturating_duration_since(Instant::now()));
            }
        })
        .map_err(AppError::ControlThread)?;
    match startup_rx.recv().map_err(|_| AppError::MotionState)? {
        Ok(()) => Ok(worker),
        Err(error) => {
            let _ = worker.join();
            Err(AppError::Motion(error))
        }
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "orthogonal fail-closed latches retain invocation, cancellation, loss, and egress state"
)]
struct ControlState {
    active_motion: Option<crate::motion::ActiveMotion>,
    admission_terminal: Option<crate::motion::MotionTerminalOutcome>,
    #[cfg(not(feature = "mujoco-worker-shared"))]
    active_gripper: Option<crate::gripper::ActiveGripper>,
    active_invocation_id: Option<InvocationId>,
    settled_invocation_id: Option<InvocationId>,
    active_execution_id: Option<ExecutionId>,
    active_correlation: Option<kinetra_core::CorrelationId>,
    invocation_visible: bool,
    cancellation: Option<CancellationReason>,
    cancellation_dispatched: bool,
    recording_degraded: bool,
    evidence_pressure_terminal: bool,
    drain_correlation: Option<kinetra_core::CorrelationId>,
    parent_lost: bool,
    terminal_evidence_pending: bool,
    terminal_drain: Option<(kinetra_core::CorrelationId, wire::DrainReason)>,
    last_heartbeat_at: Option<Timestamp>,
    initial_evidence_emitted: bool,
    evidence_window: EvidenceWindow<COMPILED_EVIDENCE_MAX>,
}

struct GenerationIdentityAllocator {
    next: Option<NonZeroU128>,
}

impl GenerationIdentityAllocator {
    const fn new(first: NonZeroU128) -> Self {
        Self { next: Some(first) }
    }

    fn reserve_pair(&mut self) -> Result<(InvocationId, ExecutionId), AppError> {
        let invocation = self.next.take().ok_or(AppError::IdentityExhausted)?;
        let execution = invocation
            .get()
            .checked_add(1)
            .and_then(NonZeroU128::new)
            .ok_or(AppError::IdentityExhausted)?;
        self.next = execution.get().checked_add(1).and_then(NonZeroU128::new);
        Ok((
            InvocationId::from_u128(invocation.get()),
            ExecutionId::from_u128(execution.get()),
        ))
    }
}

impl ControlState {
    fn new() -> Result<Self, AppError> {
        Ok(Self {
            active_motion: None,
            admission_terminal: None,
            #[cfg(not(feature = "mujoco-worker-shared"))]
            active_gripper: None,
            active_invocation_id: None,
            settled_invocation_id: None,
            active_execution_id: None,
            active_correlation: None,
            invocation_visible: false,
            cancellation: None,
            cancellation_dispatched: false,
            recording_degraded: false,
            evidence_pressure_terminal: false,
            drain_correlation: None,
            parent_lost: false,
            terminal_evidence_pending: false,
            terminal_drain: None,
            last_heartbeat_at: None,
            initial_evidence_emitted: false,
            evidence_window: EvidenceWindow::new(
                worker_evidence_budget(COMPILED_EVIDENCE_MAX).map_err(|_| AppError::Evidence)?,
            ),
        })
    }
}

fn mark_parent_lost(state: &mut ControlState) {
    // Admission already terminated without creating a device. There is no
    // active motion to stop and no connected parent to receive its evidence.
    state.admission_terminal = None;
    state.parent_lost = true;
    if !state.cancellation_dispatched && !state.recording_degraded {
        state
            .cancellation
            .get_or_insert(CancellationReason::SessionEnded);
    }
}

fn has_active_execution(state: &ControlState) -> bool {
    let gripper_active = {
        #[cfg(not(feature = "mujoco-worker-shared"))]
        {
            state.active_gripper.is_some()
        }
        #[cfg(feature = "mujoco-worker-shared")]
        {
            false
        }
    };
    state.active_motion.is_some() || state.admission_terminal.is_some() || gripper_active
}

fn mark_evidence_status_failure(state: &mut ControlState) {
    state.parent_lost = true;
    state.recording_degraded = true;
}

fn handle_evidence_status(
    status: EvidenceStatus,
    state: &mut ControlState,
    response_tx: &mut LaneProducer<EgressResponse>,
) -> Result<bool, AppError> {
    match status {
        EvidenceStatus::ControlSettled { .. } => return Err(AppError::ProtocolState),
        EvidenceStatus::InvocationAccepted { invocation_id } => {
            if state.active_invocation_id != Some(invocation_id) {
                return Err(AppError::ProtocolState);
            }
            state.invocation_visible = true;
        }
        EvidenceStatus::Retained {
            episode_id,
            contiguous_sequence,
            outstanding_events,
        } => {
            state
                .evidence_window
                .acknowledge(episode_id, contiguous_sequence)
                .map_err(|_| AppError::Evidence)?;
            if state.evidence_window.outstanding_events() < outstanding_events {
                return Err(AppError::Evidence);
            }
            if state.terminal_evidence_pending && state.evidence_window.outstanding_events() == 0 {
                let (correlation, reason) =
                    state.terminal_drain.take().ok_or(AppError::MotionState)?;
                response_tx.push(EgressResponse::Draining {
                    correlation,
                    reason,
                })?;
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn emit_initial_evidence(
    state: &mut ControlState,
    evidence_tx: &mut LaneProducer<EvidenceEnvelope>,
) -> Result<(), AppError> {
    if !state.invocation_visible || state.initial_evidence_emitted {
        return Err(AppError::ProtocolState);
    }
    if let Some(outcome) = state.admission_terminal.take() {
        let delta = outcome.admission_delta()?;
        state.initial_evidence_emitted = true;
        return handle_motion_progress(
            state,
            evidence_tx,
            crate::motion::MotionAdvance::Terminated { delta, outcome },
            None,
        );
    }
    if state.active_motion.is_some() {
        let delta = state
            .active_motion
            .as_mut()
            .ok_or(AppError::MotionState)?
            .take_pending_events()?;
        emit_evidence(state, evidence_tx, EvidenceDelta::Motion(delta), None)?;
    }
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if state.active_gripper.is_some() {
        let delta = state
            .active_gripper
            .as_mut()
            .ok_or(AppError::GripperState)?
            .take_pending_events()?;
        emit_evidence(state, evidence_tx, EvidenceDelta::Gripper(delta), None)?;
    }
    state.initial_evidence_emitted = true;
    Ok(())
}

fn start_motion(
    config: crate::motion::ActiveMotionConfig,
    events: Box<[Option<kinetra_core::ExecutionEvent>; crate::motion::EVENT_CAPACITY]>,
    prepared: crate::motion_support::PreparedDevice,
    #[cfg(not(feature = "mujoco-worker-shared"))] live: (
        bool,
        Instant,
        Option<&mut InferenceClient>,
    ),
) -> Result<crate::motion::MotionStart, AppError> {
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if live.0 {
        return crate::motion::ActiveMotion::start_live_prepared(
            config,
            events,
            prepared,
            live.1,
            &model_bootstrap::descriptor().map_err(AppError::Model)?,
            live.2.ok_or(AppError::MotionState)?,
        )
        .map_err(AppError::Motion);
    }
    crate::motion::ActiveMotion::start_prepared(config, events, prepared).map_err(AppError::Motion)
}

fn advance_active_motion(
    state: &mut ControlState,
    evidence_tx: &mut LaneProducer<EvidenceEnvelope>,
    watchdog_checked_at: Timestamp,
    #[cfg(not(feature = "mujoco-worker-shared"))] model_client: Option<&mut InferenceClient>,
) -> Result<(), AppError> {
    let active = state.active_motion.take().ok_or(AppError::MotionState)?;
    let requested_cancellation = state.cancellation.take();
    state.cancellation_dispatched |= requested_cancellation.is_some();
    let interruption = match requested_cancellation {
        Some(reason) => Some(crate::motion::MotionInterruption::Cancellation(reason)),
        None if state.recording_degraded => {
            state.recording_degraded = false;
            Some(crate::motion::MotionInterruption::RecordingDegraded)
        }
        None => None,
    };
    #[cfg(not(feature = "mujoco-worker-shared"))]
    let (progress, next) = if active.is_live() {
        active.advance_live(interruption, model_client.ok_or(AppError::MotionState)?)?
    } else {
        active.advance(interruption, watchdog_checked_at)?
    };
    #[cfg(feature = "mujoco-worker-shared")]
    let (progress, next) = active.advance(interruption, watchdog_checked_at)?;
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if next
        .as_ref()
        .is_some_and(crate::motion::ActiveMotion::live_stopping)
    {
        state.cancellation_dispatched = true;
    }
    handle_motion_progress(state, evidence_tx, progress, next)
}

fn handle_motion_progress(
    state: &mut ControlState,
    evidence_tx: &mut LaneProducer<EvidenceEnvelope>,
    progress: crate::motion::MotionAdvance,
    next: Option<crate::motion::ActiveMotion>,
) -> Result<(), AppError> {
    match progress {
        crate::motion::MotionAdvance::Running(delta) => {
            emit_evidence(state, evidence_tx, EvidenceDelta::Motion(delta), None)?;
            state.active_motion = Some(next.ok_or(AppError::MotionState)?);
        }
        crate::motion::MotionAdvance::Completed { delta, outcome } => {
            if outcome.event_count == 0
                || outcome.event_count > crate::motion::EVENT_CAPACITY
                || outcome.events[outcome.event_count - 1]
                    .as_ref()
                    .is_none_or(|event| event.kind() != ExecutionEventKind::VerificationCompleted)
            {
                return Err(AppError::Evidence);
            }
            let receipt = outcome.retained_receipt()?;
            emit_evidence(
                state,
                evidence_tx,
                EvidenceDelta::Motion(delta),
                Some(EvidenceCompletion::VerifiedMotion(receipt)),
            )?;
            let invocation_id = state
                .active_invocation_id
                .take()
                .ok_or(AppError::MotionState)?;
            let correlation = state
                .active_correlation
                .take()
                .ok_or(AppError::MotionState)?;
            state.active_execution_id = None;
            state.terminal_evidence_pending = true;
            state.terminal_drain = Some((correlation, wire::DrainReason::BudgetExhausted));
            state.settled_invocation_id = Some(invocation_id);
            state.invocation_visible = false;
        }
        crate::motion::MotionAdvance::Terminated { delta, outcome } => {
            let execution_id = state.active_execution_id.ok_or(AppError::MotionState)?;
            let invocation_id = state.active_invocation_id.ok_or(AppError::MotionState)?;
            validate_terminal_outcome(&outcome, execution_id)?;
            if state.parent_lost {
                return Ok(());
            }
            emit_evidence(
                state,
                evidence_tx,
                EvidenceDelta::Motion(delta),
                Some(EvidenceCompletion::Terminal(outcome.receipt)),
            )?;
            state.active_execution_id = None;
            let correlation = state
                .active_correlation
                .take()
                .ok_or(AppError::MotionState)?;
            state.terminal_evidence_pending = true;
            state.terminal_drain = Some(match state.drain_correlation.take() {
                Some(correlation) => (correlation, wire::DrainReason::Requested),
                None if state.evidence_pressure_terminal => {
                    (correlation, wire::DrainReason::EvidencePressure)
                }
                None => (correlation, wire::DrainReason::BudgetExhausted),
            });
            state.active_invocation_id = None;
            state.settled_invocation_id = Some(invocation_id);
            state.invocation_visible = false;
        }
    }
    Ok(())
}

#[cfg(not(feature = "mujoco-worker-shared"))]
fn advance_active_gripper(
    state: &mut ControlState,
    evidence_tx: &mut LaneProducer<EvidenceEnvelope>,
) -> Result<(), AppError> {
    let mut active = state.active_gripper.take().ok_or(AppError::GripperState)?;
    let requested_cancellation = state.cancellation.take();
    state.cancellation_dispatched |= requested_cancellation.is_some();
    match active.advance(requested_cancellation)? {
        crate::gripper::GripperAdvance::Running(delta) => {
            emit_evidence(state, evidence_tx, EvidenceDelta::Gripper(delta), None)?;
            state.active_gripper = Some(active);
        }
        crate::gripper::GripperAdvance::Completed { delta, outcome } => {
            if outcome.event_count == 0
                || outcome.event_count > crate::gripper::EVENT_CAPACITY
                || outcome.events[outcome.event_count - 1]
                    .as_ref()
                    .is_none_or(|event| event.kind() != ExecutionEventKind::VerificationCompleted)
            {
                return Err(AppError::Evidence);
            }
            emit_evidence(
                state,
                evidence_tx,
                EvidenceDelta::Gripper(delta),
                Some(EvidenceCompletion::VerifiedGripper(outcome.receipt)),
            )?;
            let invocation_id = state
                .active_invocation_id
                .take()
                .ok_or(AppError::GripperState)?;
            let correlation = state
                .active_correlation
                .take()
                .ok_or(AppError::GripperState)?;
            state.active_execution_id = None;
            state.terminal_evidence_pending = true;
            state.terminal_drain = Some((correlation, wire::DrainReason::BudgetExhausted));
            state.settled_invocation_id = Some(invocation_id);
            state.invocation_visible = false;
        }
        crate::gripper::GripperAdvance::Terminated { delta, outcome } => {
            let execution_id = state.active_execution_id.ok_or(AppError::GripperState)?;
            let invocation_id = state.active_invocation_id.ok_or(AppError::GripperState)?;
            if outcome.event_count == 0
                || outcome.event_count > crate::gripper::EVENT_CAPACITY
                || outcome.receipt.execution_id() != execution_id
                || outcome.events[outcome.event_count - 1]
                    .as_ref()
                    .is_none_or(|event| event.kind() != ExecutionEventKind::Terminal)
            {
                return Err(AppError::Evidence);
            }
            if state.parent_lost {
                return Ok(());
            }
            emit_evidence(
                state,
                evidence_tx,
                EvidenceDelta::Gripper(delta),
                Some(EvidenceCompletion::Terminal(outcome.receipt)),
            )?;
            state.active_execution_id = None;
            let correlation = state
                .active_correlation
                .take()
                .ok_or(AppError::GripperState)?;
            state.terminal_evidence_pending = true;
            state.terminal_drain = Some(match state.drain_correlation.take() {
                Some(correlation) => (correlation, wire::DrainReason::Requested),
                None if state.evidence_pressure_terminal => {
                    (correlation, wire::DrainReason::EvidencePressure)
                }
                None => (correlation, wire::DrainReason::BudgetExhausted),
            });
            state.active_invocation_id = None;
            state.settled_invocation_id = Some(invocation_id);
            state.invocation_visible = false;
        }
    }
    Ok(())
}

#[allow(clippy::large_types_passed_by_value)] // Move the delta into a preallocated SPSC slot.
fn emit_evidence(
    state: &mut ControlState,
    evidence_tx: &mut LaneProducer<EvidenceEnvelope>,
    delta: EvidenceDelta,
    completion: Option<EvidenceCompletion>,
) -> Result<(), AppError> {
    let first = match &delta {
        EvidenceDelta::Motion(value) => value.first(),
        #[cfg(not(feature = "mujoco-worker-shared"))]
        EvidenceDelta::Gripper(value) => value.first(),
    }
    .ok_or(AppError::Evidence)?;
    let execution_id = state.active_execution_id.ok_or(AppError::MotionState)?;
    let last = match &delta {
        EvidenceDelta::Motion(value) => value.last(),
        #[cfg(not(feature = "mujoco-worker-shared"))]
        EvidenceDelta::Gripper(value) => value.last(),
    };
    if first.execution_id() != execution_id
        || last.is_none_or(|event| event.execution_id() != execution_id)
    {
        return Err(AppError::Evidence);
    }
    let event_count = match &delta {
        EvidenceDelta::Motion(value) => value.event_count,
        #[cfg(not(feature = "mujoco-worker-shared"))]
        EvidenceDelta::Gripper(value) => value.event_count,
    };
    let pressure = state
        .evidence_window
        .record_sent_batch(first.episode_id(), first.sequence(), event_count)
        .map_err(|_| AppError::Evidence)?;
    if evidence_tx
        .push(EvidenceEnvelope {
            correlation: state.active_correlation.ok_or(AppError::MotionState)?,
            execution_id,
            delta,
            completion,
        })
        .is_err()
    {
        mark_parent_lost(state);
    }
    if pressure == EvidencePressure::StopRequired && !state.evidence_pressure_terminal {
        state.recording_degraded = true;
        state.evidence_pressure_terminal = true;
    }
    Ok(())
}

fn validate_terminal_outcome(
    outcome: &crate::motion::MotionTerminalOutcome,
    execution_id: ExecutionId,
) -> Result<(), AppError> {
    if outcome.event_count == 0
        || outcome.event_count > crate::motion::EVENT_CAPACITY
        || outcome.receipt.execution_id() != execution_id
        || outcome.events[outcome.event_count - 1]
            .as_ref()
            .is_none_or(|event| event.kind() != ExecutionEventKind::Terminal)
    {
        return Err(AppError::Evidence);
    }
    Ok(())
}

fn join_worker_thread(
    worker: JoinHandle<Result<(), AppError>>,
    panic_error: AppError,
) -> Result<Result<(), AppError>, AppError> {
    worker.join().map_err(|_| panic_error)
}

struct Arguments {
    socket: PathBuf,
    runtime_id: RuntimeId,
    generation_id: RuntimeGenerationId,
    #[cfg(not(feature = "mujoco-worker-shared"))]
    model: Option<model_bootstrap::Configuration>,
    #[cfg(not(feature = "mujoco-worker-shared"))]
    host_model: bool,
}

impl Arguments {
    #[cfg_attr(
        feature = "mujoco-worker-shared",
        expect(
            clippy::unused_self,
            reason = "shared native entrypoint has only the fixed execution profile"
        )
    )]
    fn event_capacity(&self) -> u16 {
        #[cfg(not(feature = "mujoco-worker-shared"))]
        if self.host_model {
            return 256;
        }
        EVENT_CAPACITY
    }
    fn endpoint(
        &self,
        configuration_digest: [u8; 32],
        capability_digest: kinetra_protocol::CapabilityDigest,
    ) -> WorkerEndpointConfig {
        WorkerEndpointConfig {
            socket: self.socket.clone(),
            runtime_id: self.runtime_id,
            generation_id: self.generation_id,
            role: ROLE.into(),
            build: env!("CARGO_PKG_VERSION").into(),
            invocation_budget: INVOCATION_BUDGET,
            event_capacity: self.event_capacity(),
            configuration_digest,
            capability_digest,
            io_timeout: Duration::from_secs(2),
        }
    }

    fn parse(mut values: impl Iterator<Item = String>) -> Result<Self, AppError> {
        let mut socket = None;
        let mut runtime_id = None;
        let mut generation_id = None;
        #[cfg(not(feature = "mujoco-worker-shared"))]
        let (mut model_runtime, mut model_artifact, mut model_recording) = (None, None, None);
        #[cfg(not(feature = "mujoco-worker-shared"))]
        let mut host_model = None;
        while let Some(flag) = values.next() {
            let value = values.next().ok_or(AppError::Arguments)?;
            match flag.as_str() {
                "--socket" if socket.is_none() => socket = Some(PathBuf::from(value)),
                "--runtime-id" if runtime_id.is_none() => {
                    runtime_id =
                        Some(RuntimeId::new(parse_hex(&value)?).ok_or(AppError::Arguments)?);
                }
                "--generation-id" if generation_id.is_none() => {
                    generation_id = Some(
                        RuntimeGenerationId::new(parse_hex(&value)?).ok_or(AppError::Arguments)?,
                    );
                }
                #[cfg(not(feature = "mujoco-worker-shared"))]
                "--model-runtime" if model_runtime.is_none() => {
                    model_runtime = Some(PathBuf::from(value));
                }
                #[cfg(not(feature = "mujoco-worker-shared"))]
                "--model-artifact" if model_artifact.is_none() => {
                    model_artifact = Some(PathBuf::from(value));
                }
                #[cfg(not(feature = "mujoco-worker-shared"))]
                "--model-recording" if model_recording.is_none() => {
                    model_recording = Some(PathBuf::from(value));
                }
                #[cfg(not(feature = "mujoco-worker-shared"))]
                "--motion-clock" if host_model.is_none() && value == "host" => {
                    host_model = Some(true);
                }
                _ => return Err(AppError::Arguments),
            }
        }
        #[cfg(not(feature = "mujoco-worker-shared"))]
        if host_model == Some(true) && model_recording.is_none() {
            return Err(AppError::Arguments);
        }
        Ok(Self {
            socket: socket.ok_or(AppError::Arguments)?,
            runtime_id: runtime_id.ok_or(AppError::Arguments)?,
            generation_id: generation_id.ok_or(AppError::Arguments)?,
            #[cfg(not(feature = "mujoco-worker-shared"))]
            host_model: host_model.unwrap_or(false),
            #[cfg(not(feature = "mujoco-worker-shared"))]
            model: match (model_runtime, model_artifact, model_recording) {
                (None, None, None) => None,
                (Some(runtime_library), Some(artifact), Some(recording)) => {
                    Some(model_bootstrap::Configuration {
                        runtime_library,
                        artifact,
                        recording,
                    })
                }
                _ => return Err(AppError::Arguments),
            },
        })
    }
}

fn parse_hex(value: &str) -> Result<u128, AppError> {
    if value.len() != 32 {
        return Err(AppError::Arguments);
    }
    u128::from_str_radix(value, 16).map_err(|_| AppError::Arguments)
}

pub(crate) fn control_timestamp(origin: Instant, clock_id: ClockId) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::new(ClockKind::Monotonic, clock_id),
        u64::try_from(origin.elapsed().as_nanos()).unwrap_or(u64::MAX),
    )
}

#[derive(Debug)]
pub(crate) enum AppError {
    Arguments,
    #[cfg(not(feature = "mujoco-worker-shared"))]
    Model(model_bootstrap::BootstrapError),
    #[cfg(not(feature = "mujoco-worker-shared"))]
    Cleanup {
        primary: Box<Self>,
        cleanup: Box<Self>,
    },
    Manifest(ManifestError),
    Endpoint(WorkerEndpointError),
    Protocol(FrameIoError),
    Transport(io::Error),
    Motion(crate::motion::MotionError),
    #[cfg(not(feature = "mujoco-worker-shared"))]
    Gripper(crate::gripper::GripperError),
    LaneCapacity(kinetra_platform::process::LaneCapacityError),
    LaneFull,
    LaneAbandoned,
    IdentityExhausted,
    ControlThread(io::Error),
    ControlSchedule(control_schedule::ControlScheduleError),
    EgressThread(io::Error),
    ControlPanicked,
    EgressPanicked,
    EgressExited,
    ProtocolState,
    MotionState,
    #[cfg(not(feature = "mujoco-worker-shared"))]
    GripperState,
    #[cfg(feature = "mujoco-worker-shared")]
    Unsupported,
    Evidence,
}

impl fmt::Display for AppError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Arguments => formatter.write_str("worker arguments are invalid"),
            #[cfg(not(feature = "mujoco-worker-shared"))]
            Self::Model(error) => write!(formatter, "worker model failed: {error}"),
            #[cfg(not(feature = "mujoco-worker-shared"))]
            Self::Cleanup { primary, cleanup } => {
                write!(formatter, "{primary}; shutdown: {cleanup}")
            }
            Self::Manifest(error) => write!(formatter, "worker manifest failed: {error}"),
            Self::Endpoint(error) => write!(formatter, "worker endpoint failed: {error}"),
            Self::Protocol(error) => write!(formatter, "worker protocol failed: {error}"),
            Self::Transport(error) => write!(formatter, "worker transport failed: {error}"),
            Self::Motion(error) => write!(formatter, "worker motion failed: {error}"),
            #[cfg(not(feature = "mujoco-worker-shared"))]
            Self::Gripper(error) => write!(formatter, "worker gripper failed: {error}"),
            Self::LaneCapacity(error) => write!(formatter, "worker lane failed: {error}"),
            Self::ControlThread(error) => write!(formatter, "control thread failed: {error}"),
            Self::ControlSchedule(error) => write!(formatter, "control schedule failed: {error}"),
            Self::EgressThread(error) => write!(formatter, "egress thread failed: {error}"),
            Self::LaneFull => formatter.write_str("bounded worker lane is full"),
            Self::LaneAbandoned => formatter.write_str("bounded worker lane consumer exited"),
            Self::IdentityExhausted => formatter.write_str("generation-local identity exhausted"),
            Self::ControlPanicked => formatter.write_str("control thread panicked"),
            Self::EgressPanicked => formatter.write_str("egress thread panicked"),
            Self::EgressExited => formatter.write_str("egress thread exited early"),
            Self::ProtocolState => formatter.write_str("worker protocol state is invalid"),
            Self::MotionState => formatter.write_str("worker motion state is invalid"),
            #[cfg(not(feature = "mujoco-worker-shared"))]
            Self::GripperState => formatter.write_str("worker gripper state is invalid"),
            #[cfg(feature = "mujoco-worker-shared")]
            Self::Unsupported => formatter.write_str("worker invocation is unsupported"),
            Self::Evidence => formatter.write_str("worker evidence contract failed"),
        }
    }
}

impl Error for AppError {}

impl From<ManifestError> for AppError {
    fn from(value: ManifestError) -> Self {
        Self::Manifest(value)
    }
}

impl From<WorkerEndpointError> for AppError {
    fn from(value: WorkerEndpointError) -> Self {
        Self::Endpoint(value)
    }
}

impl From<FrameIoError> for AppError {
    fn from(value: FrameIoError) -> Self {
        Self::Protocol(value)
    }
}

impl From<crate::motion::MotionError> for AppError {
    fn from(value: crate::motion::MotionError) -> Self {
        Self::Motion(value)
    }
}

#[cfg(not(feature = "mujoco-worker-shared"))]
impl From<crate::gripper::GripperError> for AppError {
    fn from(value: crate::gripper::GripperError) -> Self {
        Self::Gripper(value)
    }
}

impl From<kinetra_platform::process::LaneCapacityError> for AppError {
    fn from(value: kinetra_platform::process::LaneCapacityError) -> Self {
        Self::LaneCapacity(value)
    }
}

impl<T> From<LanePushError<T>> for AppError {
    fn from(error: LanePushError<T>) -> Self {
        match error {
            LanePushError::Full(_) => Self::LaneFull,
            LanePushError::Abandoned(_) => Self::LaneAbandoned,
        }
    }
}

#[cfg(test)]
mod identity_tests {
    use super::*;

    #[test]
    fn worker_arguments_reject_duplicate_identity_and_zero_even_before_a_valid_retry() {
        let base = [
            "--socket",
            "/tmp/unused",
            "--runtime-id",
            "00000000000000000000000000000001",
            "--generation-id",
            "00000000000000000000000000000002",
        ];
        assert!(Arguments::parse(base.into_iter().map(str::to_owned)).is_ok());
        for extra in [
            ["--runtime-id", "00000000000000000000000000000003"],
            ["--socket", "/tmp/other"],
        ] {
            assert!(Arguments::parse(base.into_iter().chain(extra).map(str::to_owned)).is_err());
        }
        assert!(
            Arguments::parse(
                ["--runtime-id", "00000000000000000000000000000000"]
                    .into_iter()
                    .chain(base)
                    .map(str::to_owned)
            )
            .is_err()
        );
    }

    #[cfg(not(feature = "mujoco-worker-shared"))]
    #[test]
    fn model_bootstrap_arguments_require_the_complete_explicit_configuration() {
        let base = [
            "--socket",
            "/tmp/unused",
            "--runtime-id",
            "00000000000000000000000000000001",
            "--generation-id",
            "00000000000000000000000000000002",
        ];
        let model = [
            "--model-runtime",
            "/tmp/runtime",
            "--model-artifact",
            "/tmp/model",
            "--model-recording",
            "/tmp/recording",
        ];
        assert!(
            Arguments::parse(base.into_iter().chain(model).map(str::to_owned))
                .expect("complete model configuration")
                .model
                .is_some()
        );
        for end in [2, 4] {
            assert!(
                Arguments::parse(
                    base.into_iter()
                        .chain(model[..end].iter().copied())
                        .map(str::to_owned)
                )
                .is_err()
            );
        }
        assert!(
            Arguments::parse(
                base.into_iter()
                    .chain(model)
                    .chain(["--model-runtime", "/tmp/other"])
                    .map(str::to_owned)
            )
            .is_err()
        );
        let host = ["--motion-clock", "host"];
        let parsed = Arguments::parse(base.into_iter().chain(model).chain(host).map(str::to_owned))
            .expect("explicit host model composition");
        assert!(parsed.host_model);
        assert_eq!(parsed.event_capacity(), 256);
        let legacy = Arguments::parse(base.into_iter().chain(model).map(str::to_owned))
            .expect("unchanged deterministic default");
        assert!(!legacy.host_model);
        assert_eq!(legacy.event_capacity(), 64);
        for extra in [vec!["--motion-clock", "simulation"], host.repeat(2)] {
            assert!(
                Arguments::parse(
                    base.into_iter()
                        .chain(model)
                        .chain(extra)
                        .map(str::to_owned)
                )
                .is_err()
            );
        }
        assert!(Arguments::parse(base.into_iter().chain(host).map(str::to_owned)).is_err());
    }

    #[test]
    fn final_complete_identity_pair_is_issued_once_then_exhausted() {
        let mut identities = GenerationIdentityAllocator::new(
            NonZeroU128::new(u128::MAX - 1).expect("maximum pair starts non-zero"),
        );

        let (invocation, execution) = identities
            .reserve_pair()
            .expect("the final complete pair remains valid");

        assert_eq!(invocation.as_u128(), u128::MAX - 1);
        assert_eq!(execution.as_u128(), u128::MAX);
        assert!(matches!(
            identities.reserve_pair(),
            Err(AppError::IdentityExhausted)
        ));
    }

    #[test]
    fn incomplete_final_pair_exhausts_without_issuing_partial_identity() {
        let mut identities = GenerationIdentityAllocator::new(
            NonZeroU128::new(u128::MAX).expect("maximum identity is non-zero"),
        );

        assert!(matches!(
            identities.reserve_pair(),
            Err(AppError::IdentityExhausted)
        ));
        assert!(matches!(
            identities.reserve_pair(),
            Err(AppError::IdentityExhausted)
        ));
    }
}

#[cfg(test)]
mod worker_thread_tests {
    use super::*;

    #[cfg(not(feature = "mujoco-worker-shared"))]
    #[test]
    fn control_exit_drops_its_unique_model_endpoint_on_shutdown_and_error() {
        for invalid_command in [false, true] {
            let (mut critical_tx, critical_rx) = test_lane(2);
            let (lease_tx, lease_rx) = test_lane(4);
            let (invocation_tx, invocation_rx) = test_lane(1);
            let (status_tx, status_rx) = test_lane(4);
            let (response_tx, response_rx) = test_lane(8);
            let (evidence_tx, evidence_rx) = test_lane(4);
            let (client, worker) = kinetra_platform::process::single_flight();
            let control = spawn_control(
                critical_rx,
                lease_rx,
                invocation_rx,
                status_rx,
                response_tx,
                evidence_tx,
                ClockId::new(20).expect("simulation"),
                ClockId::new(21).expect("host clock"),
                SessionId::from_u128(22),
                Instant::now(),
                EvidenceStatusFailureSignal::new(),
                Some(client),
                false,
            )
            .expect("control owns model endpoint before readiness");
            assert!(
                !worker.is_abandoned(),
                "application no longer holds the endpoint"
            );
            let command = if invalid_command {
                CriticalCommand::Cancel {
                    invocation_id: InvocationId::from_u128(999),
                }
            } else {
                CriticalCommand::Shutdown {
                    correlation: kinetra_core::CorrelationId::new(23).expect("correlation"),
                }
            };
            assert!(critical_tx.push(command).is_ok(), "critical command");
            let result = control.join().expect("control thread did not panic");
            if invalid_command {
                assert!(matches!(result, Err(AppError::ProtocolState)));
            } else {
                result.expect("clean control exit");
            }
            assert!(
                worker.is_abandoned(),
                "control exit independently releases native work"
            );
            drop((
                critical_tx,
                lease_tx,
                invocation_tx,
                status_tx,
                response_rx,
                evidence_rx,
            ));
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "the real control-owner test keeps SPSC lane lifetimes and terminal acknowledgement in one scope"
    )]
    fn queued_expired_invocation_exits_control_owner_after_terminal_ack() {
        let (critical_tx, critical_rx) = test_lane(2);
        let (lease_tx, lease_rx) = test_lane(4);
        let (mut invocation_tx, invocation_rx) = test_lane(1);
        let (mut status_tx, status_rx) = test_lane(4);
        let (response_tx, mut response_rx) = test_lane(8);
        let (evidence_tx, mut evidence_rx) = test_lane(4);
        let simulation = ClockId::new(20).expect("simulation clock");
        let control_clock = ClockId::new(21).expect("control clock");
        // Inject a stale trusted ingress timestamp without sleeping the test or
        // changing production TTL/control cadence. The real owner runs below.
        let origin = Instant::now()
            .checked_sub(Duration::from_secs(3))
            .expect("test origin");
        let control = spawn_control(
            critical_rx,
            lease_rx,
            invocation_rx,
            status_rx,
            response_tx,
            evidence_tx,
            simulation,
            control_clock,
            SessionId::from_u128(22),
            origin,
            EvidenceStatusFailureSignal::new(),
            #[cfg(not(feature = "mujoco-worker-shared"))]
            None,
            #[cfg(not(feature = "mujoco-worker-shared"))]
            false,
        )
        .expect("control owner starts");
        assert!(
            invocation_tx
                .push(InvocationRequest::Move(crate::transport::MoveRequest {
                    correlation: kinetra_core::CorrelationId::new(23).expect("correlation"),
                    target: kinetra_core::PlanarPose::new(
                        kinetra_core::FrameId::from_u128(2),
                        0.25,
                        0.0,
                        0.0
                    )
                    .expect("target"),
                    max_duration_nanos: 2_000_000_000,
                    received_at: Timestamp::from_nanos(
                        ClockDomain::new(ClockKind::Monotonic, control_clock),
                        0
                    ),
                }))
                .is_ok()
        );
        let deadline = Instant::now() + Duration::from_secs(1);
        let mut terminal_seen = false;
        loop {
            if let Some(response) = response_rx.pop() {
                match response {
                    EgressResponse::Accepted { invocation_id, .. } => {
                        status_tx
                            .push(EvidenceStatus::InvocationAccepted { invocation_id })
                            .expect("acceptance visible");
                    }
                    EgressResponse::Draining { .. } => break,
                    EgressResponse::Heartbeat { .. } => {}
                    EgressResponse::ControlSettled { .. }
                    | EgressResponse::AgentAccepted { .. }
                    | EgressResponse::AgentReceipt { .. } => {
                        panic!("coordinate fixture never settles World control")
                    }
                }
            }
            if let Some(envelope) = evidence_rx.pop() {
                assert!(!terminal_seen);
                terminal_seen = true;
                assert!(matches!(
                    envelope.completion,
                    Some(EvidenceCompletion::Terminal(_))
                ));
                #[cfg(feature = "mujoco-worker-shared")]
                let EvidenceDelta::Motion(delta) = envelope.delta;
                #[cfg(not(feature = "mujoco-worker-shared"))]
                let EvidenceDelta::Motion(delta) = envelope.delta else {
                    panic!("motion evidence");
                };
                assert_eq!(delta.event_count, 8);
                let events: Vec<_> = delta.retained().iter().flatten().collect();
                assert!(!events.iter().any(|event| matches!(
                    event.kind(),
                    ExecutionEventKind::PermitIssued | ExecutionEventKind::Dispatched
                )));
                let replay = kinetra_runtime::CausalReplay::replay(
                    envelope.execution_id,
                    events.iter().copied(),
                    None,
                )
                .expect("actual admission replay");
                assert_eq!(replay.phase(), kinetra_runtime::ReplayPhase::Terminal);
                let archive = kinetra_protocol::EpisodeArchive::<13, 1>::new(
                    kinetra_core::RuntimeId::new(1).expect("test runtime"),
                    kinetra_core::RuntimeGenerationId::new(2).expect("test generation"),
                    events.iter().copied().copied().collect(),
                    8,
                    None,
                )
                .expect("complete rejected-admission archive");
                let reopened = kinetra_protocol::EpisodeArchive::<13, 1>::decode(
                    &archive.encode().expect("seal archive"),
                )
                .expect("decode archive");
                assert_eq!(
                    kinetra_runtime::CausalReplay::replay(
                        envelope.execution_id,
                        reopened.events().iter(),
                        None
                    )
                    .expect("offline admission replay")
                    .phase(),
                    kinetra_runtime::ReplayPhase::Terminal
                );
                let last = delta.last().expect("terminal event");
                status_tx
                    .push(EvidenceStatus::Retained {
                        episode_id: last.episode_id(),
                        contiguous_sequence: last.sequence(),
                        outstanding_events: 0,
                    })
                    .expect("retention ack");
            }
            assert!(
                Instant::now() < deadline,
                "admission did not drain boundedly"
            );
            thread::yield_now();
        }
        assert!(terminal_seen);
        drop((critical_tx, lease_tx, invocation_tx, status_tx));
        control
            .join()
            .expect("owner did not panic")
            .expect("owner exited cleanly");
    }

    fn admission_terminal_state() -> ControlState {
        let mut state = ControlState::new().expect("bounded state");
        let clock = ClockId::new(1).expect("clock");
        let config = crate::motion::ActiveMotionConfig {
            target: kinetra_core::PlanarPose::new(
                kinetra_core::FrameId::from_u128(2),
                0.25,
                0.0,
                0.0,
            )
            .expect("target"),
            max_duration_nanos: 2_000_000_000,
            invocation_id: InvocationId::from_u128(1),
            execution_id: ExecutionId::from_u128(2),
            session_id: SessionId::from_u128(3),
            simulation_clock_id: clock,
            lease_heartbeat_at: Timestamp::from_nanos(ClockDomain::monotonic(2).expect("clock"), 0),
            lease_checked_at: Timestamp::from_nanos(
                ClockDomain::monotonic(2).expect("clock"),
                3_000_000_000,
            ),
        };
        let prepared = crate::motion_support::prepare_device(clock).expect("prepared simulator");
        let crate::motion::MotionStart::Terminated(outcome) =
            crate::motion::ActiveMotion::start_prepared(
                config,
                crate::motion::new_event_storage(),
                prepared,
            )
            .expect("typed admission result")
        else {
            panic!("expired admission must not create active control");
        };
        state.active_invocation_id = Some(config.invocation_id);
        state.active_execution_id = Some(config.execution_id);
        state.active_correlation = Some(kinetra_core::CorrelationId::new(4).expect("correlation"));
        state.admission_terminal = Some(outcome);
        state
    }

    #[test]
    fn admission_terminal_waits_for_acceptance_and_retention_before_drain() {
        let mut state = admission_terminal_state();
        let (mut evidence_tx, mut evidence_rx) = test_lane(1);
        let (mut response_tx, mut response_rx) = test_lane(1);
        assert!(has_active_execution(&state));
        assert!(emit_initial_evidence(&mut state, &mut evidence_tx).is_err());
        assert!(state.admission_terminal.is_some());
        handle_evidence_status(
            EvidenceStatus::InvocationAccepted {
                invocation_id: state.active_invocation_id.expect("pending invocation"),
            },
            &mut state,
            &mut response_tx,
        )
        .expect("acceptance becomes visible");
        emit_initial_evidence(&mut state, &mut evidence_tx).expect("terminal handoff");
        assert!(!has_active_execution(&state));
        assert!(state.terminal_evidence_pending);
        assert!(response_rx.pop().is_none());
        let envelope = evidence_rx.pop().expect("retained terminal envelope");
        assert!(matches!(
            envelope.completion,
            Some(EvidenceCompletion::Terminal(_))
        ));
        #[cfg(feature = "mujoco-worker-shared")]
        let EvidenceDelta::Motion(delta) = envelope.delta;
        #[cfg(not(feature = "mujoco-worker-shared"))]
        let EvidenceDelta::Motion(delta) = envelope.delta else {
            panic!("motion evidence");
        };
        let last = delta.last().expect("terminal event");
        assert!(
            handle_evidence_status(
                EvidenceStatus::Retained {
                    episode_id: last.episode_id(),
                    contiguous_sequence: last.sequence(),
                    outstanding_events: 0,
                },
                &mut state,
                &mut response_tx
            )
            .expect("acknowledgement allows drain")
        );
        assert!(matches!(
            response_rx.pop(),
            Some(EgressResponse::Draining { .. })
        ));
    }

    #[test]
    fn parent_loss_discards_non_actuating_admission_terminal_without_waiting() {
        let mut state = admission_terminal_state();
        mark_parent_lost(&mut state);
        assert!(!has_active_execution(&state));
        assert!(state.admission_terminal.is_none());
        assert!(state.parent_lost);
    }

    fn test_lane<T>(capacity: usize) -> (LaneProducer<T>, LaneConsumer<T>) {
        bounded_lane(LaneCapacity::new(capacity).expect("non-zero test lane"))
    }

    #[test]
    fn coordinator_preserves_an_early_control_error() {
        let worker = thread::spawn(|| Err(AppError::ProtocolState));
        assert!(matches!(
            join_worker_thread(worker, AppError::ControlPanicked),
            Ok(Err(AppError::ProtocolState))
        ));
    }

    #[test]
    fn coordinator_maps_a_control_panic_without_fabricating_an_outcome() {
        let worker = thread::spawn(|| -> Result<(), AppError> {
            panic!("injected control-owner panic");
        });
        assert!(matches!(
            join_worker_thread(worker, AppError::ControlPanicked),
            Err(AppError::ControlPanicked)
        ));
    }

    #[test]
    fn evidence_status_failure_remains_distinct_from_session_loss() {
        let mut state = ControlState::new().expect("bounded control state");

        mark_evidence_status_failure(&mut state);
        mark_parent_lost(&mut state);

        assert!(state.parent_lost);
        assert!(state.recording_degraded);
        assert_eq!(state.cancellation, None);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "the control-ownership fixture keeps every SPSC lane lifetime and drop explicit"
    )]
    fn evidence_status_failure_stops_normal_dispatch_and_exits_boundedly() {
        let (critical_tx, critical_rx) = test_lane(2);
        let (lease_tx, lease_rx) = test_lane(4);
        let (mut invocation_tx, invocation_rx) = test_lane(1);
        let (mut evidence_status_tx, evidence_status_rx) = test_lane(COMPILED_EVIDENCE_MAX);
        let (response_tx, mut response_rx) = test_lane(8);
        let (evidence_tx, mut evidence_rx) = test_lane(COMPILED_EVIDENCE_MAX);
        let simulation_clock_id = ClockId::new(20).expect("non-zero simulation clock");
        let control_clock_id = ClockId::new(21).expect("non-zero control clock");
        let session_id = SessionId::from_u128(22);
        let control_origin = Instant::now();
        let evidence_status_failure = EvidenceStatusFailureSignal::new();
        let control = spawn_control(
            critical_rx,
            lease_rx,
            invocation_rx,
            evidence_status_rx,
            response_tx,
            evidence_tx,
            simulation_clock_id,
            control_clock_id,
            session_id,
            control_origin,
            evidence_status_failure.clone(),
            #[cfg(not(feature = "mujoco-worker-shared"))]
            None,
            #[cfg(not(feature = "mujoco-worker-shared"))]
            false,
        )
        .expect("spawn control owner");
        assert!(
            invocation_tx
                .push(InvocationRequest::Move(crate::transport::MoveRequest {
                    correlation: kinetra_core::CorrelationId::new(23)
                        .expect("non-zero correlation"),
                    target: kinetra_core::PlanarPose::new(
                        kinetra_core::FrameId::from_u128(2),
                        0.25,
                        0.0,
                        0.0,
                    )
                    .expect("typed target"),
                    max_duration_nanos: 2_000_000_000,
                    received_at: Timestamp::from_nanos(
                        ClockDomain::new(ClockKind::Monotonic, control_clock_id),
                        0,
                    ),
                }))
                .is_ok(),
            "one invocation slot"
        );

        let deadline = Instant::now() + Duration::from_secs(1);
        let invocation_id = loop {
            if let Some(EgressResponse::Accepted { invocation_id, .. }) = response_rx.pop() {
                break invocation_id;
            }
            assert!(
                Instant::now() < deadline,
                "control did not accept invocation"
            );
            thread::yield_now();
        };
        evidence_status_tx
            .push(EvidenceStatus::InvocationAccepted { invocation_id })
            .expect("control sees exact wire acceptance");

        let initial = loop {
            if let Some(envelope) = evidence_rx.pop() {
                break envelope;
            }
            assert!(
                Instant::now() < deadline,
                "control did not publish initial evidence"
            );
            thread::yield_now();
        };
        let mut kinds: Vec<_> = initial
            .delta
            .retained()
            .iter()
            .flatten()
            .map(|event| event.kind())
            .collect();

        evidence_status_failure.mark_publication_failed();
        drop(evidence_status_tx);
        drop(critical_tx);
        drop(lease_tx);
        drop(invocation_tx);

        let stop_deadline = Instant::now() + Duration::from_secs(1);
        while !control.is_finished() {
            while let Some(envelope) = evidence_rx.pop() {
                kinds.extend(
                    envelope
                        .delta
                        .retained()
                        .iter()
                        .flatten()
                        .map(|event| event.kind()),
                );
            }
            assert!(
                Instant::now() < stop_deadline,
                "recording failure did not stop the control owner"
            );
            thread::yield_now();
        }
        while let Some(envelope) = evidence_rx.pop() {
            kinds.extend(
                envelope
                    .delta
                    .retained()
                    .iter()
                    .flatten()
                    .map(|event| event.kind()),
            );
        }
        let control_result = control.join();
        assert!(
            matches!(control_result, Ok(Ok(()))),
            "recording failure returned {control_result:?}; emitted {kinds:?}"
        );

        let degraded_at = kinds
            .iter()
            .position(|kind| *kind == ExecutionEventKind::RecordingDegraded)
            .expect("recording failure is explicit evidence");
        assert!(kinds[degraded_at..].contains(&ExecutionEventKind::FallbackStarted));
        assert!(!kinds[degraded_at + 1..].contains(&ExecutionEventKind::PolicyProduced));
        assert_eq!(
            kinds
                .iter()
                .filter(|kind| **kind == ExecutionEventKind::RecordingDegraded)
                .count(),
            1
        );
    }

    #[test]
    fn exhausted_evidence_reserve_rejects_unsent_event_without_lane_mutation() {
        let episode_id = kinetra_core::EpisodeId::from_u128(30);
        let execution_id = ExecutionId::from_u128(31);
        let correlation = kinetra_core::CorrelationId::new(32).expect("non-zero correlation");
        let timestamp = Timestamp::from_nanos(
            ClockDomain::new(
                ClockKind::Simulation,
                ClockId::new(33).expect("non-zero clock"),
            ),
            34,
        );
        let mut state = ControlState::new().expect("bounded control state");
        state.active_execution_id = Some(execution_id);
        state.active_correlation = Some(correlation);
        assert!(matches!(
            state.evidence_window.record_sent_batch(
                episode_id,
                kinetra_core::EventSequence::FIRST,
                COMPILED_EVIDENCE_MAX,
            ),
            Ok(EvidencePressure::StopRequired)
        ));
        let event = kinetra_core::ExecutionEvent::new(
            kinetra_core::EventId::from_u128(35),
            episode_id,
            execution_id,
            kinetra_core::EventSequence::new(
                u64::try_from(COMPILED_EVIDENCE_MAX).expect("evidence capacity fits u64"),
            ),
            timestamp,
            kinetra_core::ExecutionEventPayload::RecordingDegraded {
                detected_at: timestamp,
            },
        )
        .expect("coherent overflow probe event");
        #[allow(
            clippy::large_stack_arrays,
            reason = "test constructs the exact allocation-free control-path batch"
        )]
        let mut events = [None; crate::motion::MAX_EVENT_DELTA];
        events[0] = Some(event);
        let delta = crate::motion::MotionEventDelta {
            event_count: 1,
            events,
        };
        let (mut evidence_tx, mut evidence_rx) = test_lane(1);

        assert!(matches!(
            emit_evidence(
                &mut state,
                &mut evidence_tx,
                EvidenceDelta::Motion(delta),
                None,
            ),
            Err(AppError::Evidence)
        ));
        assert_eq!(
            state.evidence_window.outstanding_events(),
            COMPILED_EVIDENCE_MAX
        );
        assert!(evidence_rx.pop().is_none());
    }
}
