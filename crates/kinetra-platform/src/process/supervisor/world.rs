//! Ordinary parent monitoring of the finite visual simulation transaction.
use super::invocation::{
    CompletedInvocation, InvocationResolution, send_queued_cancellation, shutdown_is_queued,
};
use super::{INVOCATION_ACCEPT_TIMEOUT, INVOCATION_POLL, MonitorBundle, MonitorProgress};
use crate::process::{
    InvocationError, SupervisedExecutionReceipt, SupervisedInvocationOutcome,
    SupervisedTerminationReceipt, WorldSessionCallExpectation, WorldSessionOutcomeEvidenceReceiver,
    WorldSessionOutcomeReceipt, WorldSessionStopPolicy,
    session::CancellationSignal,
    validation::{ParentInbound, accept_parent_invocation, acknowledge_retained_batch},
};
use kinetra_core::{
    AuthorityId, CapabilityId, CorrelationId, DeviceId, ExecutionId, FrameId, IntentId,
    InvocationId, PermitUseLimit, PrincipalId, SkillId, SkillRevision,
};
use kinetra_protocol::{
    MessageKind, WorldMoveToInvocationRequest, WorldSessionPreparation, encode_world_invocation,
    wire,
};
use std::{
    fs::File,
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};

#[path = "world_agent.rs"]
mod agent;

const HEARTBEAT_PERIOD: Duration = Duration::from_millis(100);
// Parent waiting includes bounded acceptance, physical task, stopped archive and
// delivery. It never extends child source/task/grant/lease/delivery deadlines.
const TRANSACTION_OVERHEAD: Duration = Duration::from_secs(7);

pub(super) fn invoke(
    bundle: &mut MonitorBundle,
    progress: &mut MonitorProgress,
    correlation: CorrelationId,
    request: WorldMoveToInvocationRequest,
    cancellation: &Receiver<CancellationSignal>,
) -> Result<InvocationResolution, InvocationError> {
    invoke_transaction(bundle, progress, correlation, request, cancellation, None)
}

pub(super) fn invoke_agent(
    bundle: &mut MonitorBundle,
    progress: &mut MonitorProgress,
    request: &kinetra_protocol::AgentInvocationRequest,
    cancellation: &Receiver<CancellationSignal>,
    public: &std::sync::mpsc::SyncSender<(
        kinetra_protocol::AgentInvocationAccepted,
        kinetra_protocol::AgentInvocationReceipt,
    )>,
) -> Result<InvocationResolution, InvocationError> {
    let kinetra_protocol::AgentInvocationArguments::WorldMoveTo(selection) = request.arguments()
    else {
        return Err(InvocationError::InvalidRequest);
    };
    let duration = request
        .deadline()
        .checked_duration_since(request.requested_at())
        .map_err(|_| InvocationError::InvalidRequest)?;
    let entity = WorldMoveToInvocationRequest::new(
        selection.record().entity_id(),
        u64::try_from(duration.as_nanos()).map_err(|_| InvocationError::InvalidRequest)?,
    )
    .map_err(|_| InvocationError::InvalidRequest)?;
    invoke_transaction(
        bundle,
        progress,
        request.correlation_id(),
        entity,
        cancellation,
        Some((request, public)),
    )
}

type PublicCall<'a> = (
    &'a kinetra_protocol::AgentInvocationRequest,
    &'a std::sync::mpsc::SyncSender<(
        kinetra_protocol::AgentInvocationAccepted,
        kinetra_protocol::AgentInvocationReceipt,
    )>,
);

#[expect(
    clippy::too_many_lines,
    reason = "one original physical transaction keeps independent scope, lifecycle, retention and exact ACK ordering visible"
)]
fn invoke_transaction(
    bundle: &mut MonitorBundle,
    progress: &mut MonitorProgress,
    correlation: CorrelationId,
    request: WorldMoveToInvocationRequest,
    cancellation: &Receiver<CancellationSignal>,
    public: Option<PublicCall<'_>>,
) -> Result<InvocationResolution, InvocationError> {
    let launch = bundle
        .visual
        .as_ref()
        .ok_or(InvocationError::InvalidRequest)?;
    if request.entity()
        != launch
            .prepared
            .publication()
            .selection()
            .record()
            .entity_id()
    {
        return Err(InvocationError::InvalidRequest);
    }
    // These constants are the independently pinned compiled simulation role,
    // not values taken from preparation, acceptance or physical evidence.
    let call = WorldSessionCallExpectation {
        request,
        correlation,
        invocation: InvocationId::from_u128(0xfd60),
        execution: ExecutionId::from_u128(0xfd61),
        intent: IntentId::from_u128(0xfd62),
        principal: PrincipalId::from_u128(0xfd63),
        session: bundle.worker_session_id,
        skill: SkillId::from_u128(0xfd51),
        revision: SkillRevision::new(1).expect("reviewed simulation revision"),
        capability: CapabilityId::from_u128(0xfd50),
        authority: AuthorityId::from_u128(0xfd66),
        device: DeviceId::from_u128(0xfd01),
        body_frame: FrameId::from_u128(1),
        heartbeat_window: Duration::from_secs(1),
        permit_use_limit: PermitUseLimit::new(402).expect("reviewed finite simulation horizon"),
    };
    let prepared = launch.prepared;
    let preparation_path = launch.root.join("world-session-preparation.pb");
    let deadline =
        Instant::now() + Duration::from_nanos(request.max_duration_nanos()) + TRANSACTION_OVERHEAD;
    if let Some((original, _)) = public {
        agent::send_invocation(bundle, &call, original)?;
    } else {
        if launch.agent.is_some() {
            return Err(InvocationError::InvalidRequest);
        }
        bundle.writer.write(
            &mut bundle.stream,
            MessageKind::WorldMoveToSkillInvocation,
            correlation,
            &encode_world_invocation(request),
        )?;
    }
    progress.record_outbound()?;
    progress.last_correlation = correlation;
    let accept_until = Instant::now() + INVOCATION_ACCEPT_TIMEOUT;
    let mut public_accepted = None;
    let (invocation, execution) = loop {
        let remaining = accept_until
            .checked_duration_since(Instant::now())
            .filter(|v| !v.is_zero())
            .ok_or(InvocationError::AcceptanceTimeout)?;
        let Some(received) = bundle.inbound.receive(remaining.min(INVOCATION_POLL))? else {
            continue;
        };
        match (received, public) {
            (ParentInbound::InvocationAccepted(value), None) => {
                break accept_parent_invocation(&value, correlation)?;
            }
            (ParentInbound::AgentAccepted(value), Some((original, _))) => {
                if value.header.correlation_id() != correlation {
                    return Err(InvocationError::InvalidEvidence);
                }
                let accepted = kinetra_protocol::decode_agent_invocation_accepted(value.body)
                    .map_err(InvocationError::AgentProtocol)?;
                if accepted.session_id() != call.session
                    || accepted.invocation_id() != call.invocation
                    || accepted.execution_id() != call.execution
                    || accepted.accepted_at() != original.requested_at()
                {
                    return Err(InvocationError::InvalidEvidence);
                }
                public_accepted = Some(accepted);
                break (accepted.invocation_id(), accepted.execution_id());
            }
            (ParentInbound::WorkerDraining(_), _) => {
                return Err(InvocationError::EvidenceInterrupted);
            }
            _ => return Err(InvocationError::InvalidEvidence),
        }
    };
    if invocation != call.invocation || execution != call.execution {
        return Err(InvocationError::InvalidEvidence);
    }
    progress.record_inbound()?;
    progress.active = Some(execution);
    heartbeat(bundle, progress, correlation)?;
    let preparation = WorldSessionPreparation::read_from(
        &mut File::open(preparation_path).map_err(|_| InvocationError::WorldPreparation)?,
    )
    .map_err(|_| InvocationError::WorldPreparation)?;
    let expected = if let Some((original, _)) = public {
        prepared.bind_agent_session(
            &preparation,
            &call,
            original,
            public_accepted.ok_or(InvocationError::InvalidEvidence)?,
        )
    } else {
        prepared.bind_session(&preparation, &call)
    }
    .map_err(|_| InvocationError::WorldPreparation)?;
    // The policy is frozen on the first consuming frame, using only successful
    // trusted outbound lifecycle actions. A queued request is not application.
    let mut evidence: Option<WorldSessionOutcomeEvidenceReceiver> = None;
    let mut next_heartbeat = Instant::now() + HEARTBEAT_PERIOD;
    let mut cancellation_open = true;
    let mut cancellation_sent = false;
    let mut shutdown_sent = false;
    let mut transferring = false;
    loop {
        if Instant::now() >= deadline {
            return Err(InvocationError::WorldTimeout);
        }
        // The stopped-only evidence phase does not accept cancellation/Shutdown;
        // complete its finite retention transaction before observing process exit.
        if !transferring && !shutdown_sent && shutdown_is_queued(&bundle.commands) {
            let shutdown = CorrelationId::new(3).expect("shutdown correlation");
            super::send_shutdown_request(
                &mut bundle.stream,
                &mut bundle.writer,
                progress,
                shutdown,
            )?;
            shutdown_sent = true;
        }
        if !transferring && cancellation_open && !shutdown_sent {
            cancellation_open = send_queued_cancellation(
                &mut bundle.stream,
                &mut bundle.writer,
                progress,
                correlation,
                invocation,
                cancellation,
                &mut cancellation_sent,
            )?;
        }
        if Instant::now() >= next_heartbeat {
            heartbeat(bundle, progress, correlation)?;
            next_heartbeat = Instant::now() + HEARTBEAT_PERIOD;
        }
        let Some(received) = bundle.inbound.receive(INVOCATION_POLL)? else {
            continue;
        };
        let frame = match received {
            ParentInbound::Evidence(frame) => *frame,
            ParentInbound::WorkerDraining(value)
                if value.header.correlation_id() == correlation =>
            {
                progress.record_inbound()?;
                return Err(InvocationError::EvidenceInterrupted);
            }
            _ => return Err(InvocationError::InvalidEvidence),
        };
        transferring = true;
        progress.record_inbound()?;
        if evidence.is_none() {
            let policy = match (cancellation_sent, shutdown_sent) {
                (false, false) => WorldSessionStopPolicy::WatchdogOnly,
                (true, false) => WorldSessionStopPolicy::CallerCancellation,
                (false, true) => WorldSessionStopPolicy::Shutdown,
                (true, true) => WorldSessionStopPolicy::CallerCancellationAndShutdown,
            };
            evidence = Some(
                WorldSessionOutcomeEvidenceReceiver::new(expected, correlation, policy)
                    .map_err(InvocationError::WorldEvidence)?,
            );
        }
        let evidence = evidence.as_mut().ok_or(InvocationError::InvalidEvidence)?;
        let retained = evidence
            .retain_frame(frame)
            .map_err(InvocationError::WorldEvidence)?;
        prepared
            .validate_consuming_episode(retained.episode_id)
            .map_err(|_| InvocationError::WorldPreparation)?;
        let sequence = retained.contiguous_sequence.get();
        progress.last_event = Some(sequence);
        acknowledge_retained_batch(
            &mut bundle.stream,
            &mut bundle.writer,
            correlation,
            retained.episode_id,
            sequence,
        )?;
        progress.record_outbound()?;
        progress.retain_acknowledged(evidence.retained(), sequence);
        if let Some(receipt) = retained.receipt {
            let events = evidence.retained().to_vec();
            let outcome = match receipt {
                WorldSessionOutcomeReceipt::Verified(receipt) => {
                    SupervisedInvocationOutcome::Verified(Box::new(SupervisedExecutionReceipt {
                        runtime_id: bundle.identity.runtime_id,
                        generation_id: bundle.identity.generation_id,
                        invocation_id: invocation,
                        execution_id: execution,
                        events,
                        receipt: *receipt,
                        stream_complete: true,
                    }))
                }
                WorldSessionOutcomeReceipt::Terminated(receipt) => {
                    SupervisedInvocationOutcome::Terminated(Box::new(
                        SupervisedTerminationReceipt {
                            runtime_id: bundle.identity.runtime_id,
                            generation_id: bundle.identity.generation_id,
                            invocation_id: invocation,
                            execution_id: execution,
                            events,
                            receipt,
                            stream_complete: true,
                        },
                    ))
                }
            };
            if let Some((original, sender)) = public {
                agent::receive_receipt(
                    bundle,
                    progress,
                    original,
                    public_accepted.ok_or(InvocationError::InvalidEvidence)?,
                    &outcome,
                    deadline,
                    sender,
                )?;
            }
            return Ok(InvocationResolution::Completed {
                completed: CompletedInvocation { outcome },
                // Both physical outcomes drain in the original call scope only
                // after the independently validated final exact retention ACK.
                shutdown_correlation: None,
            });
        }
    }
}
fn heartbeat(
    bundle: &mut MonitorBundle,
    progress: &mut MonitorProgress,
    correlation: CorrelationId,
) -> Result<(), InvocationError> {
    bundle.writer.write(
        &mut bundle.stream,
        MessageKind::SessionHeartbeat,
        correlation,
        &wire::SessionHeartbeat {
            session_id: bundle.worker_session_id.as_u128().to_be_bytes().to_vec(),
        },
    )?;
    progress.record_outbound()
}
