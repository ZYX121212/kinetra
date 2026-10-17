//! Independently configured, bounded validation of the finite visual worker profile.
//! Every World event remains in the stream; only field-join helpers are shared
//! with coordinate validation. No runtime, simulator, model or device is accessed.
use super::{
    AdmissionEvidence, CycleEvidence, RetainedExecutionEvent, SemanticEvidence,
    validate_admission_fields, validate_command_fields,
};
use kinetra_core::{
    CapabilityStatus, ClockId, ClockKind, DeviceId, ExecutionEventKind as Kind,
    ExecutionEventPayload as Payload, FrameId, IntentProposal, MotionAction, OrphanBehavior,
    PermitUseLimit, Timestamp, VerificationEvidence, VisualMotionCheck, VisualMotionCheckDecision,
    WorldMotionCheck, WorldMotionCheckDecision, WorldMotionCheckStage, WorldMotionIntent,
    WorldVisualPublication,
};
use kinetra_protocol::{VerifiedMotionReceipt, VisualReplayTrustData};

#[path = "world_retention.rs"]
mod retention;
pub use retention::{
    WorldEvidenceAccumulator, WorldSessionBatchRetention, WorldSessionOutcomeBatchRetention,
    WorldSessionOutcomeReceipt, WorldSessionStopPolicy, WorldSessionTerminalBatchRetention,
};

#[path = "world_session.rs"]
mod session;
pub use session::{
    WorldSessionEvidenceExpectation, WorldSessionStopCause,
    validate_terminal_world_session_evidence, validate_verified_world_session_evidence,
};

#[path = "world_receiver.rs"]
mod receiver;
pub use receiver::{
    WorldSessionEvidenceReceiver, WorldSessionOutcomeEvidenceReceiver, WorldSessionReceivedBatch,
    WorldSessionReceivedOutcomeBatch, WorldSessionReceivedTerminalBatch,
    WorldSessionReceiverRejection, WorldSessionTerminalEvidenceReceiver,
};

#[path = "world_preparation.rs"]
mod preparation;
pub use preparation::{WorldPreparedEvidence, WorldSessionCallExpectation};

pub(super) const EVENT_BOUND: usize = 4096;
const PREFIX: [Kind; 11] = [
    Kind::WorldVisualPublicationBound,
    Kind::SkillInvoked,
    Kind::CapabilityEvaluated,
    Kind::WorldIntentProposed,
    Kind::Requested,
    Kind::AuthorityAllowed,
    Kind::IntentAllowed,
    Kind::WorldMotionChecked,
    Kind::VisualMotionChecked,
    Kind::PermitIssued,
    Kind::WatchdogArmed,
];
const CYCLE: [Kind; 9] = [
    Kind::WorldMotionChecked,
    Kind::VisualMotionChecked,
    Kind::PolicyProduced,
    Kind::CommandAllowed,
    Kind::PermitUsed,
    Kind::WorldCommandPrepared,
    Kind::Dispatched,
    Kind::Acknowledged,
    Kind::Observed,
];
const FINAL: [Kind; 3] = [
    Kind::WorldMotionChecked,
    Kind::VisualMotionChecked,
    Kind::VerificationCompleted,
];

/// Independent expectations for the qualified, finite visual simulation worker.
/// Obtain these from trusted invocation composition and separately validated
/// World/calibration preparation, never from unchecked consuming events. This is
/// a consistency profile, not authentication, live authority or runtime replay.
#[derive(Debug, Clone, Copy)]
pub struct WorldEvidenceExpectation {
    /// Exact typed proposal established before admission, including caller/budget.
    pub proposal: IntentProposal<WorldMotionIntent>,
    /// Original accepted publication from the independent World source prefix.
    pub publication: WorldVisualPublication,
    /// Original accepted calibration from the independent owner source prefix.
    pub calibration: kinetra_core::CalibrationAcceptance,
    /// Actual recording time of that acceptance; late recording cannot backdate it.
    pub calibration_recorded_at: Timestamp,
    /// Reviewed launch/replay limits, identities, model and calibration profile.
    pub trust: VisualReplayTrustData,
    /// Independently configured device scope of this worker.
    pub device: DeviceId,
    /// Body frame configured for its simulated actuator commands.
    pub body_frame: FrameId,
    /// Fresh worker-owned Monotonic clock advertised by trusted composition.
    pub clock: ClockId,
    /// Finite permit use limit expected by this qualified deployment (at most 402).
    pub permit_use_limit: PermitUseLimit,
}

/// Exact final-receipt field that disagrees with original physical witnesses.
/// Diagnostics never establish authority or a physical outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldReceiptField {
    /// Permitted action does not equal the last original command evidence.
    ActionEvidence,
    /// Dispatch acknowledgement differs from the last original acknowledgement.
    Acknowledgement,
    /// Receipt feedback differs from the last original measured feedback.
    Observation,
    /// Verified target differs from the independent original intent target.
    Target,
    /// Verified pose differs from the last original measured pose.
    VerifiedPose,
    /// Verification time differs from the original final event.
    VerificationTime,
    /// Final event or receipt does not conclude Verified.
    Conclusion,
    /// Actual last feedback is still moving.
    StationaryFeedback,
    /// Last original command is not Stop.
    StopCommand,
    /// Measured position error exceeds the independent bound.
    PositionTolerance,
    /// Measured heading error exceeds the independent bound.
    HeadingTolerance,
    /// Measured linear speed exceeds the independent bound.
    LinearSpeedTolerance,
    /// Measured yaw speed exceeds the independent bound.
    YawSpeedTolerance,
}

/// First failed final-receipt gate, outside control and before any final ACK.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldReceiptRejection {
    /// Complete history was already sealed; no second outcome is accepted.
    Sealed,
    /// Success, terminal or gripper evidence is outside the frozen receiver mode.
    UnexpectedKind,
    /// A batch claims mutually exclusive outcomes.
    MixedOutcomes,
    /// Original typed protocol failure, preserved rather than collapsed.
    Decode(kinetra_protocol::EvidenceError),
    /// Final event and its receipt are missing, premature or inconsistent.
    Presence,
    /// Receipt or measured result disagrees at this original witness join.
    Witness(WorldReceiptField),
    /// No complete independently permitted original termination profile exists.
    UnprovenTermination,
}

/// First rejected join; a diagnostic never establishes a physical outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldEvidenceRejection {
    /// Independent expectation is inconsistent, unbounded or outside this profile.
    Configuration,
    /// An earlier malformed batch permanently suppressed this accumulator.
    Poisoned,
    /// Empty/excess batch, sequence, identity, clock or event-time inconsistency.
    Stream,
    /// Complete World prefix, cycles and final verification are absent or unknown.
    Shape,
    /// Original publication, proposal, capability or request identities disagree.
    Semantic,
    /// Authority, intent safety, lease or permit does not match independent scope.
    Admission,
    /// World/calibration check or command witness failed at this cycle.
    ControlCycle {
        /// Zero-based cycle position (final assessment uses the cycle count).
        index: usize,
    },
    /// Final measured Stop, receipt or independently configured tolerance failed.
    Completion,
    /// Precise final-receipt rejection; no outcome or acknowledgement is granted.
    Receipt(WorldReceiptRejection),
}
impl std::fmt::Display for WorldEvidenceRejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "visual World evidence rejected at {self:?}")
    }
}
impl std::error::Error for WorldEvidenceRejection {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Receipt(WorldReceiptRejection::Decode(error)) => Some(error),
            _ => None,
        }
    }
}

fn configured(expected: &WorldEvidenceExpectation) -> bool {
    let p = expected.proposal;
    let record = expected.publication.selection().record();
    [
        p.invocation_id().as_u128(),
        p.execution_id().as_u128(),
        p.intent_id().as_u128(),
        p.principal_id().as_u128(),
        p.session_id().as_u128(),
        p.skill_id().as_u128(),
        p.capability_id().as_u128(),
        expected.device.as_u128(),
        expected.body_frame.as_u128(),
    ]
    .into_iter()
    .all(|id| id != 0)
        && expected
            .trust
            .verification_tolerances
            .iter()
            .all(|v| v.is_finite() && *v >= 0.0)
        && expected.permit_use_limit.get() <= 402
        && expected.calibration.owner() == expected.trust.owner
        && expected.calibration.change()
            == kinetra_core::CalibrationAcceptanceChange::Accepted(
                expected.trust.visual.calibration,
            )
        && expected
            .calibration_recorded_at
            .checked_duration_since(expected.calibration.accepted_at())
            .is_ok()
        && expected
            .publication
            .published_at()
            .checked_duration_since(expected.calibration_recorded_at)
            .is_ok()
        && p.intent().selection() == expected.publication.selection()
        && p.intent().target().frame() == expected.trust.control_frame
        && record.confidence().get() >= expected.trust.minimum_confidence.get()
        && p.deadline()
            .checked_duration_since(p.invoked_at())
            .is_ok_and(|budget| (100_000_000..=5_000_000_000).contains(&budget.as_nanos()))
        && expected
            .publication
            .validate_profile(&expected.trust.visual)
            .is_ok()
        && expected
            .publication
            .projection()
            .preparation()
            .image()
            .reference()
            .runtime_generation()
            == expected.trust.generation
        && expected.publication.published_at().domain().kind() == ClockKind::Monotonic
        && expected.publication.published_at().domain().id() == expected.clock
}

pub(super) fn stream_valid(
    retained: &[RetainedExecutionEvent],
    execution: kinetra_core::ExecutionId,
    clock: ClockId,
) -> bool {
    let Some(first) = retained.first() else {
        return false;
    };
    !retained.is_empty()
        && retained.len() <= EVENT_BOUND
        && first.event.episode_id().as_u128() != 0
        && retained.iter().enumerate().all(|(i, e)| {
            e.event.sequence().get() == i as u64
                && e.event.execution_id() == execution
                && e.event.episode_id() == first.event.episode_id()
                && e.event.event_id_ref().as_u128() != 0
                && retained[..i]
                    .iter()
                    .all(|earlier| earlier.event.event_id_ref() != e.event.event_id_ref())
                && [e.event.recorded_at(), e.event.evidence_at()]
                    .into_iter()
                    .all(|at| {
                        at.domain().kind() == ClockKind::Monotonic && at.domain().id() == clock
                    })
                && e.event
                    .recorded_at()
                    .checked_duration_since(e.event.evidence_at())
                    .is_ok()
                && (i == 0
                    || e.event
                        .recorded_at()
                        .checked_duration_since(retained[i - 1].event.recorded_at())
                        .is_ok())
        })
}

fn shape(retained: &[RetainedExecutionEvent]) -> Option<usize> {
    let cycles = retained.len().checked_sub(PREFIX.len() + FINAL.len())?;
    if cycles == 0 || cycles % CYCLE.len() != 0 || cycles / CYCLE.len() > 400 {
        return None;
    }
    if !retained[..PREFIX.len()]
        .iter()
        .zip(PREFIX)
        .all(|(e, k)| e.event.kind() == k)
        || !retained[retained.len() - FINAL.len()..]
            .iter()
            .zip(FINAL)
            .all(|(e, k)| e.event.kind() == k)
        || !retained[PREFIX.len()..retained.len() - FINAL.len()]
            .chunks_exact(CYCLE.len())
            .all(|cycle| cycle.iter().zip(CYCLE).all(|(e, k)| e.event.kind() == k))
    {
        return None;
    }
    Some(cycles / CYCLE.len())
}

fn semantic(
    retained: &[RetainedExecutionEvent],
    expected: &WorldEvidenceExpectation,
) -> Option<SemanticEvidence> {
    let p = expected.proposal;
    if !matches!(retained[0].event.payload(), Payload::WorldVisualPublicationBound { publication } if publication == expected.publication)
        || !matches!(retained[1].event.payload(), Payload::SkillInvoked {
            invocation_id,intent_id,skill_id,revision,principal_id,session_id,capability_id,invoked_at,deadline,
        } if invocation_id==p.invocation_id() && intent_id==p.intent_id() && skill_id==p.skill_id()
            && revision==p.revision() && principal_id==p.principal_id() && session_id==p.session_id()
            && capability_id==p.capability_id() && invoked_at==p.invoked_at() && deadline==p.deadline())
        || !matches!(retained[2].event.payload(), Payload::CapabilityEvaluated { invocation_id,availability }
            if invocation_id==p.invocation_id() && availability==p.availability() && availability.status()==CapabilityStatus::Available)
        || !matches!(retained[3].event.payload(), Payload::WorldIntentProposed { proposal } if proposal==p)
        || !matches!(retained[4].event.payload(), Payload::Requested { intent_id,principal_id,capability_id,device_id,requested_at }
            if intent_id==p.intent_id() && principal_id==p.principal_id() && capability_id==p.capability_id()
                && device_id==expected.device && requested_at==p.invoked_at())
    {
        return None;
    }
    Some(SemanticEvidence {
        intent: p.intent_id(),
        principal: p.principal_id(),
        session: p.session_id(),
        capability: p.capability_id(),
        device: expected.device,
    })
}

fn checks(
    events: [&RetainedExecutionEvent; 2],
    expected: &WorldEvidenceExpectation,
    stage: WorldMotionCheckStage,
    at: Timestamp,
) -> bool {
    source_checks(events, expected, stage, at)
        && expected
            .proposal
            .deadline()
            .checked_duration_since(at)
            .is_ok_and(|remaining| !remaining.is_zero())
}

fn source_checks(
    events: [&RetainedExecutionEvent; 2],
    expected: &WorldEvidenceExpectation,
    stage: WorldMotionCheckStage,
    at: Timestamp,
) -> bool {
    let intent = *expected.proposal.intent();
    let Payload::WorldMotionChecked { intent_id, check } = events[0].event.payload() else {
        return false;
    };
    let world = WorldMotionCheck::evaluate(
        intent,
        stage,
        expected.trust.control_frame,
        expected.trust.minimum_confidence,
        expected.publication.selection().scene_revision(),
        Some(expected.publication.selection().record()),
        at,
    );
    let Payload::VisualMotionChecked {
        intent_id: visual_intent,
        check: visual,
    } = events[1].event.payload()
    else {
        return false;
    };
    let calibration = expected.trust.visual.calibration;
    let wanted = VisualMotionCheck::evaluate(calibration, Some(calibration), stage, at);
    intent_id == expected.proposal.intent_id()
        && check == world
        && world.decision() == WorldMotionCheckDecision::Allowed
        && visual_intent == intent_id
        && visual == wanted
        && wanted.decision() == VisualMotionCheckDecision::Allowed
}

/// Validates the exact finite visual-simulation success profile, outside control.
/// Retains and checks all World/visual events, original selection/clock/budget,
/// authority, safety, permit, command witnesses and actual Stop/receipt. Bounds
/// are 4096 events and 400 cycles. Unknown/terminal/changed-source profiles fail
/// closed; independent full three-stream/runtime replay is still required.
/// # Errors
/// Returns the first rejected join without granting authority or accessing I/O.
pub fn validate_verified_world_evidence(
    retained: &[RetainedExecutionEvent],
    expected: &WorldEvidenceExpectation,
    receipt: &VerifiedMotionReceipt,
) -> Result<(), WorldEvidenceRejection> {
    use WorldEvidenceRejection as E;
    if !configured(expected) {
        return Err(E::Configuration);
    }
    if retained.is_empty() || retained.len() > EVENT_BOUND {
        return Err(E::Stream);
    }
    let cycles = shape(retained).ok_or(E::Shape)?;
    if !stream_valid(retained, expected.proposal.execution_id(), expected.clock) {
        return Err(E::Stream);
    }
    let admission = world_admission(retained, expected, None)?;
    let mut remaining = expected.permit_use_limit.get();
    let mut previous_state = admission.state.evaluation().state_version();
    let mut final_cycle = None;
    for (index, cycle) in retained[PREFIX.len()..retained.len() - FINAL.len()]
        .chunks_exact(CYCLE.len())
        .enumerate()
    {
        remaining = remaining.checked_sub(1).ok_or(E::ControlCycle { index })?;
        let original_prefix = &retained[..PREFIX.len() + index * CYCLE.len()];
        let evidence = world_cycle(
            std::array::from_fn(|i| &cycle[i]),
            original_prefix,
            expected,
            &admission,
            remaining,
            previous_state,
        )
        .ok_or(E::ControlCycle { index })?;
        previous_state = evidence.action.command_evaluation().state_version();
        final_cycle = Some(evidence);
    }
    let final_cycle = final_cycle.ok_or(E::Shape)?;
    world_completion(
        retained,
        expected,
        receipt,
        &final_cycle,
        cycles,
        matches!(
            retained[retained.len() - FINAL.len() - 4].event.payload(),
            Payload::WorldCommandPrepared {
                action: MotionAction::Stop,
                ..
            }
        ),
    )
}

fn world_completion(
    retained: &[RetainedExecutionEvent],
    expected: &WorldEvidenceExpectation,
    receipt: &VerifiedMotionReceipt,
    final_cycle: &CycleEvidence,
    cycles: usize,
    stopped: bool,
) -> Result<(), WorldEvidenceRejection> {
    use WorldEvidenceRejection as E;
    use WorldReceiptField as F;
    let verified_at = receipt.verification().verified_at();
    if !checks(
        [&retained[retained.len() - 3], &retained[retained.len() - 2]],
        expected,
        WorldMotionCheckStage::Verification,
        verified_at,
    ) {
        return Err(E::ControlCycle { index: cycles });
    }
    let final_verification = matches!(
        retained.last().map(|e| e.event.payload()),
        Some(Payload::VerificationCompleted {
            conclusion: kinetra_core::VerificationConclusion::Verified,
            ..
        })
    );
    let final_time = matches!(retained.last().map(|e| e.event.payload()),
        Some(Payload::VerificationCompleted { verified_at: at, .. }) if at == verified_at);
    let [position, heading, linear, yaw] = expected.trust.verification_tolerances;
    let joins = [
        (
            F::ActionEvidence,
            receipt.action_evidence() == final_cycle.action,
        ),
        (
            F::Acknowledgement,
            receipt.acknowledgement() == final_cycle.acknowledgement,
        ),
        (
            F::Observation,
            *receipt.observation() == final_cycle.observation,
        ),
        (
            F::Target,
            receipt.verification().target() == expected.proposal.intent().target(),
        ),
        (
            F::VerifiedPose,
            receipt.verification().observed() == final_cycle.observation.pose(),
        ),
        (F::VerificationTime, final_time),
        (
            F::Conclusion,
            final_verification
                && receipt.conclusion() == kinetra_core::VerificationConclusion::Verified,
        ),
        (
            F::StationaryFeedback,
            final_cycle.observation.velocity().is_stationary(),
        ),
        (F::StopCommand, stopped),
        (
            F::PositionTolerance,
            receipt.verification().position_error_meters() <= position,
        ),
        (
            F::HeadingTolerance,
            receipt.verification().heading_error_radians() <= heading,
        ),
        (
            F::LinearSpeedTolerance,
            receipt.verification().linear_speed_meters_per_second() <= linear,
        ),
        (
            F::YawSpeedTolerance,
            receipt.verification().yaw_speed_radians_per_second() <= yaw,
        ),
    ];
    if let Some((field, _)) = joins.into_iter().find(|(_, valid)| !valid) {
        return Err(E::Receipt(WorldReceiptRejection::Witness(field)));
    }
    Ok(())
}

fn world_admission(
    retained: &[RetainedExecutionEvent],
    expected: &WorldEvidenceExpectation,
    session: Option<&WorldSessionEvidenceExpectation>,
) -> Result<AdmissionEvidence, WorldEvidenceRejection> {
    use WorldEvidenceRejection as E;
    let semantic = semantic(retained, expected).ok_or(E::Semantic)?;
    let admission = validate_admission_fields(
        [&retained[5], &retained[6], &retained[9], &retained[10]],
        expected.proposal.execution_id(),
        semantic,
        expected.permit_use_limit.get(),
    )
    .ok_or(E::Admission)?;
    if admission.scope.orphan_behavior() != OrphanBehavior::ControlledStop
        || admission.resource_lease.is_some()
        || !checks(
            [&retained[7], &retained[8]],
            expected,
            WorldMotionCheckStage::Admission,
            admission.state.evaluation().evaluated_at(),
        )
        || admission
            .validity
            .issued_at()
            .checked_duration_since(admission.state.evaluation().evaluated_at())
            .is_err()
        || expected
            .publication
            .selection()
            .record()
            .valid_until()
            .checked_duration_since(admission.validity.expires_at())
            .is_err()
        || !session.map_or_else(|| matches!(retained[10].event.payload(),Payload::WatchdogArmed { session_id,heartbeat_at,valid_until,armed_at }
            if session_id==expected.proposal.session_id() && heartbeat_at==admission.validity.issued_at()
                && valid_until==admission.validity.expires_at() && armed_at==heartbeat_at),
            |session| session.admission_matches(retained, &admission))
    {
        return Err(E::Admission);
    }
    let Payload::AuthorityAllowed {
        evaluation: authority,
    } = retained[5].event.payload()
    else {
        return Err(E::Admission);
    };
    if authority
        .evaluated_at()
        .checked_duration_since(expected.proposal.proposed_at())
        .is_err()
        || admission
            .state
            .evaluation()
            .evaluated_at()
            .checked_duration_since(authority.evaluated_at())
            .is_err()
        || admission.state.evaluation().state_source().as_u128() == 0
    {
        return Err(E::Admission);
    }
    Ok(admission)
}

fn world_command(
    cycle: [&RetainedExecutionEvent; 8],
    original_prefix: &[RetainedExecutionEvent],
    expected: &WorldEvidenceExpectation,
    admission: &AdmissionEvidence,
    remaining: u32,
    previous_state: kinetra_core::StateVersion,
) -> Option<(
    kinetra_core::PermittedActionEvidence,
    kinetra_core::DeviceDispatchAck,
    MotionAction,
)> {
    let Payload::PolicyProduced {
        action_id,
        state_version,
        produced_at,
        ..
    } = cycle[2].event.payload()
    else {
        return None;
    };
    if state_version < previous_state
        || !checks(
            [cycle[0], cycle[1]],
            expected,
            WorldMotionCheckStage::Command { action_id },
            produced_at,
        )
    {
        return None;
    }
    let (action, acknowledgement) = validate_command_fields(
        [cycle[2], cycle[3], cycle[4], cycle[6], cycle[7]],
        remaining,
        expected.proposal.execution_id(),
        admission,
    )?;
    let Payload::WorldCommandPrepared {
        intent_id,
        action_id: prepared_action,
        target,
        action: command,
        prepared_at,
    } = cycle[5].event.payload()
    else {
        return None;
    };
    let safe_command = match command {
        MotionAction::Stop => true,
        MotionAction::ApplyVelocity { velocity } => {
            velocity.frame() == expected.body_frame
                && [
                    velocity.x_meters_per_second(),
                    velocity.y_meters_per_second(),
                    velocity.yaw_radians_per_second(),
                ]
                .into_iter()
                .all(|v| v.is_finite() && v.abs() <= 0.25)
        }
    };
    if intent_id != expected.proposal.intent_id()
        || prepared_action != action_id
        || target != expected.proposal.intent().target()
        || prepared_at != acknowledgement.dispatched_at()
        || prepared_at != produced_at
        || !safe_command
        || action
            .used_at()
            .checked_duration_since(action.command_evaluation().evaluated_at())
            .is_err()
        || action
            .command_evaluation()
            .evaluated_at()
            .checked_duration_since(produced_at)
            .is_err()
        || action.command_finding().is_some()
    {
        return None;
    }
    if action_id.as_u128()==0 || original_prefix.iter().any(|e|
        matches!(e.event.payload(),Payload::WorldCommandPrepared { action_id:used,.. } if used==action_id)) { return None; }
    Some((action, acknowledgement, command))
}

fn world_cycle(
    cycle: [&RetainedExecutionEvent; 9],
    original_prefix: &[RetainedExecutionEvent],
    expected: &WorldEvidenceExpectation,
    admission: &AdmissionEvidence,
    remaining: u32,
    previous_state: kinetra_core::StateVersion,
) -> Option<CycleEvidence> {
    let (action, acknowledgement, command) = world_command(
        std::array::from_fn(|index| cycle[index]),
        original_prefix,
        expected,
        admission,
        remaining,
        previous_state,
    )?;
    let Payload::Observed { observation } = cycle[8].event.payload() else {
        return None;
    };
    let matches_command = match command {
        MotionAction::Stop => observation.velocity().is_stationary(),
        MotionAction::ApplyVelocity { velocity } => velocity == observation.velocity(),
    };
    if observation.device_id() != expected.device
        || observation.velocity().frame() != expected.body_frame
        || observation.pose().frame() != expected.trust.control_frame
        || !matches_command
        || observation
            .observed_at()
            .checked_duration_since(acknowledgement.acknowledged_at())
            .is_err()
    {
        return None;
    }
    Some(CycleEvidence {
        action,
        acknowledgement,
        observation,
    })
}
