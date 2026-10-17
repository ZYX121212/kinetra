use std::{
    os::unix::net::UnixStream,
    sync::mpsc::{Receiver, TryRecvError},
    time::Instant,
};

use kinetra_core::{CorrelationId, GripperIntent, InvocationId};
use kinetra_protocol::{FrameWriter, MessageKind, wire};

use super::{
    INVOCATION_ACCEPT_TIMEOUT, INVOCATION_POLL, InvocationContext, PendingInvocationRequest,
    send_shutdown_request,
};
use crate::process::{
    InvocationError, SupervisedExecutionReceipt, SupervisedGripperExecutionReceipt,
    SupervisedInvocationOutcome, SupervisedTerminationReceipt,
    evidence::MonitorProgress,
    reader::ParentReader,
    session::{CancellationSignal, MonitorCommand},
    validation::{
        EvidenceBatchAccumulator, ParentInbound, WorkerHeartbeatDeadline, accept_parent_invocation,
        acknowledge_retained_batch, begin_parent_gripper_invocation, begin_parent_invocation,
    },
};

#[expect(
    clippy::too_many_lines,
    reason = "the one-reader invocation transaction keeps sequence, heartbeat, cancellation, ACK, and terminal ordering visible"
)]
pub(super) fn parent_invoke(
    stream: &mut UnixStream,
    inbound: &ParentReader,
    writer: &mut FrameWriter,
    commands: &Receiver<MonitorCommand>,
    progress: &mut MonitorProgress,
    context: InvocationContext,
    request: &PendingInvocationRequest,
) -> Result<InvocationResolution, InvocationError> {
    begin_parent_invocation(
        stream,
        writer,
        context.correlation,
        request.target,
        request.max_duration_nanos,
    )?;
    progress.record_outbound()?;
    progress.last_correlation = context.correlation;
    let shutdown_correlation =
        CorrelationId::new(3).expect("shutdown following invocation is non-zero");
    let mut shutdown_requested = false;
    let accept_deadline = Instant::now() + INVOCATION_ACCEPT_TIMEOUT;
    let accepted = loop {
        if !shutdown_requested && shutdown_is_queued(commands) {
            send_shutdown_request(stream, writer, progress, shutdown_correlation)?;
            shutdown_requested = true;
        }
        let remaining = accept_deadline
            .checked_duration_since(Instant::now())
            .filter(|remaining| !remaining.is_zero())
            .ok_or(InvocationError::AcceptanceTimeout)?;
        let Some(received) = inbound.receive(remaining.min(INVOCATION_POLL))? else {
            continue;
        };
        match received {
            ParentInbound::InvocationAccepted(accepted) => break accepted,
            ParentInbound::WorkerDraining(received)
                if shutdown_requested
                    && received.header.correlation_id() == shutdown_correlation =>
            {
                if received.body.reason != wire::DrainReason::Requested as i32 {
                    return Err(InvocationError::InvalidEvidence);
                }
                progress.record_inbound()?;
                return Ok(InvocationResolution::DrainedBeforeAcceptance {
                    shutdown_correlation,
                });
            }
            ParentInbound::Evidence(_)
            | ParentInbound::Heartbeat(_)
            | ParentInbound::AgentAccepted(_)
            | ParentInbound::AgentReceipt(_)
            | ParentInbound::WorkerDraining(_) => {
                return Err(InvocationError::InvalidEvidence);
            }
        }
    };
    let (invocation_id, execution_id) = accept_parent_invocation(&accepted, context.correlation)?;
    progress.record_inbound()?;
    progress.active = Some(execution_id);
    progress.last_correlation = context.correlation;
    let mut evidence = EvidenceBatchAccumulator::new();
    let mut heartbeat = WorkerHeartbeatDeadline::new(Instant::now());
    let mut cancellation_open = true;
    let mut caller_cancellation_sent = false;
    loop {
        if !shutdown_requested && shutdown_is_queued(commands) {
            send_shutdown_request(stream, writer, progress, shutdown_correlation)?;
            shutdown_requested = true;
        }
        if cancellation_open && !shutdown_requested {
            cancellation_open = send_queued_cancellation(
                stream,
                writer,
                progress,
                context.correlation,
                invocation_id,
                &request.cancellation,
                &mut caller_cancellation_sent,
            )?;
        }
        let remaining = heartbeat.remaining(Instant::now())?;
        let Some(received) = inbound.receive(remaining.min(INVOCATION_POLL))? else {
            continue;
        };
        let batch = match received {
            ParentInbound::Evidence(batch) => *batch,
            ParentInbound::Heartbeat(received) => {
                if received.header.correlation_id() != context.correlation {
                    return Err(InvocationError::InvalidEvidence);
                }
                heartbeat.observe(received.body.completed_control_cycles, Instant::now())?;
                progress.record_inbound()?;
                progress.last_worker_heartbeat_cycles =
                    Some(received.body.completed_control_cycles);
                writer.write(
                    stream,
                    MessageKind::SessionHeartbeat,
                    context.correlation,
                    &wire::SessionHeartbeat {
                        session_id: context.worker_session_id.as_u128().to_be_bytes().to_vec(),
                    },
                )?;
                progress.record_outbound()?;
                continue;
            }
            ParentInbound::InvocationAccepted(_)
            | ParentInbound::AgentAccepted(_)
            | ParentInbound::AgentReceipt(_)
            | ParentInbound::WorkerDraining(_) => {
                return Err(InvocationError::InvalidEvidence);
            }
        };
        if batch.header.correlation_id() != context.correlation {
            return Err(InvocationError::InvalidEvidence);
        }
        progress.record_inbound()?;
        let retained_batch = evidence.retain(
            batch.body,
            execution_id,
            context.worker_control_clock_id,
            context.worker_simulation_clock_id,
        )?;
        progress.last_event = Some(retained_batch.final_sequence);
        if let Some(wire_receipt) = retained_batch.terminal_receipt {
            let receipt = evidence.validate_receipt(
                invocation_id,
                execution_id,
                request.target,
                wire_receipt,
            )?;
            acknowledge_retained_batch(
                stream,
                writer,
                context.correlation,
                evidence.episode_id()?,
                retained_batch.final_sequence,
            )?;
            progress.record_outbound()?;
            progress.last_ack = Some(retained_batch.final_sequence);
            return Ok(InvocationResolution::Completed {
                completed: CompletedInvocation {
                    outcome: SupervisedInvocationOutcome::Verified(Box::new(
                        SupervisedExecutionReceipt {
                            runtime_id: context.identity.runtime_id,
                            generation_id: context.identity.generation_id,
                            invocation_id,
                            execution_id,
                            events: evidence.retained,
                            receipt,
                            stream_complete: true,
                        },
                    )),
                },
                shutdown_correlation: shutdown_requested.then_some(shutdown_correlation),
            });
        }
        if let Some(wire_receipt) = retained_batch.non_success {
            let receipt = evidence.validate_terminal_receipt(
                invocation_id,
                execution_id,
                request.target,
                wire_receipt,
                caller_cancellation_sent,
                shutdown_requested,
            )?;
            acknowledge_retained_batch(
                stream,
                writer,
                context.correlation,
                evidence.episode_id()?,
                retained_batch.final_sequence,
            )?;
            progress.record_outbound()?;
            progress.retain_acknowledged(&evidence.retained, retained_batch.final_sequence);
            return Ok(InvocationResolution::Completed {
                completed: CompletedInvocation {
                    outcome: SupervisedInvocationOutcome::Terminated(Box::new(
                        SupervisedTerminationReceipt {
                            runtime_id: context.identity.runtime_id,
                            generation_id: context.identity.generation_id,
                            invocation_id,
                            execution_id,
                            events: evidence.retained,
                            receipt,
                            stream_complete: true,
                        },
                    )),
                },
                shutdown_correlation: shutdown_requested.then_some(shutdown_correlation),
            });
        }
        acknowledge_retained_batch(
            stream,
            writer,
            context.correlation,
            evidence.episode_id()?,
            retained_batch.final_sequence,
        )?;
        progress.record_outbound()?;
        progress.retain_acknowledged(&evidence.retained, retained_batch.final_sequence);
    }
}

#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "the gripper transaction keeps bounded evidence, heartbeat, cancellation, ACK, and terminal ordering explicit"
)]
pub(super) fn parent_invoke_gripper(
    stream: &mut UnixStream,
    inbound: &ParentReader,
    writer: &mut FrameWriter,
    commands: &Receiver<MonitorCommand>,
    progress: &mut MonitorProgress,
    context: InvocationContext,
    intent: GripperIntent,
    max_duration_nanos: u64,
    cancellation: &Receiver<CancellationSignal>,
) -> Result<InvocationResolution, InvocationError> {
    begin_parent_gripper_invocation(
        stream,
        writer,
        context.correlation,
        intent,
        max_duration_nanos,
    )?;
    progress.record_outbound()?;
    progress.last_correlation = context.correlation;
    let shutdown_correlation =
        CorrelationId::new(3).expect("shutdown following invocation is non-zero");
    let mut shutdown_requested = false;
    let accept_deadline = Instant::now() + INVOCATION_ACCEPT_TIMEOUT;
    let accepted = loop {
        if !shutdown_requested && shutdown_is_queued(commands) {
            send_shutdown_request(stream, writer, progress, shutdown_correlation)?;
            shutdown_requested = true;
        }
        let remaining = accept_deadline
            .checked_duration_since(Instant::now())
            .filter(|remaining| !remaining.is_zero())
            .ok_or(InvocationError::AcceptanceTimeout)?;
        let Some(received) = inbound.receive(remaining.min(INVOCATION_POLL))? else {
            continue;
        };
        match received {
            ParentInbound::InvocationAccepted(accepted) => break accepted,
            ParentInbound::WorkerDraining(received)
                if shutdown_requested
                    && received.header.correlation_id() == shutdown_correlation =>
            {
                if received.body.reason != wire::DrainReason::Requested as i32 {
                    return Err(InvocationError::InvalidEvidence);
                }
                progress.record_inbound()?;
                return Ok(InvocationResolution::DrainedBeforeAcceptance {
                    shutdown_correlation,
                });
            }
            ParentInbound::Evidence(_)
            | ParentInbound::Heartbeat(_)
            | ParentInbound::AgentAccepted(_)
            | ParentInbound::AgentReceipt(_)
            | ParentInbound::WorkerDraining(_) => {
                return Err(InvocationError::InvalidEvidence);
            }
        }
    };
    let (invocation_id, execution_id) = accept_parent_invocation(&accepted, context.correlation)?;
    progress.record_inbound()?;
    progress.active = Some(execution_id);
    progress.last_correlation = context.correlation;
    let mut evidence = EvidenceBatchAccumulator::new();
    let mut heartbeat = WorkerHeartbeatDeadline::new(Instant::now());
    let mut cancellation_open = true;
    let mut caller_cancellation_sent = false;
    loop {
        if !shutdown_requested && shutdown_is_queued(commands) {
            send_shutdown_request(stream, writer, progress, shutdown_correlation)?;
            shutdown_requested = true;
        }
        if cancellation_open && !shutdown_requested {
            cancellation_open = send_queued_cancellation(
                stream,
                writer,
                progress,
                context.correlation,
                invocation_id,
                cancellation,
                &mut caller_cancellation_sent,
            )?;
        }
        let remaining = heartbeat.remaining(Instant::now())?;
        let Some(received) = inbound.receive(remaining.min(INVOCATION_POLL))? else {
            continue;
        };
        let batch = match received {
            ParentInbound::Evidence(batch) => *batch,
            ParentInbound::Heartbeat(received) => {
                if received.header.correlation_id() != context.correlation {
                    return Err(InvocationError::InvalidEvidence);
                }
                heartbeat.observe(received.body.completed_control_cycles, Instant::now())?;
                progress.record_inbound()?;
                progress.last_worker_heartbeat_cycles =
                    Some(received.body.completed_control_cycles);
                writer.write(
                    stream,
                    MessageKind::SessionHeartbeat,
                    context.correlation,
                    &wire::SessionHeartbeat {
                        session_id: context.worker_session_id.as_u128().to_be_bytes().to_vec(),
                    },
                )?;
                progress.record_outbound()?;
                continue;
            }
            ParentInbound::InvocationAccepted(_)
            | ParentInbound::AgentAccepted(_)
            | ParentInbound::AgentReceipt(_)
            | ParentInbound::WorkerDraining(_) => {
                return Err(InvocationError::InvalidEvidence);
            }
        };
        if batch.header.correlation_id() != context.correlation {
            return Err(InvocationError::InvalidEvidence);
        }
        progress.record_inbound()?;
        let retained_batch = evidence.retain_gripper(
            batch.body,
            execution_id,
            context.worker_control_clock_id,
            context.worker_simulation_clock_id,
        )?;
        progress.last_event = Some(retained_batch.final_sequence);
        if let Some(wire_receipt) = retained_batch.gripper_receipt {
            let receipt = evidence.validate_gripper_receipt(
                execution_id,
                context.worker_session_id,
                max_duration_nanos,
                intent,
                wire_receipt,
            )?;
            acknowledge_retained_batch(
                stream,
                writer,
                context.correlation,
                evidence.episode_id()?,
                retained_batch.final_sequence,
            )?;
            progress.record_outbound()?;
            progress.retain_acknowledged(&evidence.retained, retained_batch.final_sequence);
            return Ok(InvocationResolution::Completed {
                completed: CompletedInvocation {
                    outcome: SupervisedInvocationOutcome::VerifiedGripper(Box::new(
                        SupervisedGripperExecutionReceipt {
                            runtime_id: context.identity.runtime_id,
                            generation_id: context.identity.generation_id,
                            invocation_id,
                            execution_id,
                            events: evidence.retained,
                            receipt,
                            stream_complete: true,
                        },
                    )),
                },
                shutdown_correlation: shutdown_requested.then_some(shutdown_correlation),
            });
        }
        if let Some(wire_receipt) = retained_batch.non_success {
            let receipt = evidence.validate_gripper_terminal_receipt(
                execution_id,
                context.worker_session_id,
                max_duration_nanos,
                wire_receipt,
                caller_cancellation_sent,
                shutdown_requested,
            )?;
            acknowledge_retained_batch(
                stream,
                writer,
                context.correlation,
                evidence.episode_id()?,
                retained_batch.final_sequence,
            )?;
            progress.record_outbound()?;
            progress.retain_acknowledged(&evidence.retained, retained_batch.final_sequence);
            return Ok(InvocationResolution::Completed {
                completed: CompletedInvocation {
                    outcome: SupervisedInvocationOutcome::Terminated(Box::new(
                        SupervisedTerminationReceipt {
                            runtime_id: context.identity.runtime_id,
                            generation_id: context.identity.generation_id,
                            invocation_id,
                            execution_id,
                            events: evidence.retained,
                            receipt,
                            stream_complete: true,
                        },
                    )),
                },
                shutdown_correlation: shutdown_requested.then_some(shutdown_correlation),
            });
        }
        acknowledge_retained_batch(
            stream,
            writer,
            context.correlation,
            evidence.episode_id()?,
            retained_batch.final_sequence,
        )?;
        progress.record_outbound()?;
        progress.retain_acknowledged(&evidence.retained, retained_batch.final_sequence);
    }
}

pub(super) enum InvocationResolution {
    Completed {
        completed: CompletedInvocation,
        shutdown_correlation: Option<CorrelationId>,
    },
    DrainedBeforeAcceptance {
        shutdown_correlation: CorrelationId,
    },
}

pub(super) struct CompletedInvocation {
    pub(super) outcome: SupervisedInvocationOutcome,
}

pub(super) fn send_queued_cancellation(
    stream: &mut UnixStream,
    writer: &mut FrameWriter,
    progress: &mut MonitorProgress,
    correlation: CorrelationId,
    invocation_id: InvocationId,
    cancellation: &Receiver<CancellationSignal>,
    caller_cancellation_sent: &mut bool,
) -> Result<bool, InvocationError> {
    match cancellation.try_recv() {
        Ok(CancellationSignal::CallerRequested) => {
            writer.write(
                stream,
                MessageKind::CancellationRequest,
                correlation,
                &wire::CancellationRequest {
                    invocation_id: invocation_id.as_u128().to_be_bytes().to_vec(),
                },
            )?;
            progress.record_outbound()?;
            *caller_cancellation_sent = true;
            Ok(false)
        }
        Err(TryRecvError::Empty) => Ok(true),
        Err(TryRecvError::Disconnected) => Ok(false),
    }
}

pub(super) fn shutdown_is_queued(commands: &Receiver<MonitorCommand>) -> bool {
    match commands.try_recv() {
        Ok(MonitorCommand::Shutdown) | Err(TryRecvError::Disconnected) => true,
        Ok(MonitorCommand::Invoke { reply, .. }) => {
            let _ = reply.try_send(Err(InvocationError::Busy));
            false
        }
        Ok(
            MonitorCommand::InvokeWorld { reply, .. }
            | MonitorCommand::InvokeAgentWorld { reply, .. },
        ) => {
            let _ = reply.try_send(Err(InvocationError::Busy));
            false
        }
        Ok(MonitorCommand::InvokeGripper { reply, .. }) => {
            let _ = reply.try_send(Err(InvocationError::Busy));
            false
        }
        #[cfg(test)]
        Ok(MonitorCommand::InjectPanic) => panic!("injected monitor panic"),
        #[cfg(test)]
        Ok(MonitorCommand::InjectIndeterminate) => false,
        Err(TryRecvError::Empty) => false,
    }
}
