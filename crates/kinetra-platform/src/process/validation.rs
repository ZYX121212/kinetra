#[path = "world_validation.rs"]
mod world;
pub use world::{
    WorldEvidenceAccumulator, WorldEvidenceExpectation, WorldEvidenceRejection,
    WorldPreparedEvidence, WorldReceiptField, WorldReceiptRejection, WorldSessionBatchRetention,
    WorldSessionCallExpectation, WorldSessionEvidenceExpectation, WorldSessionEvidenceReceiver,
    WorldSessionOutcomeBatchRetention, WorldSessionOutcomeEvidenceReceiver,
    WorldSessionOutcomeReceipt, WorldSessionReceivedBatch, WorldSessionReceivedOutcomeBatch,
    WorldSessionReceivedTerminalBatch, WorldSessionReceiverRejection, WorldSessionStopCause,
    WorldSessionStopPolicy, WorldSessionTerminalBatchRetention,
    WorldSessionTerminalEvidenceReceiver, validate_terminal_world_session_evidence,
    validate_verified_world_evidence, validate_verified_world_session_evidence,
};

use std::{
    io,
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};

use kinetra_core::{
    CancellationDisposition, CancellationReason, CapabilityId, CapabilityStatus, ClockId,
    ClockKind, CorrelationId, DeviceDispatchAck, DeviceId, EpisodeId, ExecutionEvent,
    ExecutionEventKind, ExecutionEventPayload, ExecutionFailureReason, ExecutionId, ExecutionStage,
    ExecutionTerminalReceipt, ExecutionTermination, FallbackTrigger, IntentId, InvocationId,
    MotionIntent, MotionObservation, PermitScope, PermitStateEvidence, PermitSubject,
    PermitValidity, PermittedActionEvidence, PlanarPose, PrincipalId, SessionId, Timestamp,
    VerificationConclusion, VerificationEvidence,
};
use kinetra_protocol::{
    FrameIoError, FrameReader, FrameWriter, MessageKind, ReceivedFrame, VerifiedGripperReceipt,
    VerifiedMotionReceipt, decode_body, decode_execution_event, decode_terminal_receipt,
    decode_verified_gripper_receipt, decode_verified_motion_receipt, encode_gripper_invocation,
    wire,
};

use super::{InvocationError, RetainedExecutionEvent};

const SEMANTIC_AND_ADMISSION: [ExecutionEventKind; 8] = [
    ExecutionEventKind::SkillInvoked,
    ExecutionEventKind::CapabilityEvaluated,
    ExecutionEventKind::IntentProposed,
    ExecutionEventKind::Requested,
    ExecutionEventKind::AuthorityAllowed,
    ExecutionEventKind::IntentAllowed,
    ExecutionEventKind::PermitIssued,
    ExecutionEventKind::WatchdogArmed,
];

const CONTROL_CYCLE: [ExecutionEventKind; 6] = [
    ExecutionEventKind::PolicyProduced,
    ExecutionEventKind::CommandAllowed,
    ExecutionEventKind::PermitUsed,
    ExecutionEventKind::Dispatched,
    ExecutionEventKind::Acknowledged,
    ExecutionEventKind::Observed,
];

const WORKER_HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(1);

pub(super) enum ParentInbound {
    AgentAccepted(ReceivedFrame<kinetra_protocol::agent_wire::InvocationAccepted>),
    AgentReceipt(ReceivedFrame<kinetra_protocol::agent_wire::InvocationReceipt>),
    InvocationAccepted(ReceivedFrame<wire::InvocationAccepted>),
    Evidence(Box<ReceivedFrame<wire::ExecutionEventBatch>>),
    Heartbeat(ReceivedFrame<wire::WorkerHeartbeat>),
    WorkerDraining(ReceivedFrame<wire::WorkerDraining>),
}

pub(super) struct WorkerHeartbeatDeadline {
    pub(super) completed_control_cycles: u64,
    deadline: Instant,
}

impl WorkerHeartbeatDeadline {
    pub(super) fn new(now: Instant) -> Self {
        Self {
            completed_control_cycles: 0,
            deadline: now + WORKER_HEARTBEAT_TIMEOUT,
        }
    }

    pub(super) fn observe(
        &mut self,
        completed_control_cycles: u64,
        received_at: Instant,
    ) -> Result<(), InvocationError> {
        if received_at >= self.deadline || completed_control_cycles <= self.completed_control_cycles
        {
            return Err(if received_at >= self.deadline {
                InvocationError::WorkerHeartbeatTimeout
            } else {
                InvocationError::InvalidEvidence
            });
        }
        self.completed_control_cycles = completed_control_cycles;
        self.deadline = received_at + WORKER_HEARTBEAT_TIMEOUT;
        Ok(())
    }

    pub(super) fn remaining(&self, now: Instant) -> Result<Duration, InvocationError> {
        self.deadline
            .checked_duration_since(now)
            .filter(|remaining| !remaining.is_zero())
            .ok_or(InvocationError::WorkerHeartbeatTimeout)
    }
}

pub(super) fn read_parent_inbound(
    reader: &mut FrameReader,
    stream: &mut UnixStream,
) -> Result<ParentInbound, FrameIoError> {
    reader.read_with(stream, |header, bytes| match header.kind() {
        MessageKind::AgentInvocationAccepted => Ok(ParentInbound::AgentAccepted(ReceivedFrame {
            header,
            body: decode_body(bytes)?,
        })),
        MessageKind::AgentInvocationReceipt => Ok(ParentInbound::AgentReceipt(ReceivedFrame {
            header,
            body: decode_body(bytes)?,
        })),
        MessageKind::InvocationAccepted => Ok(ParentInbound::InvocationAccepted(ReceivedFrame {
            header,
            body: decode_body(bytes)?,
        })),
        MessageKind::ExecutionEventBatch => Ok(ParentInbound::Evidence(Box::new(ReceivedFrame {
            header,
            body: decode_body(bytes)?,
        }))),
        MessageKind::WorkerHeartbeat => Ok(ParentInbound::Heartbeat(ReceivedFrame {
            header,
            body: decode_body(bytes)?,
        })),
        MessageKind::WorkerDraining => Ok(ParentInbound::WorkerDraining(ReceivedFrame {
            header,
            body: decode_body(bytes)?,
        })),
        actual => Err(FrameIoError::UnexpectedKind {
            expected: MessageKind::ExecutionEventBatch,
            actual,
        }),
    })
}

fn parse_nonzero_u128(bytes: &[u8]) -> Result<u128, InvocationError> {
    let array: [u8; 16] = bytes
        .try_into()
        .map_err(|_| InvocationError::InvalidEvidence)?;
    let value = u128::from_be_bytes(array);
    if value == 0 {
        return Err(InvocationError::InvalidEvidence);
    }
    Ok(value)
}

pub(super) fn begin_parent_invocation(
    stream: &mut UnixStream,
    writer: &mut FrameWriter,
    correlation: CorrelationId,
    target: PlanarPose,
    max_duration_nanos: u64,
) -> Result<(), InvocationError> {
    stream
        .set_write_timeout(Some(Duration::from_secs(1)))
        .map_err(FrameIoError::Io)?;
    if max_duration_nanos == 0 {
        return Err(InvocationError::InvalidRequest);
    }
    writer.write(
        stream,
        MessageKind::MoveToSkillInvocation,
        correlation,
        &wire::MoveToSkillInvocation {
            x_meters: target.x_meters(),
            y_meters: target.y_meters(),
            yaw_radians: target.heading_radians(),
            max_duration_nanos,
            frame_id: target.frame().as_u128().to_be_bytes().to_vec(),
        },
    )?;
    Ok(())
}

pub(super) fn begin_parent_gripper_invocation(
    stream: &mut UnixStream,
    writer: &mut FrameWriter,
    correlation: CorrelationId,
    intent: kinetra_core::GripperIntent,
    max_duration_nanos: u64,
) -> Result<(), InvocationError> {
    stream
        .set_write_timeout(Some(Duration::from_secs(1)))
        .map_err(FrameIoError::Io)?;
    let request = kinetra_protocol::GripperInvocationRequest::new(intent, max_duration_nanos)
        .map_err(|_| InvocationError::InvalidRequest)?;
    writer.write(
        stream,
        MessageKind::GripperSkillInvocation,
        correlation,
        &encode_gripper_invocation(request),
    )?;
    Ok(())
}

pub(super) fn accept_parent_invocation(
    accepted: &ReceivedFrame<wire::InvocationAccepted>,
    correlation: CorrelationId,
) -> Result<(InvocationId, ExecutionId), InvocationError> {
    if accepted.header.correlation_id() != correlation {
        return Err(InvocationError::InvalidEvidence);
    }
    let invocation_id = InvocationId::from_u128(parse_nonzero_u128(&accepted.body.invocation_id)?);
    let execution_id = ExecutionId::from_u128(parse_nonzero_u128(&accepted.body.execution_id)?);
    Ok((invocation_id, execution_id))
}

pub(super) fn map_invocation_read_error(error: FrameIoError) -> InvocationError {
    match error {
        FrameIoError::Io(error)
            if matches!(
                error.kind(),
                io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
            ) =>
        {
            InvocationError::WorkerHeartbeatTimeout
        }
        other => InvocationError::Protocol(other),
    }
}

pub(super) fn acknowledge_retained_batch(
    stream: &mut UnixStream,
    writer: &mut FrameWriter,
    correlation: CorrelationId,
    episode_id: EpisodeId,
    contiguous_sequence: u64,
) -> Result<(), InvocationError> {
    writer.write(
        stream,
        MessageKind::EvidenceAck,
        correlation,
        &wire::EvidenceAck {
            contiguous_sequence,
            episode_id: episode_id.as_u128().to_be_bytes().to_vec(),
        },
    )?;
    Ok(())
}

pub(super) struct EvidenceBatchAccumulator {
    pub(super) retained: Vec<RetainedExecutionEvent>,
    next_sequence: u64,
    episode_id: Option<EpisodeId>,
    pub(super) batch_count: u64,
}

impl EvidenceBatchAccumulator {
    pub(super) fn new() -> Self {
        Self {
            retained: Vec::with_capacity(64),
            next_sequence: 0,
            episode_id: None,
            batch_count: 0,
        }
    }

    pub(super) fn retain(
        &mut self,
        batch: wire::ExecutionEventBatch,
        execution_id: ExecutionId,
        control_clock_id: ClockId,
        simulation_clock_id: ClockId,
    ) -> Result<RetainedBatch, InvocationError> {
        self.retain_inner(
            batch,
            execution_id,
            control_clock_id,
            simulation_clock_id,
            false,
        )
    }

    pub(super) fn retain_gripper(
        &mut self,
        batch: wire::ExecutionEventBatch,
        execution_id: ExecutionId,
        control_clock_id: ClockId,
        simulation_clock_id: ClockId,
    ) -> Result<RetainedBatch, InvocationError> {
        self.retain_inner(
            batch,
            execution_id,
            control_clock_id,
            simulation_clock_id,
            true,
        )
    }

    fn retain_inner(
        &mut self,
        batch: wire::ExecutionEventBatch,
        execution_id: ExecutionId,
        control_clock_id: ClockId,
        simulation_clock_id: ClockId,
        allow_gripper: bool,
    ) -> Result<RetainedBatch, InvocationError> {
        self.batch_count = self
            .batch_count
            .checked_add(1)
            .ok_or(InvocationError::InvalidEvidence)?;
        if batch.events.is_empty()
            || batch.events.len() > 13
            || self.retained.len() + batch.events.len() > 64
            || batch.first_sequence != self.next_sequence
            || [
                batch.terminal_receipt.is_some(),
                batch.non_success_receipt.is_some(),
                batch.gripper_receipt.is_some(),
            ]
            .into_iter()
            .filter(|present| *present)
            .count()
                > 1
            || (!allow_gripper && batch.gripper_receipt.is_some())
        {
            return Err(InvocationError::InvalidEvidence);
        }
        for wire_event in batch.events {
            if wire_event.sequence != self.next_sequence {
                return Err(InvocationError::InvalidEvidence);
            }
            let event =
                decode_execution_event(wire_event).map_err(|_| InvocationError::InvalidEvidence)?;
            if event.execution_id() != execution_id
                || event.recorded_at().domain().id() != simulation_clock_id
                || event.recorded_at().domain().kind() != ClockKind::Simulation
                || event.evidence_at().domain().id() != simulation_clock_id
                || event.evidence_at().domain().kind() != ClockKind::Simulation
                || self
                    .episode_id
                    .is_some_and(|episode| episode != event.episode_id())
                || !watchdog_clock_matches(&event, control_clock_id, simulation_clock_id)
            {
                return Err(InvocationError::InvalidEvidence);
            }
            self.episode_id = Some(event.episode_id());
            self.retained.push(RetainedExecutionEvent { event });
            self.next_sequence = self
                .next_sequence
                .checked_add(1)
                .ok_or(InvocationError::InvalidEvidence)?;
        }
        Ok(RetainedBatch {
            terminal_receipt: batch.terminal_receipt,
            non_success: batch.non_success_receipt,
            gripper_receipt: batch.gripper_receipt,
            final_sequence: self
                .next_sequence
                .checked_sub(1)
                .ok_or(InvocationError::InvalidEvidence)?,
        })
    }

    pub(super) fn episode_id(&self) -> Result<EpisodeId, InvocationError> {
        self.episode_id.ok_or(InvocationError::InvalidEvidence)
    }

    pub(super) fn validate_receipt(
        &self,
        invocation_id: InvocationId,
        execution_id: ExecutionId,
        target: PlanarPose,
        wire_receipt: wire::VerifiedMotionReceipt,
    ) -> Result<VerifiedMotionReceipt, InvocationError> {
        let receipt = decode_verified_motion_receipt(wire_receipt)
            .map_err(|_| InvocationError::InvalidEvidence)?;
        validate_verified_motion_evidence(
            &self.retained,
            invocation_id,
            execution_id,
            target,
            &receipt,
        )
        .map_err(InvocationError::VerifiedEvidenceRejected)?;
        Ok(receipt)
    }

    pub(super) fn validate_terminal_receipt(
        &self,
        invocation_id: InvocationId,
        execution_id: ExecutionId,
        target: PlanarPose,
        wire_receipt: wire::ExecutionTerminalReceipt,
        caller_cancellation_sent: bool,
        shutdown_sent: bool,
    ) -> Result<ExecutionTerminalReceipt, InvocationError> {
        let receipt =
            decode_terminal_receipt(wire_receipt).map_err(|_| InvocationError::InvalidEvidence)?;
        if validate_cancellation_stream(
            &self.retained,
            invocation_id,
            execution_id,
            target,
            receipt,
            caller_cancellation_sent,
            shutdown_sent,
        ) || validate_deadline_stream(
            &self.retained,
            invocation_id,
            execution_id,
            target,
            receipt,
        ) || validate_motion_failure_stream(
            &self.retained,
            invocation_id,
            execution_id,
            target,
            receipt,
            FallbackTrigger::RecordingDegraded,
        ) || validate_watchdog_motion_stream(
            &self.retained,
            invocation_id,
            execution_id,
            target,
            receipt,
        ) || validate_expired_admission_stream(
            &self.retained,
            invocation_id,
            execution_id,
            target,
            receipt,
        ) {
            Ok(receipt)
        } else {
            Err(InvocationError::TerminalEvidenceRejected(
                // Parent-side failure reporting, outside the control owner.
                Box::new(terminal_rejection(
                    &self.retained,
                    invocation_id,
                    execution_id,
                    target,
                    receipt,
                )),
            ))
        }
    }

    pub(super) fn validate_gripper_receipt(
        &self,
        execution_id: ExecutionId,
        session_id: SessionId,
        max_duration_nanos: u64,
        intent: kinetra_core::GripperIntent,
        wire_receipt: wire::VerifiedGripperReceipt,
    ) -> Result<VerifiedGripperReceipt, InvocationError> {
        let receipt = decode_verified_gripper_receipt(wire_receipt)
            .map_err(|_| InvocationError::InvalidEvidence)?;
        if validate_gripper_stream(
            &self.retained,
            execution_id,
            session_id,
            max_duration_nanos,
            intent,
            &receipt,
        ) {
            Ok(receipt)
        } else {
            Err(InvocationError::EvidenceInterrupted)
        }
    }

    pub(super) fn validate_gripper_terminal_receipt(
        &self,
        execution_id: ExecutionId,
        session_id: SessionId,
        max_duration_nanos: u64,
        wire_receipt: wire::ExecutionTerminalReceipt,
        caller_cancellation_sent: bool,
        shutdown_sent: bool,
    ) -> Result<ExecutionTerminalReceipt, InvocationError> {
        let receipt =
            decode_terminal_receipt(wire_receipt).map_err(|_| InvocationError::InvalidEvidence)?;
        if validate_gripper_cancellation_stream(
            &self.retained,
            execution_id,
            session_id,
            max_duration_nanos,
            receipt,
            caller_cancellation_sent,
            shutdown_sent,
        ) {
            Ok(receipt)
        } else {
            Err(InvocationError::EvidenceInterrupted)
        }
    }
}

pub(super) struct RetainedBatch {
    pub(super) terminal_receipt: Option<wire::VerifiedMotionReceipt>,
    pub(super) non_success: Option<wire::ExecutionTerminalReceipt>,
    pub(super) gripper_receipt: Option<wire::VerifiedGripperReceipt>,
    pub(super) final_sequence: u64,
}

fn watchdog_clock_matches(
    event: &ExecutionEvent,
    control_clock_id: ClockId,
    simulation_clock_id: ClockId,
) -> bool {
    let control = |timestamp: Timestamp| {
        timestamp.domain().kind() == ClockKind::Monotonic
            && timestamp.domain().id() == control_clock_id
    };
    let simulation = |timestamp: Timestamp| {
        timestamp.domain().kind() == ClockKind::Simulation
            && timestamp.domain().id() == simulation_clock_id
    };
    match event.payload() {
        ExecutionEventPayload::AdmissionLeaseExpired {
            heartbeat_at,
            valid_until,
            checked_at,
            rejected_at,
            ..
        } => {
            control(heartbeat_at)
                && control(valid_until)
                && control(checked_at)
                && simulation(rejected_at)
        }
        ExecutionEventPayload::WatchdogArmed {
            heartbeat_at,
            valid_until,
            armed_at,
            ..
        } => control(heartbeat_at) && control(valid_until) && simulation(armed_at),
        ExecutionEventPayload::WatchdogHeartbeat {
            received_at,
            valid_until,
            applied_at,
            ..
        } => control(received_at) && control(valid_until) && simulation(applied_at),
        ExecutionEventPayload::WatchdogExpired {
            valid_until,
            detected_at,
            handled_at,
            ..
        } => control(valid_until) && control(detected_at) && simulation(handled_at),
        _ => true,
    }
}

/// First failed check in the qualified deterministic-simulator motion profile.
/// This is a diagnostic stage, not a root-cause determination or safety authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifiedEvidenceRejection {
    /// Empty/excess stream, sequence, duplicate identity or evidence-time ordering.
    Stream,
    /// The fixed semantic/admission/cycle/terminal layout is incomplete or unknown.
    Shape,
    /// Skill invocation, intent, target or semantic identities do not join.
    Semantic,
    /// Watchdog ownership or renewal history is inconsistent.
    Watchdog,
    /// Authority, safety, permit or resource admission evidence does not join.
    Admission,
    /// A command cycle's permit/dispatch/acknowledgement/observation join failed.
    ControlCycle {
        /// Zero-based position in the bounded command-cycle spine.
        index: usize,
    },
    /// Final measured observation, verification or receipt does not join.
    Completion,
}
impl std::fmt::Display for VerifiedEvidenceRejection {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "verified motion evidence rejected at {self:?}")
    }
}
impl std::error::Error for VerifiedEvidenceRejection {}

/// First failed preflight or complete-profile join for a non-success motion result.
/// Diagnostic only: this never authorizes a command or makes rejected evidence trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalEvidenceRejectionStage {
    /// Empty/excess history, duplicate identity, sequence or clock ordering.
    Stream,
    /// Expected invocation, execution, target or semantic prefix did not join.
    Semantic,
    /// Authority, safety, permit or resource admission did not join.
    Admission,
    /// Session ownership, renewal history or expiry was rejected by the profile.
    Watchdog,
    /// The expired-admission profile failed its complete cause/terminal join.
    ExpiredAdmission,
    /// A complete supported failure/cancellation profile failed a remaining join.
    Profile,
}

/// Bounded diagnostic for a rejected non-success simulator motion receipt.
/// The claimed termination is untrusted and must not be treated as physical outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalEvidenceRejection {
    /// First failed preflight, or remaining complete-profile validation.
    pub stage: TerminalEvidenceRejectionStage,
    /// Exact claimed terminal reason and time; this is not an accepted receipt.
    pub claimed_termination: ExecutionTermination,
}
impl std::fmt::Display for TerminalEvidenceRejection {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "non-success motion evidence rejected at {:?}: {:?}",
            self.stage, self.claimed_termination
        )
    }
}
impl std::error::Error for TerminalEvidenceRejection {}

fn terminal_rejection(
    retained: &[RetainedExecutionEvent],
    invocation_id: InvocationId,
    execution_id: ExecutionId,
    target: PlanarPose,
    receipt: ExecutionTerminalReceipt,
) -> TerminalEvidenceRejection {
    let stage = if !full_stream_is_valid(retained) {
        TerminalEvidenceRejectionStage::Stream
    } else if matches!(
        receipt.termination(),
        ExecutionTermination::Failed {
            stage: ExecutionStage::Permit,
            reason: ExecutionFailureReason::DeadlineExceeded,
            ..
        }
    ) {
        TerminalEvidenceRejectionStage::ExpiredAdmission
    } else {
        let spine: Vec<_> = retained
            .iter()
            .filter(|entry| entry.event.kind() != ExecutionEventKind::WatchdogHeartbeat)
            .copied()
            .collect();
        let expiry_index = matches!(
            receipt.termination(),
            ExecutionTermination::Cancelled {
                reason: CancellationReason::SessionEnded,
                ..
            }
        )
        .then(|| {
            retained
                .iter()
                .position(|entry| entry.event.kind() == ExecutionEventKind::WatchdogExpired)
        })
        .flatten();
        match validate_semantic_prefix(&spine, invocation_id, execution_id, target) {
            None => TerminalEvidenceRejectionStage::Semantic,
            Some(semantic) if validate_admission(&spine, execution_id, semantic).is_none() => {
                TerminalEvidenceRejectionStage::Admission
            }
            Some(semantic)
                if !validate_watchdog_history(retained, semantic.session, expiry_index) =>
            {
                TerminalEvidenceRejectionStage::Watchdog
            }
            Some(_) => TerminalEvidenceRejectionStage::Profile,
        }
    };
    TerminalEvidenceRejection {
        stage,
        claimed_termination: receipt.termination(),
    }
}

/// Checks retained evidence against the existing qualified simulator profile.
///
/// Call outside control with the expected invocation/execution/target supplied by
/// trusted composition. Input is limited to 64 events; cycle scratch allocation is
/// bounded. This is the same exact-profile validator used by the process owner,
/// exposed for diagnostics. It is not general runtime causal replay, authenticity,
/// live authority, certified safety or evidence that supports a different device
/// profile. No clock, actuator, model, transport or file is accessed.
///
/// # Errors
/// Returns the first failed validation stage; no partial success escapes.
pub fn validate_verified_motion_evidence(
    retained: &[RetainedExecutionEvent],
    invocation_id: InvocationId,
    execution_id: ExecutionId,
    target: PlanarPose,
    receipt: &VerifiedMotionReceipt,
) -> Result<(), VerifiedEvidenceRejection> {
    if !full_stream_is_valid(retained) {
        return Err(VerifiedEvidenceRejection::Stream);
    }
    let spine: Vec<_> = retained
        .iter()
        .filter(|event| event.event.kind() != ExecutionEventKind::WatchdogHeartbeat)
        .copied()
        .collect();
    if !stream_shape_is_valid(&spine) {
        return Err(VerifiedEvidenceRejection::Shape);
    }
    let Some(semantic) = validate_semantic_prefix(&spine, invocation_id, execution_id, target)
    else {
        return Err(VerifiedEvidenceRejection::Semantic);
    };
    if !validate_watchdog_renewals(retained, semantic.session) {
        return Err(VerifiedEvidenceRejection::Watchdog);
    }
    let Some(admission) = validate_admission(&spine, execution_id, semantic) else {
        return Err(VerifiedEvidenceRejection::Admission);
    };
    let cycle_count = (spine.len() - 9) / CONTROL_CYCLE.len();
    let mut final_cycle = None;
    for cycle_index in 0..cycle_count {
        let Ok(consumed_uses) = u32::try_from(cycle_index + 1) else {
            return Err(VerifiedEvidenceRejection::ControlCycle { index: cycle_index });
        };
        let Some(remaining_uses) = 10_u32.checked_sub(consumed_uses) else {
            return Err(VerifiedEvidenceRejection::ControlCycle { index: cycle_index });
        };
        final_cycle = validate_cycle(
            &spine,
            8 + cycle_index * CONTROL_CYCLE.len(),
            remaining_uses,
            execution_id,
            &admission,
        );
        if final_cycle.is_none() {
            return Err(VerifiedEvidenceRejection::ControlCycle { index: cycle_index });
        }
    }
    let final_cycle = final_cycle.ok_or(VerifiedEvidenceRejection::Shape)?;
    if !validate_completion(&spine, target, receipt, &final_cycle) {
        return Err(VerifiedEvidenceRejection::Completion);
    }
    Ok(())
}

fn stream_shape_is_valid(retained: &[RetainedExecutionEvent]) -> bool {
    retained.len() >= 15
        && retained.len() <= 64
        && (retained.len() - 9) % CONTROL_CYCLE.len() == 0
        && retained[..8]
            .iter()
            .zip(SEMANTIC_AND_ADMISSION)
            .enumerate()
            .all(|(index, (retained, expected))| {
                retained.event.kind() == expected
                    || (index == 5 && retained.event.kind() == ExecutionEventKind::IntentClamped)
            })
        && retained[8..retained.len() - 1]
            .chunks_exact(CONTROL_CYCLE.len())
            .all(|cycle| {
                cycle
                    .iter()
                    .zip(CONTROL_CYCLE)
                    .all(|(retained, expected)| retained.event.kind() == expected)
            })
        && retained.last().map(|event| event.event.kind())
            == Some(ExecutionEventKind::VerificationCompleted)
}

fn full_stream_is_valid(retained: &[RetainedExecutionEvent]) -> bool {
    !retained.is_empty()
        && retained.len() <= 64
        && retained.iter().enumerate().all(|(index, retained)| {
            retained.event.sequence().get() == u64::try_from(index).expect("bounded index")
        })
        && retained.iter().enumerate().all(|(index, left)| {
            retained[index + 1..]
                .iter()
                .all(|right| left.event.event_id() != right.event.event_id())
        })
        && retained.windows(2).all(|pair| {
            pair[1]
                .event
                .recorded_at()
                .checked_duration_since(pair[0].event.recorded_at())
                .is_ok()
        })
        && evidence_order_is_valid(retained)
}

fn evidence_order_is_valid(retained: &[RetainedExecutionEvent]) -> bool {
    let mut high_water = None;
    for retained in retained {
        let event = retained.event;
        let at = event.evidence_at();
        if let Some(previous) = high_water {
            match at.checked_duration_since(previous) {
                Ok(_) => {}
                Err(kinetra_core::TimeError::BeforeStart { .. })
                    if event.kind() == ExecutionEventKind::Observed =>
                {
                    // A device observation can arrive after an unrelated
                    // heartbeat while keeping its original acquisition time.
                    // Profile validation still joins it to its exact ACK.
                    continue;
                }
                Err(_) => return false,
            }
        }
        high_water = Some(at);
    }
    true
}

fn validate_watchdog_renewals(
    retained: &[RetainedExecutionEvent],
    expected_session: SessionId,
) -> bool {
    validate_watchdog_history(retained, expected_session, None)
}

fn validate_watchdog_history(
    retained: &[RetainedExecutionEvent],
    expected_session: SessionId,
    expiry_index: Option<usize>,
) -> bool {
    let mut expired = false;
    let Some((mut heartbeat_at, mut valid_until)) = retained.iter().find_map(|retained| {
        if let ExecutionEventPayload::WatchdogArmed {
            session_id,
            heartbeat_at,
            valid_until,
            ..
        } = retained.event.payload()
        {
            (session_id == expected_session).then_some((heartbeat_at, valid_until))
        } else {
            None
        }
    }) else {
        return false;
    };
    for (index, retained) in retained.iter().enumerate() {
        match retained.event.payload() {
            ExecutionEventPayload::WatchdogHeartbeat {
                session_id,
                valid_until: renewed_until,
                received_at,
                ..
            } => {
                if expired
                    || session_id != expected_session
                    || received_at.checked_duration_since(heartbeat_at).is_err()
                    || received_at.as_nanos() >= valid_until.as_nanos()
                    || renewed_until.checked_duration_since(received_at).is_err()
                    || renewed_until.as_nanos() <= valid_until.as_nanos()
                {
                    return false;
                }
                heartbeat_at = received_at;
                valid_until = renewed_until;
            }
            ExecutionEventPayload::WatchdogExpired {
                session_id,
                valid_until: missed_until,
                detected_at,
                ..
            } => {
                if expired
                    || expiry_index != Some(index)
                    || session_id != expected_session
                    || missed_until != valid_until
                    || detected_at.checked_duration_since(valid_until).is_err()
                {
                    return false;
                }
                expired = true;
            }
            _ => {}
        }
    }
    expired == expiry_index.is_some()
}

#[derive(Clone, Copy)]
struct SemanticEvidence {
    intent: IntentId,
    principal: PrincipalId,
    session: SessionId,
    capability: CapabilityId,
    device: DeviceId,
}

fn validate_semantic_prefix(
    retained: &[RetainedExecutionEvent],
    invocation_id: InvocationId,
    execution_id: ExecutionId,
    target: PlanarPose,
) -> Option<SemanticEvidence> {
    if retained.len() < SEMANTIC_AND_ADMISSION.len()
        || !retained[..SEMANTIC_AND_ADMISSION.len()]
            .iter()
            .zip(SEMANTIC_AND_ADMISSION)
            .enumerate()
            .all(|(index, (retained, expected))| {
                retained.event.kind() == expected
                    || (index == 5 && retained.event.kind() == ExecutionEventKind::IntentClamped)
            })
    {
        return None;
    }
    validate_semantic_request(retained, invocation_id, execution_id, target)
}

fn validate_semantic_request(
    retained: &[RetainedExecutionEvent],
    invocation_id: InvocationId,
    execution_id: ExecutionId,
    target: PlanarPose,
) -> Option<SemanticEvidence> {
    if retained.len() < 4
        || !retained[..4]
            .iter()
            .zip(&SEMANTIC_AND_ADMISSION[..4])
            .all(|(entry, kind)| entry.event.kind() == *kind)
    {
        return None;
    }
    let ExecutionEventPayload::SkillInvoked {
        invocation_id: actual_invocation,
        intent_id,
        skill_id,
        revision,
        principal_id,
        session_id,
        capability_id,
        invoked_at,
        deadline,
    } = retained[0].event.payload()
    else {
        return None;
    };
    if actual_invocation != invocation_id || deadline.checked_duration_since(invoked_at).is_err() {
        return None;
    }
    let ExecutionEventPayload::CapabilityEvaluated {
        invocation_id: evaluated_invocation,
        availability,
    } = retained[1].event.payload()
    else {
        return None;
    };
    if evaluated_invocation != invocation_id
        || availability.capability_id() != capability_id
        || availability.status() != CapabilityStatus::Available
    {
        return None;
    }
    if !matches!(
        retained[2].event.payload(),
        ExecutionEventPayload::IntentProposed { proposal }
            if proposal.invocation_id() == invocation_id
                && proposal.execution_id() == execution_id
                && proposal.intent_id() == intent_id
                && proposal.skill_id() == skill_id
                && proposal.revision() == revision
                && proposal.principal_id() == principal_id
                && proposal.session_id() == session_id
                && proposal.deadline() == deadline
                && proposal.invoked_at() == invoked_at
                && proposal.availability() == availability
                && matches!(proposal.intent(), MotionIntent::MoveTo { target: proposed } if *proposed == target)
    ) {
        return None;
    }
    let ExecutionEventPayload::Requested {
        intent_id: requested_intent,
        principal_id: requested_principal,
        capability_id: requested_capability,
        device_id,
        ..
    } = retained[3].event.payload()
    else {
        return None;
    };
    (requested_intent == intent_id
        && requested_principal == principal_id
        && requested_capability == capability_id)
        .then_some(SemanticEvidence {
            intent: intent_id,
            principal: principal_id,
            session: session_id,
            capability: capability_id,
            device: device_id,
        })
}

fn validate_expired_admission_stream(
    retained: &[RetainedExecutionEvent],
    invocation_id: InvocationId,
    execution_id: ExecutionId,
    target: PlanarPose,
    receipt: ExecutionTerminalReceipt,
) -> bool {
    if retained.len() != 8 || !full_stream_is_valid(retained) {
        return false;
    }
    let Some(semantic) = validate_semantic_request(retained, invocation_id, execution_id, target)
    else {
        return false;
    };
    let ExecutionEventPayload::AuthorityAllowed {
        evaluation: authority,
    } = retained[4].event.payload()
    else {
        return false;
    };
    if authority.principal_id() != semantic.principal
        || authority.capability_id() != semantic.capability
        || authority.device_id() != semantic.device
        || !matches!(
            retained[5].event.payload(),
            ExecutionEventPayload::IntentAllowed { .. }
                | ExecutionEventPayload::IntentClamped { .. }
        )
    {
        return false;
    }
    let ExecutionEventPayload::AdmissionLeaseExpired {
        session_id,
        heartbeat_at,
        valid_until,
        checked_at,
        rejected_at,
    } = retained[6].event.payload()
    else {
        return false;
    };
    session_id == semantic.session
        && valid_until
            .checked_duration_since(heartbeat_at)
            .is_ok_and(|interval| !interval.is_zero())
        && checked_at.checked_duration_since(valid_until).is_ok()
        && receipt.execution_id() == execution_id
        && receipt.intent_id() == semantic.intent
        && receipt.termination()
            == (ExecutionTermination::Failed {
                stage: ExecutionStage::Permit,
                reason: ExecutionFailureReason::DeadlineExceeded,
                occurred_at: rejected_at,
            })
        && matches!(retained[7].event.payload(), ExecutionEventPayload::Terminal { receipt: terminal } if terminal == receipt)
}

// A deliberately narrow worker profile, not a replacement for runtime replay.
// Unknown terminal paths remain fail-closed until their evidence is qualified.
fn validate_deadline_stream(
    retained: &[RetainedExecutionEvent],
    invocation_id: InvocationId,
    execution_id: ExecutionId,
    target: PlanarPose,
    receipt: ExecutionTerminalReceipt,
) -> bool {
    validate_motion_failure_stream(
        retained,
        invocation_id,
        execution_id,
        target,
        receipt,
        FallbackTrigger::DeadlineExceeded,
    )
}

fn validate_motion_failure_stream(
    retained: &[RetainedExecutionEvent],
    invocation_id: InvocationId,
    execution_id: ExecutionId,
    target: PlanarPose,
    receipt: ExecutionTerminalReceipt,
    trigger: FallbackTrigger,
) -> bool {
    if !full_stream_is_valid(retained) {
        return false;
    }
    let spine: Vec<_> = retained
        .iter()
        .filter(|event| event.event.kind() != ExecutionEventKind::WatchdogHeartbeat)
        .copied()
        .collect();
    let Some(semantic) = validate_semantic_prefix(&spine, invocation_id, execution_id, target)
    else {
        return false;
    };
    let Some(admission) = validate_admission(&spine, execution_id, semantic) else {
        return false;
    };
    if !validate_watchdog_renewals(retained, semantic.session)
        || receipt.execution_id() != execution_id
        || receipt.intent_id() != semantic.intent
        || spine.len() < 17
        || (trigger != FallbackTrigger::RecordingDegraded
            && (spine.len() - 17) % CONTROL_CYCLE.len() != 0)
        || !matches!(spine.last().map(|event| event.event.payload()),
            Some(ExecutionEventPayload::Terminal { receipt: actual }) if actual == receipt)
    {
        return false;
    }
    let deadline_index = spine.len() - 9;
    let ExecutionEventPayload::SkillInvoked { deadline, .. } = spine[0].event.payload() else {
        return false;
    };
    let Some((detected_at, stage, reason)) =
        motion_failure_cause(trigger, spine[deadline_index].event.payload_ref(), deadline)
    else {
        return false;
    };
    if receipt.termination()
        != (ExecutionTermination::Failed {
            stage,
            reason,
            occurred_at: detected_at,
        })
    {
        return false;
    }
    let prefix = if trigger == FallbackTrigger::RecordingDegraded {
        validate_interrupted_prefix(&spine, deadline_index, execution_id, &admission)
    } else {
        validate_pre_deadline_cycles(&spine, deadline_index, deadline, execution_id, &admission)
    };
    let Some((remaining, previous_state)) = prefix else {
        return false;
    };
    let fallback = deadline_index + 1;
    let ExecutionEventPayload::FallbackStarted {
        action_id,
        trigger: actual_trigger,
        orphan_behavior: kinetra_core::OrphanBehavior::ControlledStop,
        started_at,
    } = spine[fallback].event.payload()
    else {
        return false;
    };
    if actual_trigger != trigger
        || started_at.checked_duration_since(detected_at).is_err()
        || admission.scope.orphan_behavior() != kinetra_core::OrphanBehavior::ControlledStop
        || spine[8..deadline_index].iter().any(|event| matches!(event.event.payload(),
            ExecutionEventPayload::PolicyProduced { action_id: previous, .. } if previous == action_id))
    {
        return false;
    }
    let Some(remaining) = remaining.checked_sub(1) else {
        return false;
    };
    let Some(cycle) = validate_cycle(&spine, fallback, remaining, execution_id, &admission) else {
        return false;
    };
    if cycle.action.command_evaluation().state_version() < previous_state {
        return false;
    }
    matches!(spine[fallback + 6].event.payload(), ExecutionEventPayload::FallbackVerified {
        action_id: verified_action, conclusion: VerificationConclusion::Verified, verified_at,
    } if verified_action == action_id && cycle.observation.velocity().is_stationary()
        && verified_at.checked_duration_since(cycle.observation.observed_at()).is_ok()
        && receipt.recorded_at().checked_duration_since(verified_at).is_ok())
}

fn motion_failure_cause(
    trigger: FallbackTrigger,
    cause: &ExecutionEventPayload,
    deadline: Timestamp,
) -> Option<(Timestamp, ExecutionStage, ExecutionFailureReason)> {
    match (trigger, cause) {
        (
            FallbackTrigger::DeadlineExceeded,
            ExecutionEventPayload::DeadlineExceeded {
                stage: ExecutionStage::Policy,
                deadline_at,
                detected_at,
            },
        ) if *deadline_at == deadline
            && detected_at.checked_duration_since(*deadline_at).is_ok() =>
        {
            Some((
                *detected_at,
                ExecutionStage::Policy,
                ExecutionFailureReason::DeadlineExceeded,
            ))
        }
        (
            FallbackTrigger::RecordingDegraded,
            ExecutionEventPayload::RecordingDegraded { detected_at },
        ) => Some((
            *detected_at,
            ExecutionStage::Recording,
            ExecutionFailureReason::RecordingDegraded,
        )),
        _ => None,
    }
}

/// Validates a complete recording-degraded motion receipt and measured Stop.
///
/// Request identities and target must come from trusted composition. At most 64
/// retained events are inspected outside control, without I/O, device access or
/// new authority. Runtime causal replay remains independently required.
///
/// # Errors
/// Returns an explicitly untrusted diagnostic for an incomplete or mismatched claim.
pub fn validate_recording_failure_motion_evidence(
    retained: &[RetainedExecutionEvent],
    invocation_id: InvocationId,
    execution_id: ExecutionId,
    target: PlanarPose,
    receipt: ExecutionTerminalReceipt,
) -> Result<(), Box<TerminalEvidenceRejection>> {
    if validate_motion_failure_stream(
        retained,
        invocation_id,
        execution_id,
        target,
        receipt,
        FallbackTrigger::RecordingDegraded,
    ) {
        Ok(())
    } else {
        Err(Box::new(terminal_rejection(
            retained,
            invocation_id,
            execution_id,
            target,
            receipt,
        )))
    }
}

/// Validates a complete deterministic-worker watchdog expiry and measured Stop.
///
/// The invocation, execution and target must come from trusted request composition.
/// Lease expiry is checked in its original source clock; handling and physical
/// Stop remain in the execution clock. This never creates authority or accesses
/// a clock, device, network or recorder. Retained input is bounded to 64 events.
///
/// # Errors
/// Returns an untrusted rejection diagnostic if any complete-profile join fails.
pub fn validate_watchdog_motion_evidence(
    retained: &[RetainedExecutionEvent],
    invocation_id: InvocationId,
    execution_id: ExecutionId,
    target: PlanarPose,
    receipt: ExecutionTerminalReceipt,
) -> Result<(), Box<TerminalEvidenceRejection>> {
    if validate_watchdog_motion_stream(retained, invocation_id, execution_id, target, receipt) {
        Ok(())
    } else {
        Err(Box::new(terminal_rejection(
            retained,
            invocation_id,
            execution_id,
            target,
            receipt,
        )))
    }
}

fn validate_watchdog_motion_stream(
    retained: &[RetainedExecutionEvent],
    invocation_id: InvocationId,
    execution_id: ExecutionId,
    target: PlanarPose,
    receipt: ExecutionTerminalReceipt,
) -> bool {
    if !full_stream_is_valid(retained) {
        return false;
    }
    let spine: Vec<_> = retained
        .iter()
        .filter(|entry| entry.event.kind() != ExecutionEventKind::WatchdogHeartbeat)
        .copied()
        .collect();
    let Some(semantic) = validate_semantic_prefix(&spine, invocation_id, execution_id, target)
    else {
        return false;
    };
    let Some(admission) = validate_admission(&spine, execution_id, semantic) else {
        return false;
    };
    let Some(expiry_index) = retained
        .iter()
        .position(|entry| entry.event.kind() == ExecutionEventKind::WatchdogExpired)
    else {
        return false;
    };
    if !validate_watchdog_history(retained, semantic.session, Some(expiry_index))
        || receipt.execution_id() != execution_id
        || receipt.intent_id() != semantic.intent
        || spine.len() < 17
    {
        return false;
    }
    let cause = spine.len() - 9;
    let ExecutionEventPayload::WatchdogExpired { handled_at, .. } = spine[cause].event.payload()
    else {
        return false;
    };
    if receipt.termination()
        != (ExecutionTermination::Cancelled {
            reason: CancellationReason::SessionEnded,
            occurred_at: handled_at,
        })
        || !matches!(spine.last().map(|entry| entry.event.payload()),
        Some(ExecutionEventPayload::Terminal { receipt: terminal }) if terminal == receipt)
    {
        return false;
    }
    let Some((remaining, previous_state)) =
        validate_interrupted_prefix(&spine, cause, execution_id, &admission)
    else {
        return false;
    };
    let fallback = cause + 1;
    let ExecutionEventPayload::FallbackStarted {
        action_id,
        trigger: FallbackTrigger::WatchdogExpired,
        orphan_behavior: kinetra_core::OrphanBehavior::ControlledStop,
        started_at,
    } = spine[fallback].event.payload()
    else {
        return false;
    };
    if started_at.checked_duration_since(handled_at).is_err()
        || admission.scope.orphan_behavior() != kinetra_core::OrphanBehavior::ControlledStop
        || spine[8..cause].iter().any(|entry| matches!(entry.event.payload(),
            ExecutionEventPayload::PolicyProduced { action_id: previous, .. } if previous == action_id)) { return false; }
    let Some(remaining) = remaining.checked_sub(1) else {
        return false;
    };
    if !spine[fallback + 1..fallback + 6]
        .iter()
        .zip(&CONTROL_CYCLE[1..])
        .all(|(entry, kind)| entry.event.kind() == *kind)
    {
        return false;
    }
    let Some(cycle) = validate_cycle(&spine, fallback, remaining, execution_id, &admission) else {
        return false;
    };
    cycle.action.command_evaluation().state_version() >= previous_state
        && matches!(spine[fallback + 6].event.payload(), ExecutionEventPayload::FallbackVerified {
            action_id: verified_action, conclusion: VerificationConclusion::Verified, verified_at,
        } if verified_action == action_id && cycle.observation.velocity().is_stationary()
            && verified_at.checked_duration_since(cycle.observation.observed_at()).is_ok()
            && receipt.recorded_at().checked_duration_since(verified_at).is_ok())
}

fn validate_interrupted_prefix(
    spine: &[RetainedExecutionEvent],
    cause: usize,
    execution_id: ExecutionId,
    admission: &AdmissionEvidence,
) -> Option<(u32, kinetra_core::StateVersion)> {
    let prefix_len = cause - 8;
    let partial = prefix_len % CONTROL_CYCLE.len();
    if ![0, 5].contains(&partial) {
        return None;
    }
    let completed_end = cause - partial;
    let ExecutionEventPayload::SkillInvoked { deadline, .. } = spine[0].event.payload() else {
        return None;
    };
    let (mut remaining, mut previous_state) =
        validate_pre_deadline_cycles(spine, completed_end, deadline, execution_id, admission)?;
    if partial == 5 {
        if !spine[completed_end..cause]
            .iter()
            .zip(&CONTROL_CYCLE[..5])
            .all(|(entry, kind)| entry.event.kind() == *kind)
        {
            return None;
        }
        let ExecutionEventPayload::PolicyProduced {
            produced_at,
            state_version,
            ..
        } = spine[completed_end].event.payload()
        else {
            return None;
        };
        if state_version < previous_state
            || !deadline
                .checked_duration_since(produced_at)
                .is_ok_and(|elapsed| !elapsed.is_zero())
        {
            return None;
        }
        remaining = remaining.checked_sub(1)?;
        previous_state = state_version;
        validate_command_cycle(spine, completed_end, remaining, execution_id, admission)?;
    }
    Some((remaining, previous_state))
}

fn validate_pre_deadline_cycles(
    spine: &[RetainedExecutionEvent],
    deadline_index: usize,
    deadline_at: Timestamp,
    execution_id: ExecutionId,
    admission: &AdmissionEvidence,
) -> Option<(u32, kinetra_core::StateVersion)> {
    let mut remaining = admission.validity.use_limit().get();
    let mut previous_state = admission.state.evaluation().state_version();
    for base in (8..deadline_index).step_by(CONTROL_CYCLE.len()) {
        if !spine[base..base + 6]
            .iter()
            .zip(CONTROL_CYCLE)
            .all(|(event, kind)| event.event.kind() == kind)
        {
            return None;
        }
        let ExecutionEventPayload::PolicyProduced {
            produced_at,
            state_version,
            ..
        } = spine[base].event.payload()
        else {
            return None;
        };
        if state_version < previous_state
            || !deadline_at
                .checked_duration_since(produced_at)
                .is_ok_and(|elapsed| !elapsed.is_zero())
        {
            return None;
        }
        previous_state = state_version;
        remaining = remaining.checked_sub(1)?;
        validate_cycle(spine, base, remaining, execution_id, admission)?;
    }
    Some((remaining, previous_state))
}

fn validate_cancellation_stream(
    retained: &[RetainedExecutionEvent],
    invocation_id: InvocationId,
    execution_id: ExecutionId,
    target: PlanarPose,
    receipt: ExecutionTerminalReceipt,
    caller_cancellation_sent: bool,
    shutdown_sent: bool,
) -> bool {
    if !full_stream_is_valid(retained) {
        return false;
    }
    let Some(semantic) = validate_semantic_prefix(retained, invocation_id, execution_id, target)
    else {
        return false;
    };
    if validate_admission(retained, execution_id, semantic).is_none()
        || !validate_watchdog_renewals(retained, semantic.session)
        || receipt.execution_id() != execution_id
        || receipt.intent_id() != semantic.intent
        || !matches!(
            retained.last().map(|retained| retained.event.payload()),
            Some(ExecutionEventPayload::Terminal { receipt: terminal }) if terminal == receipt
        )
    {
        return false;
    }
    let ExecutionTermination::Cancelled {
        reason,
        occurred_at,
    } = receipt.termination()
    else {
        return false;
    };
    if !matches!(
        reason,
        CancellationReason::CallerRequested if caller_cancellation_sent
    ) && !matches!(reason, CancellationReason::Shutdown if shutdown_sent)
    {
        return false;
    }
    let cancellations: Vec<_> = retained
        .iter()
        .enumerate()
        .filter_map(|(index, retained)| match retained.event.payload() {
            ExecutionEventPayload::CancellationRequested {
                reason: event_reason,
                disposition,
                requested_at,
            } if event_reason == reason && requested_at == occurred_at => {
                Some((index, disposition))
            }
            _ => None,
        })
        .collect();
    let [(cancellation_index, disposition)] = cancellations.as_slice() else {
        return false;
    };
    let verified_index = retained.iter().enumerate().find_map(|(index, retained)| {
        matches!(
            retained.event.payload(),
            ExecutionEventPayload::FallbackVerified {
                conclusion: VerificationConclusion::Verified,
                ..
            }
        )
        .then_some(index)
    });
    let Some(verified_index) = verified_index else {
        return false;
    };
    if verified_index <= *cancellation_index || verified_index + 1 != retained.len() - 1 {
        return false;
    }
    match disposition {
        CancellationDisposition::ControlledStop => {
            retained.iter().enumerate().any(|(index, retained)| {
                index > *cancellation_index
                    && index < verified_index
                    && matches!(
                        retained.event.payload(),
                        ExecutionEventPayload::FallbackStarted {
                            trigger: FallbackTrigger::Cancellation,
                            ..
                        }
                    )
            })
        }
        CancellationDisposition::AdoptedStop { .. } | CancellationDisposition::AlreadyStopping => {
            true
        }
    }
}

const GRIPPER_STREAM: [ExecutionEventKind; 12] = [
    ExecutionEventKind::Requested,
    ExecutionEventKind::AuthorityAllowed,
    ExecutionEventKind::IntentAllowed,
    ExecutionEventKind::PermitIssued,
    ExecutionEventKind::WatchdogArmed,
    ExecutionEventKind::PolicyProduced,
    ExecutionEventKind::CommandAllowed,
    ExecutionEventKind::PermitUsed,
    ExecutionEventKind::Dispatched,
    ExecutionEventKind::Acknowledged,
    ExecutionEventKind::GripperObserved,
    ExecutionEventKind::VerificationCompleted,
];

fn validate_gripper_stream(
    retained: &[RetainedExecutionEvent],
    execution_id: ExecutionId,
    session_id: SessionId,
    max_duration_nanos: u64,
    intent: kinetra_core::GripperIntent,
    receipt: &VerifiedGripperReceipt,
) -> bool {
    if !full_stream_is_valid(retained)
        || !validate_watchdog_renewals(retained, session_id)
        || receipt.recorded_at().as_nanos() >= max_duration_nanos
    {
        return false;
    }
    let spine: Vec<_> = retained
        .iter()
        .filter(|entry| entry.event.kind() != ExecutionEventKind::WatchdogHeartbeat)
        .copied()
        .collect();
    let retained = spine.as_slice();
    if retained.len() != GRIPPER_STREAM.len()
        || !retained
            .iter()
            .zip(GRIPPER_STREAM)
            .all(|(event, expected)| event.event.kind() == expected)
    {
        return false;
    }
    let Some(first) = retained.first() else {
        return false;
    };
    let Some(last) = retained.last() else {
        return false;
    };
    let Some(permit_issued) = retained.get(3) else {
        return false;
    };
    let Some(permit_used) = retained.get(7) else {
        return false;
    };
    let ExecutionEventPayload::PermitIssued {
        resource_lease: permit_resource_lease,
        ..
    } = permit_issued.event.payload()
    else {
        return false;
    };
    let used_resource_lease = match permit_used.event.payload() {
        ExecutionEventPayload::PermitUsed { evidence, .. } => evidence.resource_lease(),
        _ => return false,
    };
    if first.event.execution_id() != execution_id
        || last.event.execution_id() != execution_id
        || permit_resource_lease != used_resource_lease
        || receipt.action_evidence().subject().execution_id() != execution_id
        || receipt.acknowledgement().execution_id() != execution_id
        || receipt.action_evidence().scope().device_id() != receipt.acknowledgement().device_id()
        || receipt.observation().device_id() != receipt.acknowledgement().device_id()
        || receipt.verification().observed() != *receipt.observation()
        || !gripper_intent_matches_receipt(intent, receipt)
        || !gripper_receipt_matches_stages(retained, receipt)
    {
        return false;
    }
    let Some(observed_event) = retained.get(10) else {
        return false;
    };
    matches!(
        observed_event.event.payload(),
        ExecutionEventPayload::GripperObserved { observation }
            if observation == *receipt.observation()
    )
}

// Exact joins for the qualified deterministic gripper profile. This is not
// a new general replay engine; the parent must not accept an unbound receipt.
#[allow(clippy::too_many_lines)]
fn gripper_receipt_matches_stages(
    retained: &[RetainedExecutionEvent],
    receipt: &VerifiedGripperReceipt,
) -> bool {
    let action = receipt.action_evidence();
    let subject = action.subject();
    let scope = action.scope();
    let ExecutionEventPayload::Requested {
        intent_id,
        principal_id,
        capability_id,
        device_id,
        ..
    } = retained[0].event.payload()
    else {
        return false;
    };
    let ExecutionEventPayload::AuthorityAllowed {
        evaluation: authority,
    } = retained[1].event.payload()
    else {
        return false;
    };
    let ExecutionEventPayload::IntentAllowed {
        evaluation: intent_evaluation,
    } = retained[2].event.payload()
    else {
        return false;
    };
    let ExecutionEventPayload::PermitIssued {
        subject: issued_subject,
        scope: issued_scope,
        validity,
        evidence,
        resource_lease,
    } = retained[3].event.payload()
    else {
        return false;
    };
    let ExecutionEventPayload::PolicyProduced {
        action_id: policy_action,
        state_source,
        state_version,
        ..
    } = retained[5].event.payload()
    else {
        return false;
    };
    let ExecutionEventPayload::CommandAllowed {
        action_id: command_action,
        evaluation: command_evaluation,
    } = retained[6].event.payload()
    else {
        return false;
    };
    let ExecutionEventPayload::PermitUsed {
        evidence: used,
        remaining_uses,
    } = retained[7].event.payload()
    else {
        return false;
    };
    let ExecutionEventPayload::Dispatched {
        action_id: sent_action,
        device_id: sent_device,
        dispatched_at,
    } = retained[8].event.payload()
    else {
        return false;
    };
    let ExecutionEventPayload::Acknowledged { acknowledgement } = retained[9].event.payload()
    else {
        return false;
    };
    let ExecutionEventPayload::VerificationCompleted {
        conclusion,
        verified_at,
    } = retained[11].event.payload()
    else {
        return false;
    };
    retained
        .iter()
        .all(|entry| entry.event.execution_id() == subject.execution_id())
        && subject.intent_id() == intent_id
        && subject.principal_id() == principal_id
        && scope.capability_id() == capability_id
        && scope.device_id() == device_id
        && authority.authority_id() == subject.authority_id()
        && authority.principal_id() == principal_id
        && authority.capability_id() == capability_id
        && authority.device_id() == device_id
        && validity
            .issued_at()
            .checked_duration_since(authority.evaluated_at())
            .is_ok()
        && authority
            .valid_until()
            .checked_duration_since(validity.expires_at())
            .is_ok()
        && issued_subject == subject
        && issued_scope == scope
        && validity == action.validity()
        && evidence == action.permit_evidence()
        && evidence.evaluation() == intent_evaluation
        && resource_lease == action.resource_lease()
        && policy_action == action.action_id()
        && command_action == policy_action
        && state_source == command_evaluation.state_source()
        && state_version == command_evaluation.state_version()
        && state_source == intent_evaluation.state_source()
        && state_version >= intent_evaluation.state_version()
        && command_evaluation == action.command_evaluation()
        && action.command_finding().is_none()
        && used == action
        && validity.use_limit().get().checked_sub(1) == Some(remaining_uses)
        && sent_action == action.action_id()
        && sent_device == scope.device_id()
        && dispatched_at
            .checked_duration_since(action.used_at())
            .is_ok()
        && validity
            .expires_at()
            .checked_duration_since(dispatched_at)
            .is_ok_and(|duration| !duration.is_zero())
        && acknowledgement == receipt.acknowledgement()
        && acknowledgement.dispatched_at() == dispatched_at
        && conclusion == receipt.conclusion()
        && verified_at == receipt.verification().verified_at()
}

fn gripper_intent_matches_receipt(
    intent: kinetra_core::GripperIntent,
    receipt: &VerifiedGripperReceipt,
) -> bool {
    // These values describe the existing qualified worker fixture, not a generic
    // hardware capability. A different fixture requires separate qualification.
    let (target, force_limit): (f64, f64) = match intent {
        kinetra_core::GripperIntent::Open => (80.0, 2.0),
        kinetra_core::GripperIntent::CloseToWidth { width } => (width.millimetres().min(80.0), 2.0),
        kinetra_core::GripperIntent::Hold { force } => (40.0, force.newtons().min(10.0)),
    };
    let verification = receipt.verification();
    let observed = receipt.observation();
    let force_error = (observed.force().newtons() - force_limit).max(0.0);
    verification
        .target_width_millimetres()
        .is_some_and(|actual| actual.to_bits() == target.to_bits())
        && verification
            .force_error_newtons()
            .is_some_and(|actual| actual.to_bits() == force_error.to_bits())
        && verification.velocity_millimetres_per_second().to_bits()
            == observed.velocity().millimetres_per_second().to_bits()
        && (receipt.conclusion() != VerificationConclusion::Verified
            || ((observed.width().millimetres() - target).abs() <= 0.01
                && force_error <= 0.01
                && observed.velocity().millimetres_per_second() <= 0.01))
}

// Only observed, verified stop outcomes of the qualified deterministic worker
// are admitted here. Other terminal shapes need their own evidence qualification.
#[allow(clippy::too_many_lines)]
fn validate_gripper_cancellation_stream(
    retained: &[RetainedExecutionEvent],
    execution_id: ExecutionId,
    expected_session: SessionId,
    max_duration_nanos: u64,
    receipt: ExecutionTerminalReceipt,
    caller_cancellation_sent: bool,
    shutdown_sent: bool,
) -> bool {
    if !full_stream_is_valid(retained)
        || receipt.execution_id() != execution_id
        || !retained
            .iter()
            .all(|entry| entry.event.execution_id() == execution_id)
        || !matches!(retained.last().map(|entry| entry.event.payload()),
            Some(ExecutionEventPayload::Terminal { receipt: actual }) if actual == receipt)
    {
        return false;
    }
    let spine: Vec<_> = retained
        .iter()
        .filter(|entry| entry.event.kind() != ExecutionEventKind::WatchdogHeartbeat)
        .copied()
        .collect();
    // Admission(5), optional primary(0/5/6), cause(1), fallback(8).
    if ![14, 19, 20].contains(&spine.len()) {
        return false;
    }
    let Some(admission) = gripper_terminal_admission(&spine) else {
        return false;
    };
    let ExecutionEventPayload::WatchdogArmed { session_id, .. } = spine[4].event.payload() else {
        return false;
    };
    if session_id != expected_session
        || receipt.intent_id() != admission.intent_id
        || !validate_watchdog_renewals(retained, session_id)
    {
        return false;
    }
    let cause_index = spine.len() - 9;
    let fallback_index = cause_index + 1;
    let mut remaining = admission.validity.use_limit().get();
    let primary = if cause_index > 5 {
        let Some(next) = remaining.checked_sub(1) else {
            return false;
        };
        remaining = next;
        let Some(primary) =
            gripper_terminal_cycle(&spine[5..cause_index], &admission, remaining, false)
        else {
            return false;
        };
        Some(primary)
    } else {
        None
    };
    let (expected_trigger, cause_at) =
        match (receipt.termination(), spine[cause_index].event.payload()) {
            (
                ExecutionTermination::Cancelled {
                    reason,
                    occurred_at,
                },
                ExecutionEventPayload::CancellationRequested {
                    reason: recorded_reason,
                    disposition: CancellationDisposition::ControlledStop,
                    requested_at,
                },
            ) if reason == recorded_reason
                && occurred_at == requested_at
                && (matches!(reason, CancellationReason::CallerRequested)
                    && caller_cancellation_sent
                    || matches!(reason, CancellationReason::Shutdown) && shutdown_sent) =>
            {
                (FallbackTrigger::Cancellation, occurred_at)
            }
            (
                ExecutionTermination::Failed {
                    stage: ExecutionStage::Policy,
                    reason: ExecutionFailureReason::DeadlineExceeded,
                    occurred_at,
                },
                ExecutionEventPayload::DeadlineExceeded {
                    stage: ExecutionStage::Policy,
                    deadline_at,
                    detected_at,
                },
            ) if cause_index == 11
                && deadline_at.as_nanos() == max_duration_nanos
                && occurred_at == detected_at
                && detected_at.checked_duration_since(deadline_at).is_ok()
                && deadline_at
                    .checked_duration_since(admission.validity.issued_at())
                    .is_ok()
                && admission
                    .validity
                    .expires_at()
                    .checked_duration_since(deadline_at)
                    .is_ok_and(|duration| !duration.is_zero()) =>
            {
                (FallbackTrigger::DeadlineExceeded, occurred_at)
            }
            _ => return false,
        };
    let ExecutionEventPayload::FallbackStarted {
        action_id,
        trigger,
        orphan_behavior: kinetra_core::OrphanBehavior::ControlledStop,
        started_at,
    } = spine[fallback_index].event.payload()
    else {
        return false;
    };
    if trigger != expected_trigger
        || started_at.checked_duration_since(cause_at).is_err()
        || primary.is_some_and(|(action, _)| action.action_id() == action_id)
    {
        return false;
    }
    let Some(remaining) = remaining.checked_sub(1) else {
        return false;
    };
    let Some((_, Some(observation))) = gripper_terminal_cycle(
        &spine[fallback_index..fallback_index + 6],
        &admission,
        remaining,
        true,
    ) else {
        return false;
    };
    matches!(spine[spine.len() - 2].event.payload(), ExecutionEventPayload::FallbackVerified {
        action_id: verified_action, conclusion: VerificationConclusion::Verified, verified_at,
    } if verified_action == action_id && observation.velocity() == kinetra_core::GripperVelocity::ZERO
        && verified_at.checked_duration_since(observation.observed_at()).is_ok()
        && receipt.recorded_at().checked_duration_since(verified_at).is_ok())
}

fn gripper_terminal_admission(spine: &[RetainedExecutionEvent]) -> Option<AdmissionEvidence> {
    let ExecutionEventPayload::Requested {
        intent_id,
        principal_id,
        capability_id,
        device_id,
        ..
    } = spine[0].event.payload()
    else {
        return None;
    };
    let ExecutionEventPayload::AuthorityAllowed {
        evaluation: authority,
    } = spine[1].event.payload()
    else {
        return None;
    };
    let ExecutionEventPayload::IntentAllowed { evaluation } = spine[2].event.payload() else {
        return None;
    };
    let ExecutionEventPayload::PermitIssued {
        subject,
        scope,
        validity,
        evidence,
        resource_lease,
    } = spine[3].event.payload()
    else {
        return None;
    };
    (subject.execution_id() == spine[0].event.execution_id()
        && subject.intent_id() == intent_id
        && subject.principal_id() == principal_id
        && subject.authority_id() == authority.authority_id()
        && authority.principal_id() == principal_id
        && authority.capability_id() == capability_id
        && authority.device_id() == device_id
        && scope.capability_id() == capability_id
        && scope.device_id() == device_id
        && scope.orphan_behavior() == kinetra_core::OrphanBehavior::ControlledStop
        && evidence.evaluation() == evaluation
        && evaluation
            .evaluated_at()
            .checked_duration_since(authority.evaluated_at())
            .is_ok()
        && validity
            .issued_at()
            .checked_duration_since(evaluation.evaluated_at())
            .is_ok()
        && authority
            .valid_until()
            .checked_duration_since(validity.expires_at())
            .is_ok())
    .then_some(AdmissionEvidence {
        intent_id,
        device_id,
        resource_lease,
        subject,
        scope,
        validity,
        state: evidence,
    })
}

#[allow(clippy::too_many_lines)]
fn gripper_terminal_cycle(
    cycle: &[RetainedExecutionEvent],
    admission: &AdmissionEvidence,
    remaining: u32,
    fallback: bool,
) -> Option<(
    PermittedActionEvidence,
    Option<kinetra_core::GripperObservation>,
)> {
    if ![5, 6].contains(&cycle.len()) {
        return None;
    }
    let ExecutionEventPayload::CommandAllowed {
        action_id,
        evaluation,
    } = cycle[1].event.payload()
    else {
        return None;
    };
    let first_matches = match cycle[0].event.payload() {
        ExecutionEventPayload::PolicyProduced {
            action_id: policy_action,
            state_source,
            state_version,
            ..
        } => {
            !fallback
                && policy_action == action_id
                && state_source == evaluation.state_source()
                && state_version == evaluation.state_version()
        }
        ExecutionEventPayload::FallbackStarted {
            action_id: fallback_action,
            ..
        } => fallback && fallback_action == action_id,
        _ => false,
    };
    let ExecutionEventPayload::PermitUsed {
        evidence: action,
        remaining_uses,
    } = cycle[2].event.payload()
    else {
        return None;
    };
    let ExecutionEventPayload::Dispatched {
        action_id: sent_action,
        device_id,
        dispatched_at,
    } = cycle[3].event.payload()
    else {
        return None;
    };
    let ExecutionEventPayload::Acknowledged {
        acknowledgement: ack,
    } = cycle[4].event.payload()
    else {
        return None;
    };
    if !first_matches
        || remaining_uses != remaining
        || action.action_id() != action_id
        || action.command_evaluation() != evaluation
        || action.command_finding().is_some()
        || evaluation.state_source() != admission.state.evaluation().state_source()
        || evaluation.state_version() < admission.state.evaluation().state_version()
        || action.subject() != admission.subject
        || action.scope() != admission.scope
        || action.validity() != admission.validity
        || action.permit_evidence() != admission.state
        || action.resource_lease() != admission.resource_lease
        || sent_action != action_id
        || device_id != admission.device_id
        || dispatched_at
            .checked_duration_since(action.used_at())
            .is_err()
        || !admission
            .validity
            .expires_at()
            .checked_duration_since(dispatched_at)
            .is_ok_and(|duration| !duration.is_zero())
        || ack.action_id() != action_id
        || ack.device_id() != device_id
        || ack.execution_id() != admission.subject.execution_id()
        || ack.intent_id() != admission.intent_id
        || ack.dispatched_at() != dispatched_at
    {
        return None;
    }
    let observation = if cycle.len() == 6 {
        let ExecutionEventPayload::GripperObserved { observation } = cycle[5].event.payload()
        else {
            return None;
        };
        if observation.device_id() != device_id
            || observation
                .observed_at()
                .checked_duration_since(ack.acknowledged_at())
                .is_err()
        {
            return None;
        }
        Some(observation)
    } else {
        None
    };
    Some((action, observation))
}

#[derive(Clone, Copy)]
struct AdmissionEvidence {
    intent_id: IntentId,
    device_id: DeviceId,
    resource_lease: Option<kinetra_core::ResourceLease>,
    subject: PermitSubject,
    scope: PermitScope,
    validity: PermitValidity,
    state: PermitStateEvidence,
}

fn validate_admission(
    retained: &[RetainedExecutionEvent],
    execution_id: ExecutionId,
    semantic: SemanticEvidence,
) -> Option<AdmissionEvidence> {
    validate_admission_fields(
        [&retained[4], &retained[5], &retained[6], &retained[7]],
        execution_id,
        semantic,
        10,
    )
}

fn validate_admission_fields(
    fields: [&RetainedExecutionEvent; 4],
    execution_id: ExecutionId,
    semantic: SemanticEvidence,
    use_limit: u32,
) -> Option<AdmissionEvidence> {
    let ExecutionEventPayload::AuthorityAllowed {
        evaluation: authority,
    } = fields[0].event.payload()
    else {
        return None;
    };
    if authority.principal_id() != semantic.principal
        || authority.capability_id() != semantic.capability
        || authority.device_id() != semantic.device
    {
        return None;
    }
    let (intent_safety, intent_finding) = match fields[1].event.payload() {
        ExecutionEventPayload::IntentAllowed { evaluation } => (evaluation, None),
        ExecutionEventPayload::IntentClamped { finding } => (finding.evaluation(), Some(finding)),
        _ => return None,
    };
    let ExecutionEventPayload::PermitIssued {
        subject,
        scope,
        validity,
        evidence,
        resource_lease,
    } = fields[2].event.payload()
    else {
        return None;
    };
    let permit_matches = subject.execution_id() == execution_id
        && subject.intent_id() == semantic.intent
        && subject.principal_id() == semantic.principal
        && subject.authority_id() == authority.authority_id()
        && scope.capability_id() == semantic.capability
        && scope.device_id() == semantic.device
        && evidence.evaluation() == intent_safety
        && evidence.finding() == intent_finding
        && validity.use_limit().get() == use_limit
        && validity
            .issued_at()
            .checked_duration_since(authority.evaluated_at())
            .is_ok()
        && authority
            .valid_until()
            .checked_duration_since(validity.expires_at())
            .is_ok();
    let watchdog_matches = matches!(
        fields[3].event.payload(),
        ExecutionEventPayload::WatchdogArmed {
            session_id,
            heartbeat_at,
            valid_until,
            armed_at,
        }
            if session_id == semantic.session
                && valid_until.checked_duration_since(heartbeat_at).is_ok()
                && armed_at == validity.issued_at()
    );
    (permit_matches && watchdog_matches).then_some(AdmissionEvidence {
        intent_id: semantic.intent,
        device_id: semantic.device,
        resource_lease,
        subject,
        scope,
        validity,
        state: evidence,
    })
}

#[derive(Clone, Copy)]
struct CycleEvidence {
    action: PermittedActionEvidence,
    acknowledgement: DeviceDispatchAck,
    observation: MotionObservation,
}

fn validate_command_cycle(
    retained: &[RetainedExecutionEvent],
    base: usize,
    remaining_uses: u32,
    execution_id: ExecutionId,
    admission: &AdmissionEvidence,
) -> Option<(PermittedActionEvidence, DeviceDispatchAck)> {
    validate_command_fields(
        [
            &retained[base],
            &retained[base + 1],
            &retained[base + 2],
            &retained[base + 3],
            &retained[base + 4],
        ],
        remaining_uses,
        execution_id,
        admission,
    )
}

fn validate_command_fields(
    fields: [&RetainedExecutionEvent; 5],
    remaining_uses: u32,
    execution_id: ExecutionId,
    admission: &AdmissionEvidence,
) -> Option<(PermittedActionEvidence, DeviceDispatchAck)> {
    let ExecutionEventPayload::CommandAllowed {
        action_id: command_action,
        evaluation: command_evaluation,
    } = fields[1].event.payload()
    else {
        return None;
    };
    let (action_id, state_source, state_version) = match fields[0].event.payload() {
        ExecutionEventPayload::PolicyProduced {
            action_id,
            state_source,
            state_version,
            ..
        } => (action_id, state_source, state_version),
        ExecutionEventPayload::FallbackStarted { action_id, .. } => (
            action_id,
            command_evaluation.state_source(),
            command_evaluation.state_version(),
        ),
        _ => return None,
    };
    let ExecutionEventPayload::PermitUsed {
        evidence: action,
        remaining_uses: actual_remaining,
    } = fields[2].event.payload()
    else {
        return None;
    };
    let ExecutionEventPayload::Dispatched {
        action_id: dispatched_action,
        device_id: dispatched_device,
        dispatched_at,
    } = fields[3].event.payload()
    else {
        return None;
    };
    let ExecutionEventPayload::Acknowledged { acknowledgement } = fields[4].event.payload() else {
        return None;
    };
    let matches = command_action == action_id
        && state_source == admission.state.evaluation().state_source()
        && state_version >= admission.state.evaluation().state_version()
        && command_evaluation.state_source() == state_source
        && command_evaluation.state_version() == state_version
        && action.action_id() == action_id
        && action.command_evaluation() == command_evaluation
        && action.permit_evidence() == admission.state
        && action.resource_lease() == admission.resource_lease
        && action.scope() == admission.scope
        && action.subject() == admission.subject
        && action.validity() == admission.validity
        && actual_remaining == remaining_uses
        && dispatched_action == action_id
        && dispatched_device == admission.device_id
        && dispatched_at
            .checked_duration_since(action.used_at())
            .is_ok()
        && admission
            .validity
            .expires_at()
            .checked_duration_since(dispatched_at)
            .is_ok_and(|remaining| !remaining.is_zero())
        && acknowledgement.action_id() == action_id
        && acknowledgement.device_id() == admission.device_id
        && acknowledgement.execution_id() == execution_id
        && acknowledgement.intent_id() == admission.intent_id
        && acknowledgement.dispatched_at() == dispatched_at;
    matches.then_some((action, acknowledgement))
}

fn validate_cycle(
    retained: &[RetainedExecutionEvent],
    base: usize,
    remaining_uses: u32,
    execution_id: ExecutionId,
    admission: &AdmissionEvidence,
) -> Option<CycleEvidence> {
    let (action, acknowledgement) =
        validate_command_cycle(retained, base, remaining_uses, execution_id, admission)?;
    let ExecutionEventPayload::Observed { observation } = retained[base + 5].event.payload() else {
        return None;
    };
    (observation.device_id() == admission.device_id
        && observation
            .observed_at()
            .checked_duration_since(acknowledgement.acknowledged_at())
            .is_ok())
    .then_some(CycleEvidence {
        action,
        acknowledgement,
        observation,
    })
}

fn validate_completion(
    retained: &[RetainedExecutionEvent],
    target: PlanarPose,
    receipt: &VerifiedMotionReceipt,
    final_cycle: &CycleEvidence,
) -> bool {
    let ExecutionEventPayload::VerificationCompleted {
        conclusion: VerificationConclusion::Verified,
        verified_at,
    } = retained[retained.len() - 1].event.payload()
    else {
        return false;
    };
    receipt.action_evidence() == final_cycle.action
        && receipt.acknowledgement() == final_cycle.acknowledgement
        && *receipt.observation() == final_cycle.observation
        && receipt.verification().target() == target
        && receipt.verification().observed() == final_cycle.observation.pose()
        && receipt.verification().verified_at() == verified_at
        && receipt.conclusion() == VerificationConclusion::Verified
}

#[cfg(test)]
mod heartbeat_tests {
    use super::*;

    #[test]
    fn worker_heartbeat_deadline_is_exclusive_and_only_progress_renews_it() {
        let origin = Instant::now();
        let mut heartbeat = WorkerHeartbeatDeadline::new(origin);
        let first = origin + Duration::from_millis(100);
        heartbeat
            .observe(4, first)
            .expect("strictly newer control progress renews heartbeat");
        assert!(matches!(
            heartbeat.observe(4, first + Duration::from_millis(1)),
            Err(InvocationError::InvalidEvidence)
        ));
        let exact_deadline = first + WORKER_HEARTBEAT_TIMEOUT;
        assert!(matches!(
            heartbeat.remaining(exact_deadline),
            Err(InvocationError::WorkerHeartbeatTimeout)
        ));
        assert!(matches!(
            heartbeat.observe(8, exact_deadline),
            Err(InvocationError::WorkerHeartbeatTimeout)
        ));
    }
}

#[cfg(test)]
mod deadline_tests {
    use super::*;

    fn admission_fixture() -> Vec<RetainedExecutionEvent> {
        // Synthetic expired admission using the captured Skill/intent prefix;
        // this is not represented as another real process capture.
        let mut events = fixture();
        let ExecutionEventPayload::WatchdogArmed {
            session_id,
            heartbeat_at,
            valid_until,
            armed_at,
        } = events[7].event.payload()
        else {
            panic!("captured watchdog");
        };
        events.truncate(6);
        let execution = events[0].event.execution_id();
        let episode = events[0].event.episode_id();
        let receipt = ExecutionTerminalReceipt::new(
            execution,
            IntentId::from_u128(3),
            ExecutionTermination::Failed {
                stage: ExecutionStage::Permit,
                reason: ExecutionFailureReason::DeadlineExceeded,
                occurred_at: armed_at,
            },
            armed_at,
        )
        .expect("terminal");
        for (sequence, payload) in [
            (
                6,
                ExecutionEventPayload::AdmissionLeaseExpired {
                    session_id,
                    heartbeat_at,
                    valid_until,
                    checked_at: valid_until,
                    rejected_at: armed_at,
                },
            ),
            (7, ExecutionEventPayload::Terminal { receipt }),
        ] {
            events.push(RetainedExecutionEvent {
                event: ExecutionEvent::new(
                    kinetra_core::EventId::from_u128(u128::from(sequence + 1)),
                    episode,
                    execution,
                    kinetra_core::EventSequence::new(sequence),
                    armed_at,
                    payload,
                )
                .expect("coherent admission event"),
            });
        }
        events
    }

    fn validate_admission_fixture(events: &[RetainedExecutionEvent]) -> bool {
        let Some(ExecutionEventPayload::Terminal { receipt }) =
            events.last().map(|entry| entry.event.payload())
        else {
            return false;
        };
        validate_expired_admission_stream(
            events,
            InvocationId::from_u128(1),
            ExecutionId::from_u128(2),
            PlanarPose::new(kinetra_core::FrameId::from_u128(2), 1.0, 0.0, 0.0).expect("target"),
            receipt,
        )
    }

    #[test]
    fn expired_admission_retains_both_clocks_and_validates_the_terminal_receipt() {
        let events = admission_fixture();
        assert!(validate_admission_fixture(&events));
        let ExecutionEventPayload::AdmissionLeaseExpired {
            heartbeat_at,
            rejected_at,
            ..
        } = events[6].event.payload()
        else {
            panic!("lease expiry");
        };
        let ExecutionEventPayload::Terminal { receipt } = events[7].event.payload() else {
            panic!("terminal");
        };
        let batch = wire::ExecutionEventBatch {
            first_sequence: 0,
            events: events
                .iter()
                .map(|entry| {
                    kinetra_protocol::encode_execution_event(&entry.event).expect("encode")
                })
                .collect(),
            non_success_receipt: Some(kinetra_protocol::encode_terminal_receipt(receipt)),
            ..Default::default()
        };
        let mut invalid_clock = EvidenceBatchAccumulator::new();
        assert!(
            invalid_clock
                .retain(
                    batch.clone(),
                    receipt.execution_id(),
                    ClockId::new(999).expect("other clock"),
                    rejected_at.domain().id()
                )
                .is_err()
        );
        let mut store = EvidenceBatchAccumulator::new();
        let retained = store
            .retain(
                batch,
                receipt.execution_id(),
                heartbeat_at.domain().id(),
                rejected_at.domain().id(),
            )
            .expect("both clocks bound to generation");
        assert_eq!(
            store
                .validate_terminal_receipt(
                    InvocationId::from_u128(1),
                    receipt.execution_id(),
                    PlanarPose::new(kinetra_core::FrameId::from_u128(2), 1.0, 0.0, 0.0)
                        .expect("target"),
                    retained.non_success.expect("non-success evidence"),
                    false,
                    false
                )
                .expect("admission failure accepted"),
            receipt
        );
    }

    #[test]
    fn expired_admission_requires_cause_session_and_no_actuation() {
        let original = admission_fixture();
        let ExecutionEventPayload::AdmissionLeaseExpired {
            session_id,
            heartbeat_at,
            valid_until,
            checked_at,
            rejected_at,
        } = original[6].event.payload()
        else {
            panic!("expiry");
        };
        for payload in [
            ExecutionEventPayload::AdmissionLeaseExpired {
                session_id: SessionId::from_u128(999),
                heartbeat_at,
                valid_until,
                checked_at,
                rejected_at,
            },
            ExecutionEventPayload::AdmissionLeaseExpired {
                session_id,
                heartbeat_at,
                valid_until,
                checked_at: heartbeat_at,
                rejected_at,
            },
            ExecutionEventPayload::AdmissionLeaseExpired {
                session_id,
                heartbeat_at,
                valid_until: heartbeat_at,
                checked_at,
                rejected_at,
            },
            ExecutionEventPayload::Dispatched {
                action_id: kinetra_core::ActionId::from_u128(99),
                device_id: DeviceId::from_u128(3),
                dispatched_at: rejected_at,
            },
        ] {
            let mut mutated = original.clone();
            replace(&mut mutated[6], &payload);
            assert!(!validate_admission_fixture(&mutated));
        }
        let ExecutionEventPayload::Terminal { receipt } = original[7].event.payload() else {
            panic!("admission terminal");
        };
        let mut wrong_cause = original.clone();
        replace(
            &mut wrong_cause[7],
            &ExecutionEventPayload::Terminal {
                receipt: ExecutionTerminalReceipt::new(
                    receipt.execution_id(),
                    receipt.intent_id(),
                    ExecutionTermination::Failed {
                        stage: ExecutionStage::Policy,
                        reason: ExecutionFailureReason::DeadlineExceeded,
                        occurred_at: rejected_at,
                    },
                    receipt.recorded_at(),
                )
                .expect("structurally valid wrong stage"),
            },
        );
        assert!(!validate_admission_fixture(&wrong_cause));
        // A terminal claim without its cause does not become valid after renumbering.
        let mut missing = original;
        missing.remove(6);
        assert!(!validate_admission_fixture(&missing));
    }

    // Captured by the real supervisor/portable worker at target x=1, duration=2 s.
    // See docs/audit-0.6-terminal-evidence.md for provenance and limitations.
    fn fixture() -> Vec<RetainedExecutionEvent> {
        let hex: String = include_str!("deadline_fixture.hex")
            .split_whitespace()
            .collect();
        let bytes: Vec<_> = (0..hex.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).expect("hex fixture"))
            .collect();
        kinetra_protocol::EpisodeArchive::<64, 1>::decode(&bytes)
            .expect("sealed real trace")
            .events()
            .iter()
            .copied()
            .map(|event| RetainedExecutionEvent { event })
            .collect()
    }

    fn valid(events: &[RetainedExecutionEvent]) -> bool {
        let Some(ExecutionEventPayload::Terminal { receipt }) =
            events.last().map(|entry| entry.event.payload())
        else {
            return false;
        };
        validate_deadline_stream(
            events,
            InvocationId::from_u128(1),
            ExecutionId::from_u128(2),
            PlanarPose::new(kinetra_core::FrameId::from_u128(2), 1.0, 0.0, 0.0).expect("target"),
            receipt,
        )
    }

    fn replace(entry: &mut RetainedExecutionEvent, payload: &ExecutionEventPayload) {
        let old = entry.event;
        entry.event = ExecutionEvent::new(
            old.event_id(),
            old.episode_id(),
            old.execution_id(),
            old.sequence(),
            old.recorded_at(),
            *payload,
        )
        .expect("structurally coherent mutation");
    }

    #[test]
    fn deferred_stop_observation_keeps_its_time_after_renewal() {
        let mut events = fixture();
        let index = events
            .iter()
            .rposition(|entry| {
                matches!(
                    entry.event.payload(), ExecutionEventPayload::Observed { observation }
                        if observation.velocity().is_stationary()
                )
            })
            .expect("captured stationary observation");
        let observed = events[index].event;
        assert!(observed.recorded_at().as_nanos() > observed.evidence_at().as_nanos());
        let (session_id, received_at, valid_until) = events[..index]
            .iter()
            .rev()
            .find_map(|entry| match entry.event.payload() {
                ExecutionEventPayload::WatchdogHeartbeat {
                    session_id,
                    received_at,
                    valid_until,
                    ..
                } => Some((session_id, received_at, valid_until)),
                ExecutionEventPayload::WatchdogArmed {
                    session_id,
                    heartbeat_at,
                    valid_until,
                    ..
                } => Some((session_id, heartbeat_at, valid_until)),
                _ => None,
            })
            .expect("previous watchdog lease");
        let renewal = ExecutionEvent::new(
            kinetra_core::EventId::from_u128(999),
            observed.episode_id(),
            observed.execution_id(),
            observed.sequence(),
            observed.recorded_at(),
            ExecutionEventPayload::WatchdogHeartbeat {
                session_id,
                received_at: received_at
                    .checked_add(Duration::from_nanos(1))
                    .expect("time"),
                valid_until: valid_until
                    .checked_add(Duration::from_nanos(1))
                    .expect("deadline"),
                applied_at: observed.recorded_at(),
            },
        )
        .expect("coherent deferred renewal");
        events.insert(index, RetainedExecutionEvent { event: renewal });
        for (sequence, entry) in events.iter_mut().enumerate() {
            let old = entry.event;
            entry.event = ExecutionEvent::new(
                old.event_id(),
                old.episode_id(),
                old.execution_id(),
                kinetra_core::EventSequence::new(u64::try_from(sequence).expect("bounded")),
                old.recorded_at(),
                old.payload(),
            )
            .expect("renumbered capture");
        }
        assert!(full_stream_is_valid(&events));
        assert!(
            valid(&events),
            "exact failure and stationary stop still join"
        );
        let ExecutionEventPayload::Acknowledged { acknowledgement } =
            events[index - 1].event.payload()
        else {
            panic!("preceding ACK");
        };
        let ExecutionEventPayload::Observed { observation } = observed.payload() else {
            panic!("observation");
        };
        replace(
            &mut events[index + 1],
            &ExecutionEventPayload::Observed {
                observation: MotionObservation::new(
                    observation.device_id(),
                    Timestamp::from_nanos(
                        acknowledgement.acknowledged_at().domain(),
                        acknowledgement.acknowledged_at().as_nanos() - 1,
                    ),
                    observation.pose(),
                    observation.velocity(),
                ),
            },
        );
        assert!(
            !valid(&events),
            "backdating before the command ACK must fail"
        );
    }

    fn recording_fixture() -> Vec<RetainedExecutionEvent> {
        let mut events = fixture();
        let index = events
            .iter()
            .position(|entry| entry.event.kind() == ExecutionEventKind::DeadlineExceeded)
            .expect("captured failure");
        let ExecutionEventPayload::DeadlineExceeded { detected_at, .. } =
            events[index].event.payload()
        else {
            panic!("failure");
        };
        replace(
            &mut events[index],
            &ExecutionEventPayload::RecordingDegraded { detected_at },
        );
        let ExecutionEventPayload::FallbackStarted {
            action_id,
            orphan_behavior,
            started_at,
            ..
        } = events[index + 1].event.payload()
        else {
            panic!("stop");
        };
        replace(
            &mut events[index + 1],
            &ExecutionEventPayload::FallbackStarted {
                action_id,
                orphan_behavior,
                started_at,
                trigger: FallbackTrigger::RecordingDegraded,
            },
        );
        let last = events.len() - 1;
        let ExecutionEventPayload::Terminal { receipt } = events[last].event.payload() else {
            panic!("terminal");
        };
        let receipt = ExecutionTerminalReceipt::new(
            receipt.execution_id(),
            receipt.intent_id(),
            ExecutionTermination::Failed {
                stage: ExecutionStage::Recording,
                reason: ExecutionFailureReason::RecordingDegraded,
                occurred_at: detected_at,
            },
            receipt.recorded_at(),
        )
        .expect("typed failure");
        replace(
            &mut events[last],
            &ExecutionEventPayload::Terminal { receipt },
        );
        events
    }

    #[test]
    fn rejected_terminal_reports_stage_and_keeps_claim_untrusted() {
        let original = fixture();
        let ExecutionEventPayload::Terminal { receipt } =
            original.last().expect("terminal").event.payload()
        else {
            panic!("terminal receipt");
        };
        let target =
            PlanarPose::new(kinetra_core::FrameId::from_u128(2), 1.0, 0.0, 0.0).expect("target");
        let check = |events: Vec<RetainedExecutionEvent>, target: PlanarPose| {
            let mut accumulator = EvidenceBatchAccumulator::new();
            accumulator.retained = events;
            accumulator.validate_terminal_receipt(
                InvocationId::from_u128(1),
                ExecutionId::from_u128(2),
                target,
                kinetra_protocol::encode_terminal_receipt(receipt),
                false,
                false,
            )
        };
        assert_eq!(
            check(original.clone(), target).expect("complete receipt"),
            receipt
        );
        for (events, target, expected) in [
            (Vec::new(), target, TerminalEvidenceRejectionStage::Stream),
            (
                original.clone(),
                PlanarPose::new(target.frame(), 2.0, 0.0, 0.0).expect("other target"),
                TerminalEvidenceRejectionStage::Semantic,
            ),
            (
                original[..original.len() - 1].to_vec(),
                target,
                TerminalEvidenceRejectionStage::Profile,
            ),
        ] {
            let error =
                check(events, target).expect_err("rejected evidence cannot produce a receipt");
            let InvocationError::TerminalEvidenceRejected(diagnostic) = &error else {
                panic!("typed diagnostic");
            };
            assert_eq!(diagnostic.stage, expected);
            assert_eq!(diagnostic.claimed_termination, receipt.termination());
            assert!(std::error::Error::source(&error).is_some());
            assert!(error.to_string().contains("TerminalEvidenceRejected"));
        }
        let mut wrong_owner = original;
        let index = wrong_owner
            .iter()
            .position(|entry| entry.event.kind() == ExecutionEventKind::WatchdogHeartbeat)
            .expect("captured renewal");
        let ExecutionEventPayload::WatchdogHeartbeat {
            received_at,
            valid_until,
            applied_at,
            ..
        } = wrong_owner[index].event.payload()
        else {
            panic!("renewal");
        };
        replace(
            &mut wrong_owner[index],
            &ExecutionEventPayload::WatchdogHeartbeat {
                session_id: SessionId::from_u128(999),
                received_at,
                valid_until,
                applied_at,
            },
        );
        assert!(matches!(check(wrong_owner, target),
            Err(InvocationError::TerminalEvidenceRejected(diagnostic))
                if diagnostic.stage == TerminalEvidenceRejectionStage::Watchdog));
    }

    #[test]
    fn recording_failure_profile_requires_exact_cause_and_stationary_stop() {
        let mut events = recording_fixture();
        let ExecutionEventPayload::Terminal { receipt } =
            events.last().expect("terminal").event.payload()
        else {
            panic!("receipt");
        };
        let check = |events: &[RetainedExecutionEvent]| {
            validate_motion_failure_stream(
                events,
                InvocationId::from_u128(1),
                ExecutionId::from_u128(2),
                PlanarPose::new(kinetra_core::FrameId::from_u128(2), 1.0, 0.0, 0.0)
                    .expect("target"),
                receipt,
                FallbackTrigger::RecordingDegraded,
            )
        };
        assert!(check(&events));
        let mut accumulator = EvidenceBatchAccumulator::new();
        accumulator.retained = events.clone();
        assert_eq!(
            accumulator
                .validate_terminal_receipt(
                    InvocationId::from_u128(1),
                    ExecutionId::from_u128(2),
                    PlanarPose::new(kinetra_core::FrameId::from_u128(2), 1.0, 0.0, 0.0)
                        .expect("target"),
                    kinetra_protocol::encode_terminal_receipt(receipt),
                    false,
                    false
                )
                .expect("complete recording failure is accepted"),
            receipt
        );
        assert!(
            !valid(&events),
            "recording failure cannot claim deadline failure"
        );
        for index in 0..events.len() {
            if events[index].event.kind() == ExecutionEventKind::WatchdogHeartbeat {
                continue;
            }
            let mut missing = events.clone();
            missing.remove(index);
            assert!(
                !check(&missing),
                "every physical and safety predecessor is required"
            );
        }
        let index = events
            .iter()
            .position(|entry| entry.event.kind() == ExecutionEventKind::RecordingDegraded)
            .expect("failure cause");
        let ExecutionEventPayload::FallbackStarted {
            action_id,
            orphan_behavior,
            started_at,
            ..
        } = events[index + 1].event.payload()
        else {
            panic!("fallback");
        };
        replace(
            &mut events[index + 1],
            &ExecutionEventPayload::FallbackStarted {
                action_id,
                orphan_behavior,
                started_at,
                trigger: FallbackTrigger::DeadlineExceeded,
            },
        );
        assert!(!check(&events), "substituted failure cause is rejected");
    }

    #[test]
    fn deadline_validation_rejects_missing_evidence_even_after_renumbering() {
        let original = fixture();
        assert!(valid(&original));
        for index in 0..original.len() {
            if original[index].event.kind() == ExecutionEventKind::WatchdogHeartbeat {
                continue;
            }
            let mut events = original.clone();
            events.remove(index);
            for (sequence, entry) in events.iter_mut().enumerate() {
                let old = entry.event;
                entry.event = ExecutionEvent::new(
                    old.event_id(),
                    old.episode_id(),
                    old.execution_id(),
                    kinetra_core::EventSequence::new(u64::try_from(sequence).expect("bounded")),
                    old.recorded_at(),
                    old.payload(),
                )
                .expect("renumbered event");
            }
            assert!(
                !valid(&events),
                "missing {:?} must not prove stop",
                original[index].event.kind()
            );
        }
    }

    #[test]
    fn deadline_validation_requires_exact_failure_permit_and_physical_stop() {
        let original = fixture();
        for index in 0..original.len() {
            let payload = match original[index].event.payload() {
                ExecutionEventPayload::DeadlineExceeded {
                    stage,
                    deadline_at,
                    detected_at,
                } => ExecutionEventPayload::DeadlineExceeded {
                    stage,
                    deadline_at: Timestamp::from_nanos(
                        deadline_at.domain(),
                        deadline_at.as_nanos() - 1,
                    ),
                    detected_at,
                },
                ExecutionEventPayload::FallbackStarted {
                    action_id,
                    orphan_behavior,
                    started_at,
                    ..
                } => ExecutionEventPayload::FallbackStarted {
                    action_id,
                    trigger: FallbackTrigger::Cancellation,
                    orphan_behavior,
                    started_at,
                },
                ExecutionEventPayload::PermitUsed {
                    evidence,
                    remaining_uses,
                } => ExecutionEventPayload::PermitUsed {
                    evidence,
                    remaining_uses: remaining_uses + 1,
                },
                ExecutionEventPayload::Dispatched {
                    action_id,
                    dispatched_at,
                    ..
                } => ExecutionEventPayload::Dispatched {
                    action_id,
                    device_id: DeviceId::from_u128(999),
                    dispatched_at,
                },
                ExecutionEventPayload::Observed { observation }
                    if observation.velocity().is_stationary() =>
                {
                    ExecutionEventPayload::Observed {
                        observation: MotionObservation::new(
                            observation.device_id(),
                            observation.observed_at(),
                            observation.pose(),
                            kinetra_core::PlanarVelocity::new(
                                observation.velocity().frame(),
                                0.01,
                                0.0,
                                0.0,
                            )
                            .expect("moving"),
                        ),
                    }
                }
                ExecutionEventPayload::FallbackVerified {
                    action_id,
                    verified_at,
                    ..
                } => ExecutionEventPayload::FallbackVerified {
                    action_id,
                    conclusion: VerificationConclusion::OutcomeMismatch,
                    verified_at,
                },
                _ => continue,
            };
            let mut events = original.clone();
            replace(&mut events[index], &payload);
            assert!(
                !valid(&events),
                "tampered {:?} must fail closed",
                original[index].event.kind()
            );
        }
    }
}

#[cfg(test)]
mod gripper_receipt_tests {
    use super::*;

    // Captured from a real supervisor/portable worker Open invocation after
    // the independent 40 mm fixture change; the file is a V1 event-batch body.
    fn fixture() -> (Vec<RetainedExecutionEvent>, VerifiedGripperReceipt) {
        let hex: String = include_str!("gripper_fixture.hex")
            .split_whitespace()
            .collect();
        let bytes: Vec<_> = (0..hex.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).expect("hex"))
            .collect();
        let batch: wire::ExecutionEventBatch = decode_body(&bytes).expect("captured batch");
        let receipt = decode_verified_gripper_receipt(batch.gripper_receipt.expect("receipt"))
            .expect("decode receipt");
        let events = batch
            .events
            .into_iter()
            .map(|event| RetainedExecutionEvent {
                event: decode_execution_event(event).expect("decode event"),
            })
            .collect();
        (events, receipt)
    }

    fn session(events: &[RetainedExecutionEvent]) -> SessionId {
        let ExecutionEventPayload::WatchdogArmed { session_id, .. } = events[4].event.payload()
        else {
            panic!("session");
        };
        session_id
    }

    fn valid(events: &[RetainedExecutionEvent], receipt: &VerifiedGripperReceipt) -> bool {
        validate_gripper_stream(
            events,
            receipt.action_evidence().subject().execution_id(),
            session(&fixture().0),
            1_000_000_000,
            kinetra_core::GripperIntent::Open,
            receipt,
        )
    }

    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "finite mutation table keeps each evidence substitution visible together"
    )]
    fn real_gripper_trace_binds_every_receipt_stage() {
        let (original, receipt) = fixture();
        assert!(valid(&original, &receipt));
        for index in [0, 1, 2, 3, 5, 6, 7, 8, 9, 11] {
            let old = original[index].event;
            let payload = match old.payload() {
                ExecutionEventPayload::Requested {
                    intent_id,
                    capability_id,
                    device_id,
                    requested_at,
                    ..
                } => ExecutionEventPayload::Requested {
                    intent_id,
                    principal_id: PrincipalId::from_u128(999),
                    capability_id,
                    device_id,
                    requested_at,
                },
                ExecutionEventPayload::AuthorityAllowed { evaluation } => {
                    ExecutionEventPayload::AuthorityAllowed {
                        evaluation: kinetra_core::AuthorityEvaluation::new(
                            kinetra_core::AuthorityId::from_u128(999),
                            evaluation.principal_id(),
                            evaluation.capability_id(),
                            evaluation.device_id(),
                            evaluation.evaluated_at(),
                            evaluation.valid_until(),
                        )
                        .expect("substituted authority"),
                    }
                }
                ExecutionEventPayload::PermitIssued {
                    subject,
                    scope,
                    validity,
                    evidence,
                    resource_lease,
                } => ExecutionEventPayload::PermitIssued {
                    subject: PermitSubject::new(
                        subject.execution_id(),
                        subject.intent_id(),
                        PrincipalId::from_u128(999),
                        subject.authority_id(),
                    ),
                    scope,
                    validity,
                    evidence,
                    resource_lease,
                },
                ExecutionEventPayload::IntentAllowed { evaluation } => {
                    ExecutionEventPayload::IntentAllowed {
                        evaluation: kinetra_core::SafetyEvaluation::new(
                            evaluation.evaluated_at(),
                            evaluation.state_source(),
                            kinetra_core::StateVersion::new(999),
                        ),
                    }
                }
                ExecutionEventPayload::PolicyProduced {
                    action_id,
                    policy_id,
                    produced_at,
                    state_source,
                    ..
                } => ExecutionEventPayload::PolicyProduced {
                    action_id,
                    policy_id,
                    produced_at,
                    state_source,
                    state_version: kinetra_core::StateVersion::new(999),
                },
                ExecutionEventPayload::CommandAllowed { evaluation, .. } => {
                    ExecutionEventPayload::CommandAllowed {
                        action_id: kinetra_core::ActionId::from_u128(999),
                        evaluation,
                    }
                }
                ExecutionEventPayload::PermitUsed {
                    evidence,
                    remaining_uses,
                } => ExecutionEventPayload::PermitUsed {
                    evidence,
                    remaining_uses: remaining_uses + 1,
                },
                ExecutionEventPayload::Dispatched {
                    action_id,
                    dispatched_at,
                    ..
                } => ExecutionEventPayload::Dispatched {
                    action_id,
                    device_id: DeviceId::from_u128(999),
                    dispatched_at,
                },
                ExecutionEventPayload::Acknowledged {
                    acknowledgement: ack,
                } => ExecutionEventPayload::Acknowledged {
                    acknowledgement: DeviceDispatchAck::new(
                        ack.device_id(),
                        ack.execution_id(),
                        ack.intent_id(),
                        kinetra_core::ActionId::from_u128(999),
                        ack.dispatched_at(),
                        ack.acknowledged_at(),
                    )
                    .expect("substituted ACK"),
                },
                ExecutionEventPayload::VerificationCompleted { verified_at, .. } => {
                    ExecutionEventPayload::VerificationCompleted {
                        conclusion: VerificationConclusion::OutcomeMismatch,
                        verified_at,
                    }
                }
                _ => panic!("mutation stage"),
            };
            let mut mutated = original.clone();
            mutated[index].event = ExecutionEvent::new(
                old.event_id(),
                old.episode_id(),
                old.execution_id(),
                old.sequence(),
                old.recorded_at(),
                payload,
            )
            .expect("structurally valid mutation");
            assert!(!valid(&mutated, &receipt), "stage {index} must bind");
        }
    }

    #[test]
    fn successful_receipt_requires_parent_session_and_exclusive_budget() {
        let (events, receipt) = fixture();
        let execution = receipt.action_evidence().subject().execution_id();
        for budget in [
            receipt.recorded_at().as_nanos() - 1,
            receipt.recorded_at().as_nanos(),
        ] {
            assert!(!validate_gripper_stream(
                &events,
                execution,
                session(&events),
                budget,
                kinetra_core::GripperIntent::Open,
                &receipt
            ));
        }
        assert!(validate_gripper_stream(
            &events,
            execution,
            session(&events),
            receipt.recorded_at().as_nanos() + 1,
            kinetra_core::GripperIntent::Open,
            &receipt
        ));
        assert!(!validate_gripper_stream(
            &events,
            execution,
            SessionId::from_u128(999),
            1_000_000_000,
            kinetra_core::GripperIntent::Open,
            &receipt
        ));
    }

    #[test]
    fn success_accepts_coherent_heartbeat_but_rejects_expired_or_substituted_renewal() {
        let (original, receipt) = fixture();
        let ExecutionEventPayload::WatchdogArmed {
            session_id,
            heartbeat_at,
            valid_until,
            ..
        } = original[4].event.payload()
        else {
            panic!("lease");
        };
        let applied_at = original[9]
            .event
            .recorded_at()
            .checked_add(Duration::from_millis(1))
            .expect("execution time");
        let received = heartbeat_at
            .checked_add(Duration::from_millis(1))
            .expect("source time");
        let renewed = valid_until
            .checked_add(Duration::from_millis(1))
            .expect("renewal");
        for (session, at, until, accepted) in [
            (session_id, received, renewed, true),
            (SessionId::from_u128(999), received, renewed, false),
            (session_id, valid_until, renewed, false),
            (session_id, received, valid_until, false),
        ] {
            let mut events = original.clone();
            events.insert(
                10,
                RetainedExecutionEvent {
                    event: ExecutionEvent::new(
                        kinetra_core::EventId::from_u128(999),
                        original[0].event.episode_id(),
                        original[0].event.execution_id(),
                        kinetra_core::EventSequence::new(10),
                        applied_at,
                        ExecutionEventPayload::WatchdogHeartbeat {
                            session_id: session,
                            valid_until: until,
                            received_at: at,
                            applied_at,
                        },
                    )
                    .expect("heartbeat"),
                },
            );
            for (sequence, entry) in events.iter_mut().enumerate().skip(11) {
                let old = entry.event;
                entry.event = ExecutionEvent::new(
                    old.event_id(),
                    old.episode_id(),
                    old.execution_id(),
                    kinetra_core::EventSequence::new(sequence as u64),
                    old.recorded_at(),
                    old.payload(),
                )
                .expect("sequence");
            }
            assert_eq!(valid(&events, &receipt), accepted);
        }
    }

    #[test]
    fn structurally_valid_receipt_cannot_substitute_ack_or_verification_metrics() {
        let (events, receipt) = fixture();
        let ack = receipt.acknowledgement();
        let shifted = DeviceDispatchAck::new(
            ack.device_id(),
            ack.execution_id(),
            ack.intent_id(),
            ack.action_id(),
            ack.dispatched_at()
                .checked_add(Duration::from_nanos(1))
                .expect("time"),
            ack.acknowledged_at()
                .checked_add(Duration::from_nanos(1))
                .expect("time"),
        )
        .expect("shifted ACK");
        let substitute = kinetra_core::ExecutionReceipt::new(
            receipt.action_evidence(),
            shifted,
            *receipt.observation(),
            *receipt.verification(),
            receipt.recorded_at(),
        )
        .expect("internally coherent receipt");
        assert!(!valid(&events, &substitute));
        for (target, force, velocity) in [(40.0, 0.0, 0.0), (80.0, 1.0, 0.0), (80.0, 0.0, 1.0)] {
            let observed = *receipt.observation();
            let verification = kinetra_protocol::VerifiedGripperEvidence::new(
                observed,
                Some(target),
                Some((observed.width().millimetres() - target).abs()),
                Some(force),
                velocity,
                None,
                VerificationConclusion::Verified,
                receipt.verification().verified_at(),
            )
            .expect("structurally valid metrics");
            let substitute = kinetra_core::ExecutionReceipt::new(
                receipt.action_evidence(),
                ack,
                observed,
                verification,
                receipt.recorded_at(),
            )
            .expect("receipt");
            assert!(!valid(&events, &substitute));
        }
    }
}

#[cfg(test)]
mod gripper_terminal_tests {
    use super::*;

    fn fixture(cancelled: bool) -> (Vec<RetainedExecutionEvent>, ExecutionTerminalReceipt) {
        let text = if cancelled {
            include_str!("gripper_cancel_fixture.hex")
        } else {
            include_str!("gripper_deadline_fixture.hex")
        };
        let hex: String = text.split_whitespace().collect();
        let bytes: Vec<_> = (0..hex.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).expect("hex"))
            .collect();
        let archive =
            kinetra_protocol::EpisodeArchive::<64, 8>::decode(&bytes).expect("real archived trace");
        let events: Vec<_> = archive
            .events()
            .iter()
            .copied()
            .map(|event| RetainedExecutionEvent { event })
            .collect();
        let ExecutionEventPayload::Terminal { receipt } =
            events.last().expect("terminal").event.payload()
        else {
            panic!("terminal");
        };
        (events, receipt)
    }

    fn fixture_session(events: &[RetainedExecutionEvent]) -> SessionId {
        events
            .iter()
            .find_map(|entry| match entry.event.payload() {
                ExecutionEventPayload::WatchdogArmed { session_id, .. } => Some(session_id),
                _ => None,
            })
            .unwrap_or(SessionId::from_u128(999))
    }

    fn valid(
        events: &[RetainedExecutionEvent],
        receipt: ExecutionTerminalReceipt,
        cancelled: bool,
    ) -> bool {
        validate_gripper_cancellation_stream(
            events,
            receipt.execution_id(),
            fixture_session(events),
            if cancelled {
                1_000_000_000
            } else {
                100_000_000
            },
            receipt,
            cancelled,
            false,
        )
    }

    fn replace(entry: &mut RetainedExecutionEvent, payload: &ExecutionEventPayload) {
        let old = entry.event;
        entry.event = ExecutionEvent::new(
            old.event_id(),
            old.episode_id(),
            old.execution_id(),
            old.sequence(),
            old.recorded_at(),
            *payload,
        )
        .expect("structurally valid mutation");
    }

    #[test]
    fn real_terminal_traces_require_execution_stages_even_after_renumbering() {
        for cancelled in [false, true] {
            let (original, receipt) = fixture(cancelled);
            assert!(valid(&original, receipt, cancelled));
            for index in 0..original.len() {
                // Heartbeats are optional renewals, not required execution stages.
                if original[index].event.kind() == ExecutionEventKind::WatchdogHeartbeat {
                    continue;
                }

                let mut events = original.clone();
                events.remove(index);
                for (sequence, entry) in events.iter_mut().enumerate() {
                    let old = entry.event;
                    entry.event = ExecutionEvent::new(
                        old.event_id(),
                        old.episode_id(),
                        old.execution_id(),
                        kinetra_core::EventSequence::new(sequence as u64),
                        old.recorded_at(),
                        old.payload(),
                    )
                    .expect("renumbered event");
                }
                assert!(
                    !valid(&events, receipt, cancelled),
                    "removed stage {index} {:?} cancelled={cancelled}",
                    original[index].event.kind()
                );
            }
        }
    }

    #[test]
    fn terminal_receipt_requires_exact_cause_origin_and_recorded_receipt() {
        for cancelled in [false, true] {
            let (events, receipt) = fixture(cancelled);
            let wrong = ExecutionTerminalReceipt::new(
                receipt.execution_id(),
                receipt.intent_id(),
                ExecutionTermination::Failed {
                    stage: ExecutionStage::Dispatch,
                    reason: ExecutionFailureReason::DeviceFailed,
                    occurred_at: receipt.termination().occurred_at(),
                },
                receipt.recorded_at(),
            )
            .expect("wrong reason");
            assert!(!valid(&events, wrong, cancelled));
            let mut substituted = events.clone();
            replace(
                substituted.last_mut().expect("terminal"),
                &ExecutionEventPayload::Terminal { receipt: wrong },
            );
            assert!(!valid(&substituted, wrong, cancelled));
            if cancelled {
                assert!(!valid(&events, receipt, false));
                assert!(!validate_gripper_cancellation_stream(
                    &events,
                    receipt.execution_id(),
                    fixture_session(&events),
                    1_000_000_000,
                    receipt,
                    false,
                    true
                ));
            }
        }
    }

    #[test]
    fn substituted_stop_permit_ack_observation_and_verification_are_rejected() {
        for cancelled in [false, true] {
            let (original, receipt) = fixture(cancelled);
            for index in 0..original.len() {
                let payload = match original[index].event.payload() {
                    ExecutionEventPayload::PermitUsed {
                        evidence,
                        remaining_uses,
                    } => ExecutionEventPayload::PermitUsed {
                        evidence,
                        remaining_uses: remaining_uses + 1,
                    },
                    ExecutionEventPayload::FallbackStarted {
                        action_id,
                        orphan_behavior,
                        started_at,
                        ..
                    } => ExecutionEventPayload::FallbackStarted {
                        action_id,
                        trigger: FallbackTrigger::PermitReserve,
                        orphan_behavior,
                        started_at,
                    },
                    ExecutionEventPayload::Dispatched {
                        action_id,
                        dispatched_at,
                        ..
                    } => ExecutionEventPayload::Dispatched {
                        action_id,
                        device_id: DeviceId::from_u128(999),
                        dispatched_at,
                    },
                    ExecutionEventPayload::Acknowledged {
                        acknowledgement: ack,
                    } => ExecutionEventPayload::Acknowledged {
                        acknowledgement: DeviceDispatchAck::new(
                            ack.device_id(),
                            ack.execution_id(),
                            ack.intent_id(),
                            kinetra_core::ActionId::from_u128(999),
                            ack.dispatched_at(),
                            ack.acknowledged_at(),
                        )
                        .expect("ACK"),
                    },
                    ExecutionEventPayload::GripperObserved { observation }
                        if observation.velocity() == kinetra_core::GripperVelocity::ZERO =>
                    {
                        ExecutionEventPayload::GripperObserved {
                            observation: kinetra_core::GripperObservation::new(
                                observation.device_id(),
                                observation.observed_at(),
                                observation.width(),
                                observation.force(),
                                kinetra_core::GripperVelocity::new(0.1).expect("moving"),
                                false,
                            ),
                        }
                    }
                    ExecutionEventPayload::FallbackVerified {
                        action_id,
                        verified_at,
                        ..
                    } => ExecutionEventPayload::FallbackVerified {
                        action_id,
                        conclusion: VerificationConclusion::OutcomeMismatch,
                        verified_at,
                    },
                    _ => continue,
                };
                let mut events = original.clone();
                replace(&mut events[index], &payload);
                assert!(
                    !valid(&events, receipt, cancelled),
                    "substitution at {index}"
                );
            }
        }
    }

    #[test]
    fn terminal_context_binds_parent_session_and_requested_budget() {
        for cancelled in [false, true] {
            let (events, receipt) = fixture(cancelled);
            let budget = if cancelled {
                1_000_000_000
            } else {
                100_000_000
            };
            assert!(!validate_gripper_cancellation_stream(
                &events,
                receipt.execution_id(),
                SessionId::from_u128(999),
                budget,
                receipt,
                cancelled,
                false
            ));
            if !cancelled {
                assert!(!validate_gripper_cancellation_stream(
                    &events,
                    receipt.execution_id(),
                    fixture_session(&events),
                    budget + 1,
                    receipt,
                    false,
                    false
                ));
            }
        }
    }

    #[test]
    fn conflicting_gripper_and_failure_receipts_are_rejected_before_retention() {
        let hex: String = include_str!("gripper_fixture.hex")
            .split_whitespace()
            .collect();
        let bytes: Vec<_> = (0..hex.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).expect("hex"))
            .collect();
        let mut batch: wire::ExecutionEventBatch = decode_body(&bytes).expect("success batch");
        let receipt =
            decode_verified_gripper_receipt(batch.gripper_receipt.clone().expect("receipt"))
                .expect("decode");
        let terminal = ExecutionTerminalReceipt::new(
            receipt.action_evidence().subject().execution_id(),
            receipt.action_evidence().subject().intent_id(),
            ExecutionTermination::Failed {
                stage: ExecutionStage::Verification,
                reason: ExecutionFailureReason::VerificationInvalid,
                occurred_at: receipt.recorded_at(),
            },
            receipt.recorded_at(),
        )
        .expect("contradictory failure");
        batch.non_success_receipt = Some(kinetra_protocol::encode_terminal_receipt(terminal));
        let mut accumulator = EvidenceBatchAccumulator::new();
        let clock = receipt.recorded_at().domain().id();
        assert!(
            accumulator
                .retain_gripper(batch, terminal.execution_id(), clock, clock)
                .is_err()
        );
        assert!(accumulator.retained.is_empty());
    }
}
