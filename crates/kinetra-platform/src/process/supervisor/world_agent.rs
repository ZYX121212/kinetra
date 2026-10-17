//! Original public call/physical receipt join, after independent retention and exact ACK.
use super::{INVOCATION_POLL, InvocationError, MonitorBundle, MonitorProgress};
use crate::process::{
    SupervisedInvocationOutcome, WorldSessionCallExpectation, validation::ParentInbound,
};
use kinetra_core::{ExecutionFailureReason, ExecutionTermination, SkillRunOutcome};
use kinetra_protocol::{
    AgentInvocationAccepted, AgentInvocationArguments, AgentInvocationReceipt,
    AgentInvocationRequest, MessageKind, decode_agent_invocation_receipt, encode_agent_invocation,
};
use std::{sync::mpsc::SyncSender, time::Instant};

pub(super) fn send_invocation(
    bundle: &mut MonitorBundle,
    call: &WorldSessionCallExpectation,
    original: &AgentInvocationRequest,
) -> Result<(), InvocationError> {
    let launch = bundle
        .visual
        .as_ref()
        .ok_or(InvocationError::InvalidRequest)?;
    let discovered = launch
        .agent
        .as_ref()
        .ok_or(InvocationError::InvalidRequest)?;
    let selection = launch.prepared.publication().selection();
    if original.arguments() != AgentInvocationArguments::WorldMoveTo(selection)
        || original.session_id() != call.session
        || original.invocation_id() != call.invocation
        || original.correlation_id() != call.correlation
        || original.skill_id() != call.skill
        || original.revision() != call.revision
        || original.requested_at() != discovered.accepted().accepted_at()
        || discovered
            .accepted()
            .valid_until()
            .checked_duration_since(original.deadline())
            .is_err()
    {
        return Err(InvocationError::InvalidRequest);
    }
    bundle.writer.write(
        &mut bundle.stream,
        MessageKind::AgentInvokeSkill,
        call.correlation,
        &encode_agent_invocation(*original),
    )?;
    Ok(())
}

pub(super) fn receive_receipt(
    bundle: &mut MonitorBundle,
    progress: &mut MonitorProgress,
    original: &AgentInvocationRequest,
    accepted: AgentInvocationAccepted,
    physical: &SupervisedInvocationOutcome,
    deadline: Instant,
    sender: &SyncSender<(AgentInvocationAccepted, AgentInvocationReceipt)>,
) -> Result<(), InvocationError> {
    let received = loop {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .filter(|v| !v.is_zero())
            .ok_or(InvocationError::WorldTimeout)?;
        let Some(inbound) = bundle.inbound.receive(remaining.min(INVOCATION_POLL))? else {
            continue;
        };
        match inbound {
            ParentInbound::AgentReceipt(frame) => break frame,
            ParentInbound::WorkerDraining(_) => return Err(InvocationError::EvidenceInterrupted),
            _ => return Err(InvocationError::InvalidEvidence),
        }
    };
    progress.record_inbound()?;
    if received.header.correlation_id() != original.correlation_id() {
        return Err(InvocationError::AgentReceiptMismatch);
    }
    let receipt =
        decode_agent_invocation_receipt(received.body).map_err(InvocationError::AgentProtocol)?;
    validate_receipt(original, accepted, physical, receipt)?;
    sender
        .try_send((accepted, receipt))
        .map_err(|_| InvocationError::MonitorDisconnected)?;
    Ok(())
}

pub(super) fn validate_receipt(
    original: &AgentInvocationRequest,
    accepted: AgentInvocationAccepted,
    physical: &SupervisedInvocationOutcome,
    receipt: AgentInvocationReceipt,
) -> Result<(), InvocationError> {
    let (outcome, at, completed) = match physical {
        SupervisedInvocationOutcome::Verified(proof) => {
            (SkillRunOutcome::Succeeded, proof.receipt.recorded_at(), 1)
        }
        SupervisedInvocationOutcome::Terminated(proof) => {
            let outcome = match proof.receipt.termination() {
                ExecutionTermination::Cancelled { .. } => {
                    if proof.events.iter().any(|e| {
                        matches!(
                            e.event.payload(),
                            kinetra_core::ExecutionEventPayload::WatchdogExpired { .. }
                        )
                    }) {
                        SkillRunOutcome::LeaseExpired
                    } else {
                        SkillRunOutcome::Cancelled
                    }
                }
                ExecutionTermination::Failed {
                    reason: ExecutionFailureReason::DeadlineExceeded,
                    ..
                } => SkillRunOutcome::DeadlineReached,
                _ => return Err(InvocationError::AgentReceiptMismatch),
            };
            (outcome, proof.receipt.recorded_at(), 0)
        }
        SupervisedInvocationOutcome::VerifiedGripper(_) => {
            return Err(InvocationError::AgentReceiptMismatch);
        }
    };
    if accepted.session_id() != original.session_id()
        || accepted.invocation_id() != original.invocation_id()
        || accepted.accepted_at() != original.requested_at()
        || !physical.stream_complete()
        || receipt.session_id() != original.session_id()
        || receipt.invocation_id() != original.invocation_id()
        || receipt.execution_id() != accepted.execution_id()
        || receipt.execution_id() != physical.execution_id()
        || receipt.outcome() != outcome
        || receipt.terminal_at() != at
        || receipt.completed_primary_steps() != completed
    {
        return Err(InvocationError::AgentReceiptMismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::SupervisedTerminationReceipt;
    use kinetra_core::{
        ClockDomain, CorrelationId, ExecutionId, ExecutionStage, ExecutionTerminalReceipt, FrameId,
        IntentId, InvocationId, PlanarPose, RuntimeGenerationId, RuntimeId, SessionId, SkillId,
        SkillRevision, StateSourceId, StateVersion, Timestamp, WorldEntityClass,
        WorldEntityConfidence, WorldEntityGeometry, WorldEntityId, WorldEntityRecord,
        WorldEntitySelection, WorldSceneRevision,
    };

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::monotonic(1).expect("clock"), nanos)
    }
    // These are metadata-only fixtures, not evidence of actual actuation. The
    // production caller first performs the separate complete physical validation.
    fn fixture() -> (
        AgentInvocationRequest,
        AgentInvocationAccepted,
        SupervisedInvocationOutcome,
        AgentInvocationReceipt,
    ) {
        let selection = WorldEntitySelection::new(
            WorldEntityRecord::new(
                WorldEntityId::from_u128(10),
                WorldEntityClass::Landmark,
                WorldEntityGeometry::point(
                    PlanarPose::new(FrameId::from_u128(2), 0.25, 0.0, 0.0).expect("pose"),
                ),
                WorldEntityConfidence::new(0.99).expect("confidence"),
                StateVersion::new(1),
                StateSourceId::from_u128(11),
                time(0),
                time(5_000_000_000),
            )
            .expect("record"),
            WorldSceneRevision::new(1),
        );
        let request = AgentInvocationRequest::new(
            SessionId::from_u128(1),
            InvocationId::from_u128(0xfd60),
            CorrelationId::new(2).expect("correlation"),
            SkillId::from_u128(0xfd51),
            SkillRevision::new(1).expect("revision"),
            time(100_000_000),
            time(4_100_000_000),
            AgentInvocationArguments::WorldMoveTo(selection),
        )
        .expect("request");
        let accepted = AgentInvocationAccepted::new(
            request.session_id(),
            request.invocation_id(),
            ExecutionId::from_u128(0xfd61),
            request.requested_at(),
        )
        .expect("accepted");
        let receipt = ExecutionTerminalReceipt::new(
            accepted.execution_id(),
            IntentId::from_u128(0xfd62),
            ExecutionTermination::Failed {
                stage: ExecutionStage::Policy,
                reason: ExecutionFailureReason::DeadlineExceeded,
                occurred_at: time(4_100_000_000),
            },
            time(4_110_000_000),
        )
        .expect("terminal metadata");
        let physical =
            SupervisedInvocationOutcome::Terminated(Box::new(SupervisedTerminationReceipt {
                runtime_id: RuntimeId::new(20).expect("runtime"),
                generation_id: RuntimeGenerationId::new(21).expect("generation"),
                invocation_id: request.invocation_id(),
                execution_id: accepted.execution_id(),
                events: Vec::new(),
                receipt,
                stream_complete: true,
            }));
        let public = AgentInvocationReceipt::new(
            request.session_id(),
            request.invocation_id(),
            accepted.execution_id(),
            SkillRunOutcome::DeadlineReached,
            receipt.recorded_at(),
            0,
        )
        .expect("public metadata");
        (request, accepted, physical, public)
    }
    #[test]
    fn original_public_receipt_rejects_each_identity_outcome_time_count_and_clock_substitution() {
        let (request, accepted, physical, public) = fixture();
        validate_receipt(&request, accepted, &physical, public).expect("exact metadata join");
        for case in 0..7 {
            let changed = AgentInvocationReceipt::new(
                if case == 0 {
                    SessionId::from_u128(99)
                } else {
                    public.session_id()
                },
                if case == 1 {
                    InvocationId::from_u128(99)
                } else {
                    public.invocation_id()
                },
                if case == 2 {
                    ExecutionId::from_u128(99)
                } else {
                    public.execution_id()
                },
                if case == 3 {
                    SkillRunOutcome::Succeeded
                } else {
                    public.outcome()
                },
                if case == 4 {
                    time(public.terminal_at().as_nanos() + 1)
                } else if case == 6 {
                    Timestamp::from_nanos(
                        ClockDomain::monotonic(99).expect("foreign clock"),
                        public.terminal_at().as_nanos(),
                    )
                } else {
                    public.terminal_at()
                },
                u64::from(case == 5),
            )
            .expect("well-formed substituted metadata");
            assert!(matches!(
                validate_receipt(&request, accepted, &physical, changed),
                Err(InvocationError::AgentReceiptMismatch)
            ));
        }
    }
    #[test]
    fn public_receipt_cannot_replace_original_acceptance_or_incomplete_physical_result() {
        let (request, accepted, mut physical, public) = fixture();
        let foreign = AgentInvocationAccepted::new(
            SessionId::from_u128(99),
            accepted.invocation_id(),
            accepted.execution_id(),
            accepted.accepted_at(),
        )
        .expect("foreign acceptance");
        assert!(matches!(
            validate_receipt(&request, foreign, &physical, public),
            Err(InvocationError::AgentReceiptMismatch)
        ));
        let SupervisedInvocationOutcome::Terminated(proof) = &mut physical else {
            panic!("fixture");
        };
        proof.stream_complete = false;
        assert!(matches!(
            validate_receipt(&request, accepted, &physical, public),
            Err(InvocationError::AgentReceiptMismatch)
        ));
        let error = InvocationError::AgentProtocol(
            kinetra_protocol::AgentProtocolError::MissingField("terminal_at"),
        );
        assert!(
            std::error::Error::source(&error).is_some(),
            "original protocol cause retained"
        );
    }
}
