//! Complete original controlled-Stop evidence, outside control and transport.
use super::super::{
    CYCLE, PREFIX, RetainedExecutionEvent, WorldEvidenceRejection, source_checks, stream_valid,
    world_admission, world_command, world_cycle,
};
use super::{Lease, WorldSessionEvidenceExpectation, heartbeat_at_boundary, read_cycle};
use kinetra_core::{
    CancellationDisposition, CancellationReason, ExecutionEventKind as Kind,
    ExecutionEventPayload as Payload, ExecutionFailureReason, ExecutionStage,
    ExecutionTerminalReceipt, ExecutionTermination, FallbackTrigger, MotionAction, OrphanBehavior,
    VerificationConclusion, WorldMotionCheckStage,
};

/// Independently established lifecycle cause expected by the parent.
/// This is consistency policy, not authority or a claim that a queued request
/// was applied. Obtain it from trusted call/lifecycle monitoring, never a receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldSessionStopCause {
    /// Authorized caller, shutdown, or independently observed session loss.
    Cancellation(CancellationReason),
    /// Exclusive expiry of the original lease plus retained valid renewals.
    WatchdogExpired,
    /// Exact original task expiry with a live lease; policy failure or the
    /// original normal-Stop verification stage requires its own full witnesses.
    TaskDeadlineExceeded,
}

/// Checks complete finite World history and an actual controlled Stop for the
/// expected cancellation, watchdog or original task-deadline cause. Every original World check, command,
/// renewal, scope and timestamp remains checked. At most400 cycles/4096 events.
/// Reserved Stop may follow lease/task expiry, but cannot extend grant/source/permit.
/// One fully witnessed dispatch may precede cancellation without feedback.
/// Watchdog expiry may follow the last ordinary Stop, with or without its
/// feedback; the independent reserved watchdog Stop is still fully required.
/// Task expiry at normal-Stop verification preserves it and requires a new Stop.
/// Each reserved Stop feedback boundary may retain one valid original heartbeat
/// or `AlreadyStopping` poll result. Cancellation retires further polling; neither
/// result can change the original task failure or consume another permit.
/// Cancellation may adopt an already dispatched ordinary Stop, before or after
/// its actual feedback, without consuming another permit. Unknown failures fail closed;
/// this API does not authenticate, replay native inference, or send an ACK.
/// # Errors
/// Rejects incomplete/substituted causes, unsafe prior motion, lease gaps,
/// nonstationary/missing feedback, reused Stop identity and altered receipts.
#[expect(
    clippy::too_many_lines,
    reason = "complete original motion, cause, reserved Stop and terminal joins remain explicit"
)]
pub fn validate_terminal_world_session_evidence(
    retained: &[RetainedExecutionEvent],
    expected: &WorldSessionEvidenceExpectation,
    cause: WorldSessionStopCause,
    receipt: ExecutionTerminalReceipt,
) -> Result<(), WorldEvidenceRejection> {
    use WorldEvidenceRejection as E;
    if !expected.configured()
        || matches!(
            cause,
            WorldSessionStopCause::Cancellation(CancellationReason::Superseded)
        )
    {
        return Err(E::Configuration);
    }
    // A final receipt is mandatory for both profiles. Reject incomplete prefixes
    // before rechecking their entire command history; this never grants ACK credit.
    if !matches!(retained.last().map(|event| event.event.payload()), Some(Payload::Terminal { receipt: actual }) if actual==receipt)
        || receipt.execution_id() != expected.world.proposal.execution_id()
        || receipt.intent_id() != expected.world.proposal.intent_id()
    {
        return Err(E::Completion);
    }
    if !stream_valid(
        retained,
        expected.world.proposal.execution_id(),
        expected.world.clock,
    ) {
        return Err(E::Stream);
    }
    // Original admission + one cause + eight Stop witnesses + final receipt.
    if retained.len() < PREFIX.len() + 10
        || !retained[..PREFIX.len()]
            .iter()
            .zip(PREFIX)
            .all(|(e, k)| e.event.kind() == k)
    {
        return Err(E::Shape);
    }
    // Only the original owner's two finite adopted-Stop tails are admitted.
    for index in [retained.len() - 4, retained.len() - 3] {
        if matches!(
            retained[index].event.payload(),
            Payload::CancellationRequested {
                disposition: CancellationDisposition::AdoptedStop { .. },
                ..
            }
        ) {
            return validate_adopted_stop(retained, expected, cause, receipt, index);
        }
    }
    // At most one original poll result at each feedback boundary. A cancel
    // retires further polling; a heartbeat can precede one more poll result.
    let after_index = retained.len() - 3;
    let after = is_deadline_stop_poll(&retained[after_index]).then_some(after_index);
    let before_index = after_index - usize::from(after.is_some()) - 1;
    let before = is_deadline_stop_poll(&retained[before_index]).then_some(before_index);
    let polls = [before, after];
    let extra = polls.into_iter().flatten().count();
    if extra > 0
        && (cause != WorldSessionStopCause::TaskDeadlineExceeded
            || (before
                .is_some_and(|index| retained[index].event.kind() == Kind::CancellationRequested)
                && after.is_some()))
    {
        return Err(E::Shape);
    }
    let cause_index = retained.len() - 10 - extra;
    let verification_deadline = cause == WorldSessionStopCause::TaskDeadlineExceeded
        && matches!(
            retained[cause_index].event.payload(),
            Payload::DeadlineExceeded {
                stage: ExecutionStage::Supervisor,
                ..
            }
        );
    let end = cause_index - if verification_deadline { 2 } else { 0 };
    let admission = world_admission(retained, &expected.world, Some(expected))?;
    let mut lease = Lease {
        received: expected.heartbeat_at,
        until: expected.lease_until,
    };
    let mut cursor = PREFIX.len();
    let mut cycles = 0;
    let mut final_stop = false;
    let mut remaining = expected.world.permit_use_limit.get();
    let mut state = admission.state.evaluation().state_version();
    while cursor < end {
        heartbeat_at_boundary(retained, &mut cursor, end, &mut lease, expected)?;
        if cursor == end {
            break;
        }
        if cycles == 400 || end - cursor < 8 {
            return Err(E::Shape);
        }
        let base = cursor;
        // A cancellation can arrive after the original dispatch ACK and before
        // observation. Validate all eight actual command witnesses; never invent
        // feedback. The following reserved Stop supplies actual stationary feedback.
        let command_end = cursor + 8;
        let mut after_command = command_end;
        let mut partial_lease = Lease {
            received: lease.received,
            until: lease.until,
        };
        heartbeat_at_boundary(
            retained,
            &mut after_command,
            end,
            &mut partial_lease,
            expected,
        )?;
        if after_command == end {
            let command = std::array::from_fn(|index| &retained[cursor + index]);
            if !command.iter().zip(CYCLE).all(|(event, kind)| {
                event.event.kind() == kind && lease.live(event.event.recorded_at())
            }) {
                return Err(E::Shape);
            }
            remaining = remaining
                .checked_sub(1)
                .ok_or(E::ControlCycle { index: cycles })?;
            let (action, _, motion) = world_command(
                command,
                &retained[..base],
                &expected.world,
                &admission,
                remaining,
                state,
            )
            .ok_or(E::ControlCycle { index: cycles })?;
            if motion == MotionAction::Stop && cause != WorldSessionStopCause::WatchdogExpired {
                return Err(E::Shape);
            }
            state = action.command_evaluation().state_version();
            lease = partial_lease;
            cursor = after_command;
            continue;
        }
        let cycle = read_cycle(retained, &mut cursor, end, &mut lease, expected)?;
        remaining = remaining
            .checked_sub(1)
            .ok_or(E::ControlCycle { index: cycles })?;
        let evidence = world_cycle(
            cycle,
            &retained[..base],
            &expected.world,
            &admission,
            remaining,
            state,
        )
        .ok_or(E::ControlCycle { index: cycles })?;
        // Watchdog dispatches its own reserved Stop even if an ordinary Stop
        // was pending. Only that final original Stop may precede the cause;
        // cancellation adoption remains a separate exact profile.
        final_stop = matches!(
            cycle[5].event.payload(),
            Payload::WorldCommandPrepared {
                action: MotionAction::Stop,
                ..
            }
        );
        if final_stop
            && !((cause == WorldSessionStopCause::WatchdogExpired
                && end - cursor <= 1
                && retained[cursor..end]
                    .iter()
                    .all(|event| event.event.kind() == Kind::WatchdogHeartbeat))
                || (verification_deadline
                    && end - cursor <= 1
                    && retained[cursor..end]
                        .iter()
                        .all(|e| e.event.kind() == Kind::WatchdogHeartbeat)))
        {
            return Err(E::Shape);
        }
        state = evidence.action.command_evaluation().state_version();
        cycles += 1;
    }
    if verification_deadline && !final_stop {
        return Err(E::Shape);
    }
    let (termination, occurred_at, trigger) = match (cause, retained[cause_index].event.payload()) {
        (
            WorldSessionStopCause::Cancellation(wanted),
            Payload::CancellationRequested {
                reason,
                disposition: CancellationDisposition::ControlledStop,
                requested_at,
            },
        ) if wanted == reason && lease.live(requested_at) => (
            ExecutionTermination::Cancelled {
                reason,
                occurred_at: requested_at,
            },
            requested_at,
            FallbackTrigger::Cancellation,
        ),
        (
            WorldSessionStopCause::WatchdogExpired,
            Payload::WatchdogExpired {
                session_id,
                valid_until,
                detected_at,
                handled_at,
            },
        ) if session_id == expected.world.proposal.session_id()
            && valid_until == lease.until
            && detected_at.checked_duration_since(valid_until).is_ok()
            && handled_at.checked_duration_since(detected_at).is_ok()
            && handled_at == retained[cause_index].event.recorded_at() =>
        {
            (
                ExecutionTermination::Cancelled {
                    reason: CancellationReason::SessionEnded,
                    occurred_at: handled_at,
                },
                handled_at,
                FallbackTrigger::WatchdogExpired,
            )
        }
        (
            WorldSessionStopCause::TaskDeadlineExceeded,
            Payload::DeadlineExceeded {
                stage,
                deadline_at,
                detected_at,
            },
        ) if deadline_at == expected.world.proposal.deadline()
            && detected_at.checked_duration_since(deadline_at).is_ok()
            && detected_at == retained[cause_index].event.recorded_at()
            && lease.live(detected_at)
            && (stage == ExecutionStage::Policy
                || (verification_deadline
                    && source_checks(
                        [&retained[end], &retained[end + 1]],
                        &expected.world,
                        WorldMotionCheckStage::Verification,
                        detected_at,
                    )
                    && retained[end..cause_index]
                        .iter()
                        .all(|e| e.event.recorded_at() == detected_at))) =>
        {
            (
                ExecutionTermination::Failed {
                    stage,
                    reason: ExecutionFailureReason::DeadlineExceeded,
                    occurred_at: detected_at,
                },
                detected_at,
                FallbackTrigger::DeadlineExceeded,
            )
        }
        _ => return Err(E::Completion),
    };
    if receipt.execution_id() != expected.world.proposal.execution_id()
        || receipt.intent_id() != expected.world.proposal.intent_id()
        || receipt.termination() != termination
        || receipt.recorded_at() != retained.last().ok_or(E::Completion)?.event.recorded_at()
        || !matches!(retained.last().map(|e|e.event.payload()), Some(Payload::Terminal { receipt: actual }) if actual==receipt)
    {
        return Err(E::Completion);
    }
    // These are references to all eight original Stop witnesses, never
    // reconstructed events or resequenced history.
    let stop: [&RetainedExecutionEvent; 8] = std::array::from_fn(|offset| {
        let mut index = cause_index + 1 + offset;
        for poll in polls.into_iter().flatten() {
            if index >= poll {
                index += 1;
            }
        }
        &retained[index]
    });
    let kinds = [
        Kind::FallbackStarted,
        Kind::CommandAllowed,
        Kind::PermitUsed,
        Kind::WorldCommandPrepared,
        Kind::Dispatched,
        Kind::Acknowledged,
        Kind::Observed,
        Kind::FallbackVerified,
    ];
    if !stop.iter().zip(kinds).all(|(e, k)| e.event.kind() == k) {
        return Err(E::Shape);
    }
    let Payload::FallbackStarted {
        action_id,
        trigger: actual_trigger,
        orphan_behavior: OrphanBehavior::ControlledStop,
        started_at,
    } = stop[0].event.payload()
    else {
        return Err(E::Completion);
    };
    if action_id.as_u128()==0 || actual_trigger!=trigger || started_at.checked_duration_since(occurred_at).is_err()
        || retained[..cause_index].iter().any(|e|matches!(e.event.payload(),Payload::WorldCommandPrepared { action_id: old,.. } if old==action_id)) { return Err(E::Completion); }
    remaining = remaining.checked_sub(1).ok_or(E::Completion)?;
    let (action, ack) = super::super::validate_command_fields(
        [stop[0], stop[1], stop[2], stop[4], stop[5]],
        remaining,
        receipt.execution_id(),
        &admission,
    )
    .ok_or(E::Completion)?;
    let Payload::Observed { observation } = stop[6].event.payload() else {
        return Err(E::Completion);
    };
    if action.command_finding().is_some()
        || action.command_evaluation().state_version() < state
        || action
            .command_evaluation()
            .evaluated_at()
            .checked_duration_since(started_at)
            .is_err()
        || action
            .used_at()
            .checked_duration_since(action.command_evaluation().evaluated_at())
            .is_err()
        || !matches!(stop[3].event.payload(),Payload::WorldCommandPrepared { intent_id,action_id: prepared,target,action: MotionAction::Stop,prepared_at }
            if intent_id==receipt.intent_id() && prepared==action_id && target==expected.world.proposal.intent().target() && prepared_at==ack.dispatched_at())
        || observation.device_id() != expected.world.device
        || observation.pose().frame() != expected.world.trust.control_frame
        || observation.velocity().frame() != expected.world.body_frame
        || !observation.velocity().is_stationary()
        || observation
            .observed_at()
            .checked_duration_since(ack.acknowledged_at())
            .is_err()
        || !matches!(stop[7].event.payload(),Payload::FallbackVerified { action_id: verified,conclusion: VerificationConclusion::Verified,verified_at }
            if verified==action_id && verified_at.checked_duration_since(observation.observed_at()).is_ok() && receipt.recorded_at().checked_duration_since(verified_at).is_ok())
    {
        return Err(E::Completion);
    }
    for index in polls.into_iter().flatten() {
        let at = match retained[index].event.payload() {
            Payload::CancellationRequested {
                reason,
                requested_at,
                disposition: CancellationDisposition::AlreadyStopping,
            } if reason != CancellationReason::Superseded
                && requested_at == retained[index].event.recorded_at() =>
            {
                requested_at
            }
            Payload::WatchdogHeartbeat { applied_at, .. }
                if lease.heartbeat(&retained[index], expected) =>
            {
                applied_at
            }
            _ => return Err(E::Completion),
        };
        let Payload::FallbackVerified { verified_at, .. } = stop[7].event.payload() else {
            return Err(E::Completion);
        };
        if at.checked_duration_since(ack.acknowledged_at()).is_err()
            || verified_at.checked_duration_since(at).is_err()
            || (Some(index) == before
                && observation
                    .observed_at()
                    .checked_duration_since(at)
                    .is_err())
            || (Some(index) == after
                && at
                    .checked_duration_since(observation.observed_at())
                    .is_err())
        {
            return Err(E::Completion);
        }
    }
    Ok(())
}

fn is_deadline_stop_poll(event: &RetainedExecutionEvent) -> bool {
    matches!(
        event.event.payload(),
        Payload::WatchdogHeartbeat { .. }
            | Payload::CancellationRequested {
                disposition: CancellationDisposition::AlreadyStopping,
                ..
            }
    )
}

// Ordinary Stop keeps its original World checks and permit use. Adoption changes
// only completion semantics; neither a second command nor synthetic feedback exists.
#[expect(
    clippy::too_many_lines,
    reason = "original Stop, original cancellation, feedback and permit joins form one bounded causal profile"
)]
fn validate_adopted_stop(
    retained: &[RetainedExecutionEvent],
    expected: &WorldSessionEvidenceExpectation,
    cause: WorldSessionStopCause,
    receipt: ExecutionTerminalReceipt,
    cause_index: usize,
) -> Result<(), WorldEvidenceRejection> {
    use WorldEvidenceRejection as E;
    let Payload::CancellationRequested {
        reason,
        disposition: CancellationDisposition::AdoptedStop { action_id },
        requested_at,
    } = retained[cause_index].event.payload()
    else {
        return Err(E::Shape);
    };
    if cause != WorldSessionStopCause::Cancellation(reason)
        || requested_at != retained[cause_index].event.recorded_at()
        || receipt.execution_id() != expected.world.proposal.execution_id()
        || receipt.intent_id() != expected.world.proposal.intent_id()
        || receipt.termination()
            != (ExecutionTermination::Cancelled {
                reason,
                occurred_at: requested_at,
            })
        || !matches!(retained.last().map(|e|e.event.payload()), Some(Payload::Terminal { receipt: actual }) if actual==receipt)
        || receipt.recorded_at() != retained.last().ok_or(E::Completion)?.event.recorded_at()
    {
        return Err(E::Completion);
    }
    let admission = world_admission(retained, &expected.world, Some(expected))?;
    let mut lease = Lease {
        received: expected.heartbeat_at,
        until: expected.lease_until,
    };
    let mut cursor = PREFIX.len();
    let mut remaining = expected.world.permit_use_limit.get();
    let mut state = admission.state.evaluation().state_version();
    for cycle_index in 0..400 {
        heartbeat_at_boundary(retained, &mut cursor, cause_index, &mut lease, expected)?;
        if cause_index.saturating_sub(cursor) < 8 {
            return Err(E::Shape);
        }
        let base = cursor;
        let command = std::array::from_fn(|i| &retained[cursor + i]);
        if !command.iter().zip(CYCLE).all(|(event, kind)| {
            event.event.kind() == kind && lease.live(event.event.recorded_at())
        }) {
            return Err(E::Shape);
        }
        remaining = remaining
            .checked_sub(1)
            .ok_or(E::ControlCycle { index: cycle_index })?;
        let (action, ack, motion) = world_command(
            command,
            &retained[..base],
            &expected.world,
            &admission,
            remaining,
            state,
        )
        .ok_or(E::ControlCycle { index: cycle_index })?;
        cursor += 8;
        heartbeat_at_boundary(retained, &mut cursor, cause_index, &mut lease, expected)?;
        if motion == MotionAction::Stop {
            if action.action_id() != action_id {
                return Err(E::Completion);
            }
            let observation_index = if cursor == cause_index {
                cause_index + 1
            } else {
                let index = cursor;
                if !lease.live(retained[index].event.recorded_at()) {
                    return Err(E::Admission);
                }
                cursor += 1;
                heartbeat_at_boundary(retained, &mut cursor, cause_index, &mut lease, expected)?;
                if cursor != cause_index || !lease.live(requested_at) {
                    return Err(E::Shape);
                }
                index
            };
            let Payload::Observed { observation } = retained[observation_index].event.payload()
            else {
                return Err(E::Shape);
            };
            if !lease.live(requested_at)
                || (observation_index > cause_index
                    && observation
                        .observed_at()
                        .checked_duration_since(requested_at)
                        .is_err())
                || observation.device_id() != expected.world.device
                || observation.pose().frame() != expected.world.trust.control_frame
                || observation.velocity().frame() != expected.world.body_frame
                || !observation.velocity().is_stationary()
                || observation
                    .observed_at()
                    .checked_duration_since(ack.acknowledged_at())
                    .is_err()
                || !matches!(retained[retained.len()-2].event.payload(), Payload::FallbackVerified { action_id: verified, conclusion: VerificationConclusion::Verified, verified_at }
                    if verified==action_id && verified_at.checked_duration_since(observation.observed_at()).is_ok()
                        && verified_at.checked_duration_since(requested_at).is_ok()
                        && receipt.recorded_at().checked_duration_since(verified_at).is_ok())
                || (observation_index > cause_index && observation_index != retained.len() - 3)
                || (observation_index < cause_index && cause_index != retained.len() - 3)
            {
                return Err(E::Completion);
            }
            return Ok(());
        }
        // Every earlier moving command retains real feedback and the live lease.
        if cursor >= cause_index || !lease.live(retained[cursor].event.recorded_at()) {
            return Err(E::Shape);
        }
        let Payload::Observed { observation } = retained[cursor].event.payload() else {
            return Err(E::Shape);
        };
        if observation.device_id() != expected.world.device
            || observation.pose().frame() != expected.world.trust.control_frame
            || observation.velocity().frame() != expected.world.body_frame
            || !matches!(motion, MotionAction::ApplyVelocity { velocity } if velocity==observation.velocity())
            || observation
                .observed_at()
                .checked_duration_since(ack.acknowledged_at())
                .is_err()
        {
            return Err(E::ControlCycle { index: cycle_index });
        }
        state = action.command_evaluation().state_version();
        cursor += 1;
    }
    Err(E::Shape)
}
