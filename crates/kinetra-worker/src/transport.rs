use std::{
    io,
    net::Shutdown,
    os::unix::net::UnixStream,
    panic::{self, AssertUnwindSafe},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Instant,
};

use kinetra_core::{
    ClockDomain, ClockId, ClockKind, CorrelationId, EpisodeId, EventSequence, ExecutionId, FrameId,
    InvocationId, PlanarPose, SessionId, Timestamp,
};
use kinetra_platform::process::{LaneConsumer, LaneProducer, LanePushError};
#[cfg(not(feature = "mujoco-worker-shared"))]
use kinetra_protocol::encode_verified_gripper_receipt;
use kinetra_protocol::{
    CapabilityDigest, CapabilityManifestSnapshot, FrameIoError, FrameReader, FrameWriter,
    GripperInvocationRequest, MessageKind, decode_body, decode_gripper_invocation,
    encode_discovery_snapshot, encode_execution_event, encode_terminal_receipt,
    encode_verified_motion_receipt, wire,
};

use crate::{
    app::{AppError, COMPILED_EVIDENCE_MAX},
    evidence_window::{EvidenceWindow, worker_evidence_budget},
};

/// One-way fail-closed signal for an ACK status that could not reach control.
///
/// The flag is allocated before control starts and only distinguishes this
/// local bounded-lane fault from an ordinary parent connection loss. It never
/// carries execution data and the control path only performs one atomic load.
#[derive(Clone)]
pub(crate) struct EvidenceStatusFailureSignal(Arc<AtomicBool>);

impl EvidenceStatusFailureSignal {
    pub(crate) fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }

    pub(crate) fn mark_publication_failed(&self) {
        self.0.store(true, Ordering::Release);
    }

    #[cfg(test)]
    pub(crate) fn publication_failed(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    pub(crate) fn take_publication_failure(&self) -> bool {
        self.0.swap(false, Ordering::AcqRel)
    }
}

/// Pre-created one-producer/one-consumer lanes owned by the egress thread.
pub(crate) struct EgressChannels {
    pub(crate) discovery_rx: LaneConsumer<DiscoveryRequest>,
    pub(crate) response_rx: LaneConsumer<EgressResponse>,
    pub(crate) evidence_rx: LaneConsumer<EvidenceEnvelope>,
    pub(crate) evidence_credit_rx: LaneConsumer<EvidenceCredit>,
    pub(crate) evidence_status_tx: LaneProducer<EvidenceStatus>,
    pub(crate) protocol_state_tx: LaneProducer<ProtocolState>,
    pub(crate) evidence_status_failure: EvidenceStatusFailureSignal,
    pub(crate) capability_digest: CapabilityDigest,
    pub(crate) capability_snapshot: Option<CapabilityManifestSnapshot>,
}

#[path = "transport_world.rs"]
#[cfg_attr(
    feature = "mujoco-worker-shared",
    allow(
        dead_code,
        reason = "shared simulator profile does not compose the visual World endpoint"
    )
)]
mod world;
use world::InvocationLane;
pub(crate) use world::WorldRequest;
#[cfg(not(feature = "mujoco-worker-shared"))]
pub(crate) use world::ingress_visual_loop;
#[cfg(test)]
pub(crate) use world::ingress_world_loop;
#[cfg(test)]
pub(crate) use world::tests::receive_world_for_test;

#[expect(
    clippy::too_many_arguments,
    reason = "existing independent bounded ingress lanes"
)]
pub(crate) fn ingress_loop(
    stream: &mut UnixStream,
    reader: &mut FrameReader,
    critical_tx: &mut LaneProducer<CriticalCommand>,
    lease_tx: &mut LaneProducer<LeaseHeartbeat>,
    discovery_tx: &mut LaneProducer<DiscoveryRequest>,
    invocation_tx: &mut LaneProducer<InvocationRequest>,
    evidence_credit_tx: &mut LaneProducer<EvidenceCredit>,
    protocol_state_rx: &mut LaneConsumer<ProtocolState>,
    session_id: SessionId,
    control_clock_id: ClockId,
    origin: Instant,
) -> Result<(), AppError> {
    ingress_loop_with_lane(
        stream,
        reader,
        critical_tx,
        lease_tx,
        discovery_tx,
        InvocationLane::Coordinates(invocation_tx),
        evidence_credit_tx,
        protocol_state_rx,
        session_id,
        control_clock_id,
        origin,
    )
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "the ingress owner explicitly routes a closed protocol into independent bounded lanes"
)]
fn ingress_loop_with_lane(
    stream: &mut UnixStream,
    reader: &mut FrameReader,
    critical_tx: &mut LaneProducer<CriticalCommand>,
    lease_tx: &mut LaneProducer<LeaseHeartbeat>,
    discovery_tx: &mut LaneProducer<DiscoveryRequest>,
    mut invocation_lane: InvocationLane<'_>,
    evidence_credit_tx: &mut LaneProducer<EvidenceCredit>,
    protocol_state_rx: &mut LaneConsumer<ProtocolState>,
    session_id: SessionId,
    control_clock_id: ClockId,
    origin: Instant,
) -> Result<(), AppError> {
    let mut discovery_completed = invocation_lane.prepared_agent();
    let mut pending_invocation = invocation_lane.prepared_agent();
    let mut accepted_invocation = None;
    let mut draining = false;
    let mut control_settled = false;
    loop {
        let command =
            match reader.read_with(stream, |header, bytes| match header.kind() {
                MessageKind::DiscoveryRequest => {
                    let _: wire::DiscoveryRequest = decode_body(bytes)?;
                    Ok(WireCommand::Discover(header.correlation_id()))
                }
                MessageKind::GracefulShutdown => {
                    let _: wire::GracefulShutdown = decode_body(bytes)?;
                    Ok(WireCommand::Shutdown(header.correlation_id()))
                }
                MessageKind::MoveToSkillInvocation if invocation_lane.coordinates() => {
                    Ok(WireCommand::Move(
                        header.correlation_id(),
                        decode_body(bytes)?,
                        control_timestamp(origin, control_clock_id),
                    ))
                }
                MessageKind::GripperSkillInvocation if invocation_lane.coordinates() => {
                    Ok(WireCommand::Gripper(
                        header.correlation_id(),
                        decode_gripper_invocation(decode_body(bytes)?).map_err(|_| {
                            FrameIoError::UnexpectedKind {
                                expected: MessageKind::GripperSkillInvocation,
                                actual: MessageKind::GripperSkillInvocation,
                            }
                        })?,
                        control_timestamp(origin, control_clock_id),
                    ))
                }
                MessageKind::WorldMoveToSkillInvocation if invocation_lane.world() => {
                    let invocation = kinetra_protocol::decode_world_invocation_body(bytes)
                        .map_err(|_| FrameIoError::UnexpectedKind {
                            expected: MessageKind::WorldMoveToSkillInvocation,
                            actual: MessageKind::WorldMoveToSkillInvocation,
                        })?;
                    Ok(WireCommand::World(
                        header.correlation_id(),
                        invocation,
                        control_timestamp(origin, control_clock_id),
                    ))
                }
                MessageKind::SessionHeartbeat => Ok(WireCommand::Heartbeat(
                    header.correlation_id(),
                    decode_body(bytes)?,
                    control_timestamp(origin, control_clock_id),
                )),
                MessageKind::CancellationRequest => Ok(WireCommand::Cancel(
                    header.correlation_id(),
                    decode_body(bytes)?,
                )),
                MessageKind::EvidenceAck => Ok(WireCommand::EvidenceAck(
                    header.correlation_id(),
                    decode_body(bytes)?,
                )),
                other => Err(FrameIoError::UnexpectedKind {
                    expected: invocation_lane.kind(),
                    actual: other,
                }),
            }) {
                Ok(command) => command,
                Err(FrameIoError::Io(error)) if is_parent_loss(&error) => return Ok(()),
                Err(error) => return Err(AppError::Protocol(error)),
            };
        while let Some(state) = protocol_state_rx.pop() {
            match state {
                ProtocolState::Accepted {
                    correlation,
                    invocation_id,
                } => {
                    pending_invocation = false;
                    accepted_invocation = Some((correlation, invocation_id));
                }
                ProtocolState::ControlSettled { correlation } => {
                    if control_settled
                        || accepted_invocation.is_none_or(|(accepted, _)| accepted != correlation)
                    {
                        return Err(AppError::ProtocolState);
                    }
                    control_settled = true;
                }
            }
        }
        if protocol_state_rx.is_abandoned() {
            return Err(AppError::EgressExited);
        }
        let late_world_control = control_settled
            && !invocation_lane.coordinates()
            && matches!(
                &command,
                WireCommand::Cancel(..) | WireCommand::Shutdown(..)
            );
        if (draining || control_settled)
            && !late_world_control
            && !matches!(
                &command,
                WireCommand::EvidenceAck(..) | WireCommand::Heartbeat(..)
            )
        {
            return Err(AppError::ProtocolState);
        }
        match command {
            WireCommand::Discover(correlation) => {
                if discovery_completed || pending_invocation || accepted_invocation.is_some() {
                    return Err(AppError::ProtocolState);
                }
                discovery_tx.push(DiscoveryRequest { correlation })?;
                discovery_completed = true;
            }
            WireCommand::Shutdown(correlation) => {
                // A stopped World owner will automatically drain after evidence.
                // Late authorized management cannot revive its retired control.
                if !control_settled {
                    critical_tx.push(CriticalCommand::Shutdown { correlation })?;
                    draining = true;
                }
            }
            WireCommand::Move(correlation, invocation, received_at) => {
                if !discovery_completed || pending_invocation || accepted_invocation.is_some() {
                    return Err(AppError::ProtocolState);
                }
                let target = decode_target(&invocation)?;
                invocation_lane.push_coordinates(InvocationRequest::Move(MoveRequest {
                    correlation,
                    target,
                    max_duration_nanos: invocation.max_duration_nanos,
                    received_at,
                }))?;
                pending_invocation = true;
            }
            WireCommand::Gripper(correlation, invocation, received_at) => {
                if !discovery_completed || pending_invocation || accepted_invocation.is_some() {
                    return Err(AppError::ProtocolState);
                }
                invocation_lane.push_coordinates(InvocationRequest::Gripper(GripperRequest {
                    correlation,
                    invocation,
                    received_at,
                }))?;
                pending_invocation = true;
            }
            WireCommand::World(correlation, invocation, received_at) => {
                if !discovery_completed || pending_invocation || accepted_invocation.is_some() {
                    return Err(AppError::ProtocolState);
                }
                invocation_lane.push_world(WorldRequest {
                    correlation,
                    invocation,
                    received_at,
                })?;
                pending_invocation = true;
            }
            WireCommand::Heartbeat(correlation, heartbeat, received_at) => {
                let (accepted_correlation, _) =
                    accepted_invocation.ok_or(AppError::ProtocolState)?;
                if correlation != accepted_correlation
                    || heartbeat.session_id != session_id.as_u128().to_be_bytes()
                {
                    return Err(AppError::ProtocolState);
                }
                // After the owner confirmed Stop, a scoped heartbeat is only a
                // transport keepalive. It cannot renew or touch retired control.
                if !control_settled {
                    lease_tx.push(LeaseHeartbeat {
                        session_id,
                        received_at,
                    })?;
                }
            }
            WireCommand::Cancel(correlation, cancellation) => {
                let (accepted_correlation, invocation_id) =
                    accepted_invocation.ok_or(AppError::ProtocolState)?;
                if correlation != accepted_correlation
                    || cancellation.invocation_id != invocation_id.as_u128().to_be_bytes()
                {
                    return Err(AppError::ProtocolState);
                }
                // Scope still has to match even when completion won the race.
                // A late valid request has no physical application or new event.
                if !control_settled {
                    critical_tx.push(CriticalCommand::Cancel { invocation_id })?;
                }
            }
            WireCommand::EvidenceAck(correlation, acknowledgement) => {
                let (accepted_correlation, _) =
                    accepted_invocation.ok_or(AppError::ProtocolState)?;
                if correlation != accepted_correlation {
                    return Err(AppError::ProtocolState);
                }
                let episode_id =
                    EpisodeId::from_u128(parse_nonzero_id(&acknowledgement.episode_id)?);
                evidence_credit_tx.push(EvidenceCredit {
                    correlation,
                    episode_id,
                    contiguous_sequence: EventSequence::new(acknowledgement.contiguous_sequence),
                })?;
            }
        }
    }
}

pub(crate) fn spawn_egress(
    stream: UnixStream,
    writer: FrameWriter,
    channels: EgressChannels,
) -> Result<JoinHandle<Result<(), AppError>>, AppError> {
    let liveness_stream = stream.try_clone().map_err(AppError::Transport)?;
    thread::Builder::new()
        .name("kinetra-evidence-egress".into())
        .spawn(move || {
            let result = run_with_egress_liveness_guard(&liveness_stream, || {
                run_egress(stream, writer, channels)
            });
            match result {
                Err(AppError::Protocol(FrameIoError::Io(error))) if is_parent_loss(&error) => {
                    Ok(())
                }
                other => other,
            }
        })
        .map_err(AppError::EgressThread)
}

/// Wakes the blocking ingress owner whenever egress exits for any reason.
///
/// The panic is resumed after the private socket has been shut down so the
/// coordinator can both observe `EgressPanicked` and join every worker thread.
fn run_with_egress_liveness_guard(
    liveness_stream: &UnixStream,
    operation: impl FnOnce() -> Result<(), AppError>,
) -> Result<(), AppError> {
    let result = panic::catch_unwind(AssertUnwindSafe(operation));
    let _ = liveness_stream.shutdown(Shutdown::Both);
    match result {
        Ok(result) => result,
        Err(payload) => panic::resume_unwind(payload),
    }
}

fn run_egress(
    mut stream: UnixStream,
    mut writer: FrameWriter,
    channels: EgressChannels,
) -> Result<(), AppError> {
    let EgressChannels {
        mut discovery_rx,
        mut response_rx,
        mut evidence_rx,
        mut evidence_credit_rx,
        mut evidence_status_tx,
        mut protocol_state_tx,
        evidence_status_failure,
        capability_digest,
        capability_snapshot,
    } = channels;
    let budget = worker_evidence_budget(COMPILED_EVIDENCE_MAX).map_err(|_| AppError::Evidence)?;
    if budget.normal_watermark() + budget.reserved_tail() != budget.total() {
        return Err(AppError::Evidence);
    }
    let mut state = EgressState {
        window: EvidenceWindow::new(budget),
        active_correlation: None,
        control_settled: false,
    };
    loop {
        // Producer loss does not mean its queued final responses are empty.
        // Sample closure before polling: once both owners are gone no new
        // publication can race with a subsequent empty poll of either lane.
        let owners_finished = response_rx.is_abandoned() && evidence_rx.is_abandoned();
        let mut processed_control_output = false;
        if let Some(request) = discovery_rx.pop() {
            let snapshot = capability_snapshot.as_ref().map_or_else(
                || wire::DiscoverySnapshot {
                    capability_digest: capability_digest.into_bytes().to_vec(),
                    capabilities: Vec::new(),
                    skills: Vec::new(),
                },
                encode_discovery_snapshot,
            );
            writer.write(
                &mut stream,
                MessageKind::DiscoverySnapshot,
                request.correlation,
                &snapshot,
            )?;
        }
        if let Some(acknowledgement) = evidence_credit_rx.pop() {
            let status = retain_acknowledgement(
                &mut state.window,
                state.active_correlation.ok_or(AppError::ProtocolState)?,
                acknowledgement,
            )?;
            publish_retention_status(&mut evidence_status_tx, status, &evidence_status_failure)?;
        }
        if let Some(response) = response_rx.pop() {
            processed_control_output = true;
            if handle_egress_response(
                &mut state,
                &mut stream,
                &mut writer,
                response,
                &mut evidence_status_tx,
                &mut protocol_state_tx,
            )? {
                return Ok(());
            }
        }
        if let Some(envelope) = evidence_rx.pop() {
            processed_control_output = true;
            if state.active_correlation != Some(envelope.correlation) {
                return Err(AppError::ProtocolState);
            }
            send_evidence(&mut stream, &mut writer, &mut state.window, envelope)?;
        }
        if owners_finished && !processed_control_output {
            return Ok(());
        }
        thread::yield_now();
    }
}

fn publish_retention_status(
    evidence_status_tx: &mut LaneProducer<EvidenceStatus>,
    status: EvidenceStatus,
    failure: &EvidenceStatusFailureSignal,
) -> Result<(), AppError> {
    match evidence_status_tx.push(status) {
        Ok(()) => Ok(()),
        Err(LanePushError::Full(_)) => {
            failure.mark_publication_failed();
            Err(AppError::LaneFull)
        }
        Err(LanePushError::Abandoned(_)) => Err(AppError::LaneAbandoned),
    }
}

struct EgressState {
    window: EvidenceWindow<COMPILED_EVIDENCE_MAX>,
    active_correlation: Option<CorrelationId>,
    control_settled: bool,
}

fn handle_egress_response(
    state: &mut EgressState,
    stream: &mut UnixStream,
    writer: &mut FrameWriter,
    response: EgressResponse,
    evidence_status_tx: &mut LaneProducer<EvidenceStatus>,
    protocol_state_tx: &mut LaneProducer<ProtocolState>,
) -> Result<bool, AppError> {
    match response {
        EgressResponse::Accepted {
            correlation,
            invocation_id,
            execution_id,
        } => {
            accept_egress(state, correlation, invocation_id, protocol_state_tx)?;
            writer.write(
                stream,
                MessageKind::InvocationAccepted,
                correlation,
                &wire::InvocationAccepted {
                    invocation_id: invocation_id.as_u128().to_be_bytes().to_vec(),
                    execution_id: execution_id.as_u128().to_be_bytes().to_vec(),
                },
            )?;
            evidence_status_tx.push(EvidenceStatus::InvocationAccepted { invocation_id })?;
            Ok(false)
        }
        EgressResponse::AgentAccepted {
            correlation,
            accepted,
        } => {
            let invocation_id = accepted.invocation_id();
            accept_egress(state, correlation, invocation_id, protocol_state_tx)?;
            writer.write(
                stream,
                MessageKind::AgentInvocationAccepted,
                correlation,
                &kinetra_protocol::encode_agent_invocation_accepted(accepted),
            )?;
            evidence_status_tx.push(EvidenceStatus::InvocationAccepted { invocation_id })?;
            Ok(false)
        }
        EgressResponse::AgentReceipt {
            correlation,
            receipt,
        } => {
            send_agent_receipt(state, stream, writer, correlation, receipt)?;
            Ok(false)
        }
        EgressResponse::ControlSettled { correlation } => {
            if state.control_settled || state.active_correlation != Some(correlation) {
                return Err(AppError::ProtocolState);
            }
            protocol_state_tx.push(ProtocolState::ControlSettled { correlation })?;
            state.control_settled = true;
            // Publish only after ingress's ordered state lane owns the transition.
            evidence_status_tx.push(EvidenceStatus::ControlSettled { correlation })?;
            Ok(false)
        }
        EgressResponse::Draining {
            correlation,
            reason,
        } => {
            if state.window.outstanding_events() != 0 {
                return Err(AppError::Evidence);
            }
            writer.write(
                stream,
                MessageKind::WorkerDraining,
                correlation,
                &wire::WorkerDraining {
                    reason: reason as i32,
                },
            )?;
            // A settled endpoint may already have its read half closed by the
            // owner before archive I/O. Darwin can report NotConnected for the
            // final shutdown even though the drain frame was written successfully.
            if let Err(error) = stream.shutdown(Shutdown::Both) {
                if error.kind() != io::ErrorKind::NotConnected {
                    return Err(AppError::Transport(error));
                }
            }
            Ok(true)
        }
        EgressResponse::Heartbeat {
            correlation,
            completed_control_cycles,
        } => {
            if state.active_correlation != Some(correlation) {
                return Err(AppError::ProtocolState);
            }
            writer.write(
                stream,
                MessageKind::WorkerHeartbeat,
                correlation,
                &wire::WorkerHeartbeat {
                    completed_control_cycles,
                },
            )?;
            Ok(false)
        }
    }
}

fn accept_egress(
    state: &mut EgressState,
    correlation: CorrelationId,
    invocation_id: InvocationId,
    protocol_state_tx: &mut LaneProducer<ProtocolState>,
) -> Result<(), AppError> {
    if state.active_correlation.replace(correlation).is_some() {
        return Err(AppError::ProtocolState);
    }
    protocol_state_tx.push(ProtocolState::Accepted {
        correlation,
        invocation_id,
    })?;
    Ok(())
}

fn send_agent_receipt(
    state: &EgressState,
    stream: &mut UnixStream,
    writer: &mut FrameWriter,
    correlation: CorrelationId,
    receipt: kinetra_protocol::AgentInvocationReceipt,
) -> Result<(), AppError> {
    if !state.control_settled
        || state.active_correlation != Some(correlation)
        || state.window.outstanding_events() != 0
    {
        return Err(AppError::ProtocolState);
    }
    writer.write(
        stream,
        MessageKind::AgentInvocationReceipt,
        correlation,
        &kinetra_protocol::encode_agent_invocation_receipt(receipt),
    )?;
    Ok(())
}

fn send_evidence(
    stream: &mut UnixStream,
    writer: &mut FrameWriter,
    window: &mut EvidenceWindow<COMPILED_EVIDENCE_MAX>,
    envelope: EvidenceEnvelope,
) -> Result<(), AppError> {
    let EvidenceEnvelope {
        correlation,
        execution_id,
        delta,
        completion,
    } = envelope;
    let (terminal_receipt, non_success_receipt) = match completion.as_ref() {
        Some(EvidenceCompletion::VerifiedMotion(receipt)) => {
            if receipt.acknowledgement().execution_id() != execution_id {
                return Err(AppError::Evidence);
            }
            (Some(encode_verified_motion_receipt(receipt)), None)
        }
        #[cfg(not(feature = "mujoco-worker-shared"))]
        Some(EvidenceCompletion::VerifiedGripper(receipt)) => {
            if receipt.acknowledgement().execution_id() != execution_id {
                return Err(AppError::Evidence);
            }
            (None, None)
        }
        Some(EvidenceCompletion::Terminal(receipt)) => {
            if receipt.execution_id() != execution_id {
                return Err(AppError::Evidence);
            }
            (None, Some(encode_terminal_receipt(*receipt)))
        }
        None => (None, None),
    };
    let (event_count, first_event) = match &delta {
        EvidenceDelta::Motion(value) => (value.event_count, value.first()),
        #[cfg(not(feature = "mujoco-worker-shared"))]
        EvidenceDelta::Gripper(value) => (value.event_count, value.first()),
    };
    if event_count == 0 || event_count > crate::motion::MAX_EVENT_DELTA {
        return Err(AppError::Evidence);
    }
    let events = delta
        .retained()
        .iter()
        .map(|event| {
            let event = event.as_ref().ok_or(AppError::Evidence)?;
            if event.execution_id() != execution_id {
                return Err(AppError::Evidence);
            }
            encode_execution_event(event).map_err(|_| AppError::Evidence)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let first_sequence = events.first().ok_or(AppError::Evidence)?.sequence;
    let episode_id = first_event.ok_or(AppError::Evidence)?.episode_id();
    window
        .record_sent_batch(episode_id, EventSequence::new(first_sequence), events.len())
        .map_err(|_| AppError::Evidence)?;
    let gripper_receipt = match completion.as_ref() {
        #[cfg(not(feature = "mujoco-worker-shared"))]
        Some(EvidenceCompletion::VerifiedGripper(receipt)) => {
            Some(encode_verified_gripper_receipt(receipt))
        }
        _ => None,
    };
    writer.write(
        stream,
        MessageKind::ExecutionEventBatch,
        correlation,
        &wire::ExecutionEventBatch {
            first_sequence,
            events,
            terminal_receipt,
            non_success_receipt,
            gripper_receipt,
        },
    )?;
    Ok(())
}

fn retain_acknowledgement(
    window: &mut EvidenceWindow<COMPILED_EVIDENCE_MAX>,
    correlation: CorrelationId,
    acknowledgement: EvidenceCredit,
) -> Result<EvidenceStatus, AppError> {
    if acknowledgement.correlation != correlation {
        return Err(AppError::Evidence);
    }
    window
        .acknowledge(
            acknowledgement.episode_id,
            acknowledgement.contiguous_sequence,
        )
        .map_err(|_| AppError::Evidence)?;
    Ok(EvidenceStatus::Retained {
        episode_id: acknowledgement.episode_id,
        contiguous_sequence: acknowledgement.contiguous_sequence,
        outstanding_events: window.outstanding_events(),
    })
}

fn is_parent_loss(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::UnexpectedEof
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::BrokenPipe
            | io::ErrorKind::TimedOut
            | io::ErrorKind::WouldBlock
    )
}

enum WireCommand {
    Discover(CorrelationId),
    Shutdown(CorrelationId),
    Move(CorrelationId, wire::MoveToSkillInvocation, Timestamp),
    Gripper(CorrelationId, GripperInvocationRequest, Timestamp),
    World(
        CorrelationId,
        kinetra_protocol::WorldMoveToInvocationRequest,
        Timestamp,
    ),
    Heartbeat(CorrelationId, wire::SessionHeartbeat, Timestamp),
    Cancel(CorrelationId, wire::CancellationRequest),
    EvidenceAck(CorrelationId, wire::EvidenceAck),
}

#[derive(Clone, Copy)]
pub(crate) struct DiscoveryRequest {
    pub(crate) correlation: CorrelationId,
}

pub(crate) enum CriticalCommand {
    Shutdown { correlation: CorrelationId },
    Cancel { invocation_id: InvocationId },
}

pub(crate) struct MoveRequest {
    pub(crate) correlation: CorrelationId,
    pub(crate) target: PlanarPose,
    pub(crate) max_duration_nanos: u64,
    pub(crate) received_at: Timestamp,
}

#[cfg_attr(feature = "mujoco-worker-shared", allow(dead_code))]
pub(crate) struct GripperRequest {
    pub(crate) correlation: CorrelationId,
    pub(crate) invocation: GripperInvocationRequest,
    pub(crate) received_at: Timestamp,
}

#[cfg_attr(feature = "mujoco-worker-shared", allow(dead_code))]
pub(crate) enum InvocationRequest {
    Move(MoveRequest),
    Gripper(GripperRequest),
}

#[derive(Clone, Copy)]
pub(crate) enum EgressResponse {
    Accepted {
        correlation: CorrelationId,
        invocation_id: InvocationId,
        execution_id: ExecutionId,
    },
    AgentAccepted {
        correlation: CorrelationId,
        accepted: kinetra_protocol::AgentInvocationAccepted,
    },
    AgentReceipt {
        correlation: CorrelationId,
        receipt: kinetra_protocol::AgentInvocationReceipt,
    },
    /// Internal stopped-owner transition, not a wire receipt or parent ACK.
    ControlSettled { correlation: CorrelationId },
    Draining {
        correlation: CorrelationId,
        reason: wire::DrainReason,
    },
    Heartbeat {
        correlation: CorrelationId,
        completed_control_cycles: u64,
    },
}

pub(crate) struct EvidenceEnvelope {
    pub(crate) correlation: CorrelationId,
    pub(crate) execution_id: ExecutionId,
    pub(crate) delta: EvidenceDelta,
    pub(crate) completion: Option<EvidenceCompletion>,
}

pub(crate) enum EvidenceDelta {
    Motion(crate::motion::MotionEventDelta),
    #[cfg(not(feature = "mujoco-worker-shared"))]
    Gripper(crate::gripper::GripperEventDelta),
}

impl EvidenceDelta {
    pub(crate) fn retained(&self) -> &[Option<kinetra_core::ExecutionEvent>] {
        match self {
            Self::Motion(value) => value.retained(),
            #[cfg(not(feature = "mujoco-worker-shared"))]
            Self::Gripper(value) => &value.events[..value.event_count],
        }
    }
}

#[allow(clippy::large_enum_variant)] // Completion crosses a preallocated lane without boxing.
pub(crate) enum EvidenceCompletion {
    VerifiedMotion(kinetra_protocol::VerifiedMotionReceipt),
    #[cfg(not(feature = "mujoco-worker-shared"))]
    VerifiedGripper(kinetra_protocol::VerifiedGripperReceipt),
    Terminal(kinetra_core::ExecutionTerminalReceipt),
}

#[derive(Clone, Copy)]
pub(crate) struct EvidenceCredit {
    pub(crate) correlation: CorrelationId,
    pub(crate) episode_id: EpisodeId,
    pub(crate) contiguous_sequence: EventSequence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EvidenceStatus {
    ControlSettled {
        correlation: CorrelationId,
    },
    InvocationAccepted {
        invocation_id: InvocationId,
    },
    Retained {
        episode_id: EpisodeId,
        contiguous_sequence: EventSequence,
        outstanding_events: usize,
    },
}

pub(crate) enum ProtocolState {
    ControlSettled {
        correlation: CorrelationId,
    },
    Accepted {
        correlation: CorrelationId,
        invocation_id: InvocationId,
    },
}

pub(crate) struct LeaseHeartbeat {
    pub(crate) session_id: SessionId,
    pub(crate) received_at: Timestamp,
}

fn control_timestamp(origin: Instant, clock_id: ClockId) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::new(ClockKind::Monotonic, clock_id),
        u64::try_from(origin.elapsed().as_nanos()).unwrap_or(u64::MAX),
    )
}

fn parse_nonzero_id(bytes: &[u8]) -> Result<u128, AppError> {
    let bytes: [u8; 16] = bytes.try_into().map_err(|_| AppError::ProtocolState)?;
    let value = u128::from_be_bytes(bytes);
    if value == 0 {
        Err(AppError::ProtocolState)
    } else {
        Ok(value)
    }
}

fn decode_target(invocation: &wire::MoveToSkillInvocation) -> Result<PlanarPose, AppError> {
    if invocation.max_duration_nanos < 100_000_000
        || invocation.max_duration_nanos > 5_000_000_000
        || invocation.frame_id.len() != 16
    {
        return Err(AppError::Evidence);
    }
    let frame = u128::from_be_bytes(
        invocation
            .frame_id
            .as_slice()
            .try_into()
            .map_err(|_| AppError::Evidence)?,
    );
    if frame == 0 {
        return Err(AppError::Evidence);
    }
    PlanarPose::new(
        FrameId::from_u128(frame),
        invocation.x_meters,
        invocation.y_meters,
        invocation.yaw_radians,
    )
    .map_err(|_| AppError::Evidence)
}

#[cfg(test)]
mod liveness_tests {
    use std::io::Read;

    use kinetra_core::{RuntimeGenerationId, RuntimeId};
    use kinetra_platform::process::{LaneCapacity, bounded_lane};

    use super::*;

    #[test]
    fn egress_settled_state_is_ordered_internal_and_scoped_without_wire_success() {
        let (worker, mut peer) = UnixStream::pair().expect("private pair");
        peer.set_read_timeout(Some(std::time::Duration::from_secs(2)))
            .expect("finite read");
        let (_discovery, discovery_rx) = one_slot();
        let (mut responses, response_rx) =
            bounded_lane(LaneCapacity::new(3).expect("three transitions"));
        let (evidence, evidence_rx) = one_slot();
        let (_credit, evidence_credit_rx) = one_slot();
        let (evidence_status_tx, mut statuses) =
            bounded_lane(LaneCapacity::new(2).expect("ordered statuses"));
        let (protocol_state_tx, mut states) =
            bounded_lane(LaneCapacity::new(2).expect("ordered ingress state"));
        for response in [
            EgressResponse::Accepted {
                correlation: correlation_id(),
                invocation_id: InvocationId::from_u128(7),
                execution_id: ExecutionId::from_u128(8),
            },
            EgressResponse::ControlSettled {
                correlation: correlation_id(),
            },
            EgressResponse::Draining {
                correlation: correlation_id(),
                reason: wire::DrainReason::BudgetExhausted,
            },
        ] {
            assert!(responses.push(response).is_ok());
        }
        drop(responses);
        drop(evidence);
        let generation = RuntimeGenerationId::new(2).expect("generation");
        let task = spawn_egress(
            worker,
            FrameWriter::new(RuntimeId::new(1).expect("runtime"), generation),
            EgressChannels {
                discovery_rx,
                response_rx,
                evidence_rx,
                evidence_credit_rx,
                evidence_status_tx,
                protocol_state_tx,
                evidence_status_failure: EvidenceStatusFailureSignal::new(),
                capability_digest: CapabilityDigest::from_bytes([3; 32]),
                capability_snapshot: None,
            },
        )
        .expect("egress");
        let mut reader = FrameReader::new(RuntimeId::new(1).expect("runtime"), generation);
        reader
            .read::<wire::InvocationAccepted>(&mut peer, MessageKind::InvocationAccepted)
            .expect("accepted wire frame");
        reader
            .read::<wire::WorkerDraining>(&mut peer, MessageKind::WorkerDraining)
            .expect("no fake receipt or extra wire frame for internal settlement");
        task.join().expect("egress reaped").expect("finite output");
        assert!(matches!(states.pop(), Some(ProtocolState::Accepted { .. })));
        assert!(
            matches!(states.pop(), Some(ProtocolState::ControlSettled { correlation }) if correlation == correlation_id())
        );
        assert!(matches!(
            statuses.pop(),
            Some(EvidenceStatus::InvocationAccepted { .. })
        ));
        assert!(
            matches!(statuses.pop(), Some(EvidenceStatus::ControlSettled { correlation }) if correlation == correlation_id())
        );
        assert!(states.pop().is_none() && statuses.pop().is_none());
    }
    #[test]
    fn producer_exit_preserves_queued_heartbeat_and_final_drain() {
        let (worker, mut peer) = UnixStream::pair().expect("stream pair");
        peer.set_read_timeout(Some(std::time::Duration::from_secs(2)))
            .expect("bounded read");
        let (_discovery_tx, discovery_rx) = one_slot();
        let (mut response_tx, response_rx) = bounded_lane(LaneCapacity::new(3).expect("capacity"));
        let (evidence_tx, evidence_rx) = one_slot();
        let (_credit_tx, evidence_credit_rx) = one_slot();
        let (evidence_status_tx, _status_rx) = one_slot();
        let (protocol_state_tx, _protocol_rx) = one_slot();
        for response in [
            EgressResponse::Accepted {
                correlation: correlation_id(),
                invocation_id: InvocationId::from_u128(7),
                execution_id: ExecutionId::from_u128(8),
            },
            EgressResponse::Heartbeat {
                correlation: correlation_id(),
                completed_control_cycles: 12,
            },
            EgressResponse::Draining {
                correlation: correlation_id(),
                reason: wire::DrainReason::BudgetExhausted,
            },
        ] {
            assert!(
                response_tx.push(response).is_ok(),
                "bounded queued response"
            );
        }
        drop(response_tx);
        drop(evidence_tx);
        let egress = spawn_egress(
            worker,
            FrameWriter::new(runtime_id(), generation_id()),
            EgressChannels {
                discovery_rx,
                response_rx,
                evidence_rx,
                evidence_credit_rx,
                evidence_status_tx,
                protocol_state_tx,
                evidence_status_failure: EvidenceStatusFailureSignal::new(),
                capability_digest: CapabilityDigest::from_bytes([11; 32]),
                capability_snapshot: None,
            },
        )
        .expect("egress");
        egress.join().expect("thread").expect("egress result");
        let mut reader = FrameReader::new(runtime_id(), generation_id());
        for expected in [
            MessageKind::InvocationAccepted,
            MessageKind::WorkerHeartbeat,
            MessageKind::WorkerDraining,
        ] {
            let frame = reader
                .read_with(&mut peer, |header, _| Ok(header.kind()))
                .expect("queued frame survives producer exit");
            assert_eq!(frame, expected);
        }
        let mut byte = [0];
        assert_eq!(peer.read(&mut byte).expect("closed after drain"), 0);
    }

    fn runtime_id() -> RuntimeId {
        RuntimeId::new(1).expect("non-zero runtime")
    }

    fn generation_id() -> RuntimeGenerationId {
        RuntimeGenerationId::new(2).expect("non-zero generation")
    }

    fn correlation_id() -> CorrelationId {
        CorrelationId::new(3).expect("non-zero correlation")
    }

    fn clock_id() -> ClockId {
        ClockId::new(4).expect("non-zero clock")
    }

    fn session_id() -> SessionId {
        SessionId::from_u128(5)
    }

    fn one_slot<T>() -> (LaneProducer<T>, LaneConsumer<T>) {
        bounded_lane(LaneCapacity::new(1).expect("one-slot lane"))
    }

    #[test]
    fn early_egress_error_shuts_down_the_process_boundary() {
        let (liveness_stream, mut peer) = UnixStream::pair().expect("Unix stream pair");
        let result = run_with_egress_liveness_guard(&liveness_stream, || Err(AppError::Evidence));
        assert!(matches!(result, Err(AppError::Evidence)));

        let mut byte = [0_u8; 1];
        assert_eq!(peer.read(&mut byte).expect("peer observes shutdown"), 0);
    }

    #[test]
    fn egress_panic_shuts_down_the_boundary_before_it_is_resumed() {
        let (liveness_stream, mut peer) = UnixStream::pair().expect("Unix stream pair");
        let worker = thread::spawn(move || {
            run_with_egress_liveness_guard(&liveness_stream, || -> Result<(), AppError> {
                panic!("injected egress panic");
            })
        });
        assert!(worker.join().is_err());

        let mut byte = [0_u8; 1];
        assert_eq!(peer.read(&mut byte).expect("peer observes shutdown"), 0);
    }

    #[test]
    fn ordinary_worker_rejects_world_invocation_without_enqueueing_coordinate_motion() {
        let (mut worker, mut parent) = UnixStream::pair().expect("Unix stream pair");
        let request = kinetra_protocol::WorldMoveToInvocationRequest::new(
            kinetra_core::WorldEntityId::from_u128(42),
            kinetra_protocol::MIN_WORLD_DURATION_NANOS,
        )
        .expect("entity request");
        FrameWriter::new(runtime_id(), generation_id())
            .write(
                &mut parent,
                MessageKind::WorldMoveToSkillInvocation,
                correlation_id(),
                &kinetra_protocol::encode_world_invocation(request),
            )
            .expect("actual separate World frame");
        let (mut critical_tx, mut critical_rx) = one_slot();
        let (mut lease_tx, _lease_rx) = one_slot();
        let (mut discovery_tx, _discovery_rx) = one_slot();
        let (mut invocation_tx, mut invocation_rx) = one_slot();
        let (mut evidence_credit_tx, _evidence_credit_rx) = one_slot();
        let (_protocol_state_tx, mut protocol_state_rx) = one_slot();
        let result = ingress_loop(
            &mut worker,
            &mut FrameReader::new(runtime_id(), generation_id()),
            &mut critical_tx,
            &mut lease_tx,
            &mut discovery_tx,
            &mut invocation_tx,
            &mut evidence_credit_tx,
            &mut protocol_state_rx,
            session_id(),
            clock_id(),
            Instant::now(),
        );
        assert!(matches!(
            result,
            Err(AppError::Protocol(FrameIoError::UnexpectedKind {
                actual: MessageKind::WorldMoveToSkillInvocation,
                ..
            }))
        ));
        assert!(invocation_rx.pop().is_none());
        assert!(critical_rx.pop().is_none());
    }

    #[test]
    fn full_critical_lane_fails_ingress_without_waiting_or_overwriting() {
        let (mut worker, mut parent) = UnixStream::pair().expect("Unix stream pair");
        let mut writer = FrameWriter::new(runtime_id(), generation_id());
        writer
            .write(
                &mut parent,
                MessageKind::GracefulShutdown,
                correlation_id(),
                &wire::GracefulShutdown {},
            )
            .expect("bounded shutdown frame");

        let (mut critical_tx, _critical_rx) = one_slot();
        assert!(
            critical_tx
                .push(CriticalCommand::Shutdown {
                    correlation: CorrelationId::new(6).expect("non-zero correlation"),
                })
                .is_ok(),
            "prefill critical lane"
        );
        let (mut lease_tx, _lease_rx) = one_slot();
        let (mut discovery_tx, _discovery_rx) = one_slot();
        let (mut invocation_tx, _invocation_rx) = one_slot();
        let (mut evidence_credit_tx, _evidence_credit_rx) = one_slot();
        let (_protocol_state_tx, mut protocol_state_rx) = one_slot();
        let mut reader = FrameReader::new(runtime_id(), generation_id());

        let result = ingress_loop(
            &mut worker,
            &mut reader,
            &mut critical_tx,
            &mut lease_tx,
            &mut discovery_tx,
            &mut invocation_tx,
            &mut evidence_credit_tx,
            &mut protocol_state_rx,
            session_id(),
            clock_id(),
            Instant::now(),
        );
        assert!(matches!(result, Err(AppError::LaneFull)));
    }

    #[test]
    fn full_discovery_lane_fails_ingress_without_waiting_or_overwriting() {
        let (mut worker, mut parent) = UnixStream::pair().expect("Unix stream pair");
        let mut writer = FrameWriter::new(runtime_id(), generation_id());
        writer
            .write(
                &mut parent,
                MessageKind::DiscoveryRequest,
                correlation_id(),
                &wire::DiscoveryRequest {},
            )
            .expect("bounded discovery frame");

        let (mut critical_tx, _critical_rx) = one_slot();
        let (mut lease_tx, _lease_rx) = one_slot();
        let (mut discovery_tx, mut discovery_rx) = one_slot();
        let pending = DiscoveryRequest {
            correlation: CorrelationId::new(6).expect("non-zero correlation"),
        };
        assert!(discovery_tx.push(pending).is_ok(), "prefill discovery lane");
        let (mut invocation_tx, _invocation_rx) = one_slot();
        let (mut evidence_credit_tx, _evidence_credit_rx) = one_slot();
        let (_protocol_state_tx, mut protocol_state_rx) = one_slot();
        let mut reader = FrameReader::new(runtime_id(), generation_id());

        let result = ingress_loop(
            &mut worker,
            &mut reader,
            &mut critical_tx,
            &mut lease_tx,
            &mut discovery_tx,
            &mut invocation_tx,
            &mut evidence_credit_tx,
            &mut protocol_state_rx,
            session_id(),
            clock_id(),
            Instant::now(),
        );
        assert!(matches!(result, Err(AppError::LaneFull)));
        assert_eq!(
            discovery_rx.pop().map(|request| request.correlation),
            Some(pending.correlation)
        );
    }

    #[test]
    fn move_before_discovery_is_rejected_without_reaching_control() {
        let (mut worker, mut parent) = UnixStream::pair().expect("Unix stream pair");
        let mut writer = FrameWriter::new(runtime_id(), generation_id());
        writer
            .write(
                &mut parent,
                MessageKind::MoveToSkillInvocation,
                correlation_id(),
                &wire::MoveToSkillInvocation {
                    x_meters: 0.25,
                    y_meters: 0.0,
                    yaw_radians: 0.0,
                    max_duration_nanos: 2_000_000_000,
                    frame_id: FrameId::from_u128(2).as_u128().to_be_bytes().to_vec(),
                },
            )
            .expect("move frame");

        let (mut critical_tx, _critical_rx) = one_slot();
        let (mut lease_tx, _lease_rx) = one_slot();
        let (mut discovery_tx, _discovery_rx) = one_slot();
        let (mut invocation_tx, mut invocation_rx) = one_slot();
        let (mut evidence_credit_tx, _evidence_credit_rx) = one_slot();
        let (_protocol_state_tx, mut protocol_state_rx) = one_slot();
        let mut reader = FrameReader::new(runtime_id(), generation_id());

        let result = ingress_loop(
            &mut worker,
            &mut reader,
            &mut critical_tx,
            &mut lease_tx,
            &mut discovery_tx,
            &mut invocation_tx,
            &mut evidence_credit_tx,
            &mut protocol_state_rx,
            session_id(),
            clock_id(),
            Instant::now(),
        );
        assert!(matches!(result, Err(AppError::ProtocolState)));
        assert!(invocation_rx.pop().is_none());
    }

    #[test]
    fn duplicate_discovery_is_rejected_without_overwriting_first_request() {
        let (mut worker, mut parent) = UnixStream::pair().expect("Unix stream pair");
        let mut writer = FrameWriter::new(runtime_id(), generation_id());
        for correlation in [correlation_id(), CorrelationId::new(6).expect("non-zero")] {
            writer
                .write(
                    &mut parent,
                    MessageKind::DiscoveryRequest,
                    correlation,
                    &wire::DiscoveryRequest {},
                )
                .expect("discovery frame");
        }

        let (mut critical_tx, _critical_rx) = one_slot();
        let (mut lease_tx, _lease_rx) = one_slot();
        let (mut discovery_tx, mut discovery_rx) = one_slot();
        let (mut invocation_tx, _invocation_rx) = one_slot();
        let (mut evidence_credit_tx, _evidence_credit_rx) = one_slot();
        let (_protocol_state_tx, mut protocol_state_rx) = one_slot();
        let mut reader = FrameReader::new(runtime_id(), generation_id());

        let result = ingress_loop(
            &mut worker,
            &mut reader,
            &mut critical_tx,
            &mut lease_tx,
            &mut discovery_tx,
            &mut invocation_tx,
            &mut evidence_credit_tx,
            &mut protocol_state_rx,
            session_id(),
            clock_id(),
            Instant::now(),
        );
        assert!(matches!(result, Err(AppError::ProtocolState)));
        assert_eq!(
            discovery_rx.pop().map(|request| request.correlation),
            Some(correlation_id())
        );
        assert!(discovery_rx.pop().is_none());
    }

    #[test]
    fn full_lease_lane_fails_ingress_after_exact_acceptance_binding() {
        let (mut worker, mut parent) = UnixStream::pair().expect("Unix stream pair");
        let mut writer = FrameWriter::new(runtime_id(), generation_id());
        writer
            .write(
                &mut parent,
                MessageKind::SessionHeartbeat,
                correlation_id(),
                &wire::SessionHeartbeat {
                    session_id: session_id().as_u128().to_be_bytes().to_vec(),
                },
            )
            .expect("bounded heartbeat frame");

        let (mut critical_tx, _critical_rx) = one_slot();
        let (mut lease_tx, _lease_rx) = one_slot();
        let (mut discovery_tx, _discovery_rx) = one_slot();
        assert!(
            lease_tx
                .push(LeaseHeartbeat {
                    session_id: session_id(),
                    received_at: control_timestamp(Instant::now(), clock_id()),
                })
                .is_ok(),
            "prefill lease lane"
        );
        let (mut invocation_tx, _invocation_rx) = one_slot();
        let (mut evidence_credit_tx, _evidence_credit_rx) = one_slot();
        let (mut protocol_state_tx, mut protocol_state_rx) = one_slot();
        assert!(
            protocol_state_tx
                .push(ProtocolState::Accepted {
                    correlation: correlation_id(),
                    invocation_id: InvocationId::from_u128(7),
                })
                .is_ok(),
            "publish exact acceptance"
        );
        let mut reader = FrameReader::new(runtime_id(), generation_id());

        let result = ingress_loop(
            &mut worker,
            &mut reader,
            &mut critical_tx,
            &mut lease_tx,
            &mut discovery_tx,
            &mut invocation_tx,
            &mut evidence_credit_tx,
            &mut protocol_state_rx,
            session_id(),
            clock_id(),
            Instant::now(),
        );
        assert!(matches!(result, Err(AppError::LaneFull)));
    }

    #[test]
    fn full_evidence_credit_lane_fails_ingress_without_releasing_credit() {
        let (mut worker, mut parent) = UnixStream::pair().expect("Unix stream pair");
        let mut writer = FrameWriter::new(runtime_id(), generation_id());
        let episode_id = EpisodeId::from_u128(9);
        writer
            .write(
                &mut parent,
                MessageKind::EvidenceAck,
                correlation_id(),
                &wire::EvidenceAck {
                    contiguous_sequence: 0,
                    episode_id: episode_id.as_u128().to_be_bytes().to_vec(),
                },
            )
            .expect("bounded evidence acknowledgement");

        let (mut critical_tx, _critical_rx) = one_slot();
        let (mut lease_tx, _lease_rx) = one_slot();
        let (mut discovery_tx, _discovery_rx) = one_slot();
        let (mut invocation_tx, _invocation_rx) = one_slot();
        let (mut evidence_credit_tx, _evidence_credit_rx) = one_slot();
        assert!(
            evidence_credit_tx
                .push(EvidenceCredit {
                    correlation: correlation_id(),
                    episode_id,
                    contiguous_sequence: EventSequence::FIRST,
                })
                .is_ok(),
            "prefill evidence-credit lane"
        );
        let (mut protocol_state_tx, mut protocol_state_rx) = one_slot();
        assert!(
            protocol_state_tx
                .push(ProtocolState::Accepted {
                    correlation: correlation_id(),
                    invocation_id: InvocationId::from_u128(7),
                })
                .is_ok(),
            "publish exact acceptance"
        );
        let mut reader = FrameReader::new(runtime_id(), generation_id());

        let result = ingress_loop(
            &mut worker,
            &mut reader,
            &mut critical_tx,
            &mut lease_tx,
            &mut discovery_tx,
            &mut invocation_tx,
            &mut evidence_credit_tx,
            &mut protocol_state_rx,
            session_id(),
            clock_id(),
            Instant::now(),
        );
        assert!(matches!(result, Err(AppError::LaneFull)));
    }

    #[test]
    fn abandoned_evidence_status_lane_fails_egress_and_closes_boundary() {
        let (worker, mut peer) = UnixStream::pair().expect("Unix stream pair");
        let writer = FrameWriter::new(runtime_id(), generation_id());
        let (_discovery_tx, discovery_rx) = one_slot();
        let (mut response_tx, response_rx) = one_slot();
        let (_evidence_tx, evidence_rx) = one_slot();
        let (_evidence_credit_tx, evidence_credit_rx) = one_slot();
        let (evidence_status_tx, evidence_status_rx) = one_slot();
        drop(evidence_status_rx);
        let (protocol_state_tx, _protocol_state_rx) = one_slot();
        let evidence_status_failure = EvidenceStatusFailureSignal::new();
        assert!(
            response_tx
                .push(EgressResponse::Accepted {
                    correlation: correlation_id(),
                    invocation_id: InvocationId::from_u128(7),
                    execution_id: ExecutionId::from_u128(8),
                })
                .is_ok(),
            "publish acceptance response"
        );

        let egress = spawn_egress(
            worker,
            writer,
            EgressChannels {
                discovery_rx,
                response_rx,
                evidence_rx,
                evidence_credit_rx,
                evidence_status_tx,
                protocol_state_tx,
                evidence_status_failure,
                capability_digest: CapabilityDigest::from_bytes([11; 32]),
                capability_snapshot: None,
            },
        )
        .expect("spawn egress owner");
        assert!(matches!(
            egress.join().expect("egress does not panic"),
            Err(AppError::LaneAbandoned)
        ));

        let mut bytes = Vec::new();
        peer.read_to_end(&mut bytes)
            .expect("peer reaches EOF after bounded acceptance bytes");
        assert!(!bytes.is_empty());
    }

    #[test]
    fn full_evidence_status_lane_fails_egress_without_overwrite() {
        let (worker, mut peer) = UnixStream::pair().expect("Unix stream pair");
        let writer = FrameWriter::new(runtime_id(), generation_id());
        let (_discovery_tx, discovery_rx) = one_slot();
        let (mut response_tx, response_rx) = one_slot();
        let (_evidence_tx, evidence_rx) = one_slot();
        let (_evidence_credit_tx, evidence_credit_rx) = one_slot();
        let (mut evidence_status_tx, _evidence_status_rx) = one_slot();
        assert!(
            evidence_status_tx
                .push(EvidenceStatus::Retained {
                    episode_id: EpisodeId::from_u128(9),
                    contiguous_sequence: EventSequence::FIRST,
                    outstanding_events: 0,
                })
                .is_ok(),
            "prefill evidence-status lane"
        );
        let (protocol_state_tx, _protocol_state_rx) = one_slot();
        let evidence_status_failure = EvidenceStatusFailureSignal::new();
        assert!(
            response_tx
                .push(EgressResponse::Accepted {
                    correlation: correlation_id(),
                    invocation_id: InvocationId::from_u128(7),
                    execution_id: ExecutionId::from_u128(8),
                })
                .is_ok(),
            "publish acceptance response"
        );

        let egress = spawn_egress(
            worker,
            writer,
            EgressChannels {
                discovery_rx,
                response_rx,
                evidence_rx,
                evidence_credit_rx,
                evidence_status_tx,
                protocol_state_tx,
                evidence_status_failure,
                capability_digest: CapabilityDigest::from_bytes([11; 32]),
                capability_snapshot: None,
            },
        )
        .expect("spawn egress owner");
        assert!(matches!(
            egress.join().expect("egress does not panic"),
            Err(AppError::LaneFull)
        ));

        let mut bytes = Vec::new();
        peer.read_to_end(&mut bytes)
            .expect("peer reaches EOF after bounded acceptance bytes");
        assert!(!bytes.is_empty());
    }

    #[test]
    fn full_retention_status_latches_recording_failure_without_overwrite() {
        let (mut evidence_status_tx, mut evidence_status_rx) = one_slot();
        let pending = EvidenceStatus::InvocationAccepted {
            invocation_id: InvocationId::from_u128(7),
        };
        assert!(evidence_status_tx.push(pending).is_ok());
        let failure = EvidenceStatusFailureSignal::new();

        let result = publish_retention_status(
            &mut evidence_status_tx,
            EvidenceStatus::Retained {
                episode_id: EpisodeId::from_u128(9),
                contiguous_sequence: EventSequence::FIRST,
                outstanding_events: 0,
            },
            &failure,
        );

        assert!(matches!(result, Err(AppError::LaneFull)));
        assert!(failure.publication_failed());
        assert_eq!(evidence_status_rx.pop(), Some(pending));
        assert_eq!(evidence_status_rx.pop(), None);
    }
}
