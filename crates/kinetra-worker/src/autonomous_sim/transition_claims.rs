//! Complete accepted-result claims; only regenerated full bytes validate these.
use super::transition_values::{CodecError, Writer};
use kinetra_core::{
    CancellationReason, ChildStatus, ExecutionId, ParentStopCause, SkillChildSettlementKind,
    SkillRunOutcome, SkillRunPhase, WorldMotionIntent,
};
use kinetra_runtime::{TaskPlanPhase, TaskTransition, TaskWorkKind};

pub(super) fn claims(
    w: &mut Writer,
    t: &TaskTransition<WorldMotionIntent>,
) -> Result<(), CodecError> {
    match t {
        TaskTransition::WorkReserved { ordinal, .. } => w.short(*ordinal),
        TaskTransition::PlanBound {
            motion_ordinal,
            recovery_ordinal,
            ..
        } => {
            w.short(*motion_ordinal);
            w.optional(*recovery_ordinal, |w, v| {
                w.short(v);
                Ok(())
            })?;
        }
        TaskTransition::Activated { proposal, .. } => {
            w.id(proposal.invocation_id().as_u128());
            w.time(proposal.invoked_at());
            w.id(proposal.execution_id().as_u128());
            w.id(proposal.intent_id().as_u128());
            w.id(proposal.skill_id().as_u128());
            w.number(proposal.revision().get());
            w.id(proposal.principal_id().as_u128());
            w.id(proposal.session_id().as_u128());
            w.id(proposal.capability_id().as_u128());
            w.availability(proposal.availability())?;
            w.time(proposal.proposed_at());
            w.time(proposal.deadline());
            w.selection(proposal.intent().selection());
        }
        TaskTransition::ActivationRefused { .. } => {}
        TaskTransition::ChildSettled {
            settlement,
            receipt,
            phase: result,
        } => {
            w.byte(match settlement.kind() {
                SkillChildSettlementKind::VerifiedSuccess => 0,
                SkillChildSettlementKind::VerifiedSafeFailure => 1,
                SkillChildSettlementKind::FailedBeforePhysicalEffect => 2,
                SkillChildSettlementKind::VerifiedFallback => 3,
                SkillChildSettlementKind::PhysicalStateUncertain => 4,
            });
            w.optional(receipt.as_ref(), |w, r| {
                w.id(r.root_execution_id().as_u128());
                w.id(r.invocation_id().as_u128());
                w.byte(outcome(r.outcome()));
                w.time(r.terminal_at());
                w.size(r.completed_primary_steps().get())?;
                // Records must fit the independently bounded envelope, never truncate.
                if r.ledger().len() > 128 {
                    return Err(CodecError::Bounds);
                }
                w.size(r.ledger().len())?;
                for e in r.ledger() {
                    w.reservation(e.reservation())?;
                    w.byte(match e.status() {
                        ChildStatus::NotStarted => 0,
                        ChildStatus::Active => 1,
                        ChildStatus::Succeeded => 2,
                        ChildStatus::Failed => 3,
                        ChildStatus::Cancelled => 4,
                        ChildStatus::Uncertain => 5,
                    });
                }
                Ok(())
            })?;
            w.byte(phase(*result));
        }
        TaskTransition::DeadlineObserved {
            phase: result,
            stop_child,
            plan_phase,
        } => {
            w.byte(phase(*result));
            optional_child(w, *stop_child)?;
            w.optional(*plan_phase, run_phase)?;
        }
        TaskTransition::StopRequested {
            phase: result,
            stop_child,
            ..
        } => {
            w.byte(phase(*result));
            optional_child(w, *stop_child)?;
        }
        TaskTransition::GoalAccepted { phase: result, .. } => w.byte(phase(*result)),
        TaskTransition::GoalObserved {
            measurement,
            phase: result,
            ..
        } => {
            goal_measurement(w, measurement);
            w.byte(phase(*result));
        }
    }
    Ok(())
}
fn goal_measurement(w: &mut Writer, measurement: &kinetra_core::TaskGoalObservation) {
    // Compare all original source fields after independent source replay;
    // neither the claim nor a recomputed source checksum grants trust.
    let task = measurement.task();
    let snapshot = measurement.snapshot();
    let state = snapshot.state();
    w.id(measurement.id().as_u128());
    w.id(task.id().as_u128());
    w.id(task.session().as_u128());
    w.id(task.principal().as_u128());
    w.time(task.declared_at());
    w.time(task.deadline());
    w.id(measurement.execution_id().as_u128());
    w.id(measurement.intent_id().as_u128());
    w.number(snapshot.version().get());
    w.id(snapshot.source().as_u128());
    w.time(snapshot.observed_at());
    w.time(snapshot.valid_until());
    w.id(state.device_id().as_u128());
    w.time(state.observed_at());
    let pose = state.pose();
    let velocity = state.velocity();
    w.id(pose.frame().as_u128());
    w.number(pose.x_meters().to_bits());
    w.number(pose.y_meters().to_bits());
    w.number(pose.heading_radians().to_bits());
    w.id(velocity.frame().as_u128());
    w.number(velocity.x_meters_per_second().to_bits());
    w.number(velocity.y_meters_per_second().to_bits());
    w.number(velocity.yaw_radians_per_second().to_bits());
}
fn optional_child(w: &mut Writer, child: Option<ExecutionId>) -> Result<(), CodecError> {
    w.optional(child, |w, c| {
        w.id(c.as_u128());
        Ok(())
    })
}
fn phase(v: TaskPlanPhase) -> u8 {
    match v {
        TaskPlanPhase::Ready => 0,
        TaskPlanPhase::RecoveryReady => 1,
        TaskPlanPhase::Bound => 2,
        TaskPlanPhase::Executing => 3,
        TaskPlanPhase::Stopping => 4,
        TaskPlanPhase::Stopped => 5,
        TaskPlanPhase::NeedsIntervention => 6,
        TaskPlanPhase::Completed => 7,
    }
}
fn outcome(v: SkillRunOutcome) -> u8 {
    match v {
        SkillRunOutcome::Succeeded => 0,
        SkillRunOutcome::Failed => 1,
        SkillRunOutcome::FailedRecovered => 2,
        SkillRunOutcome::RecoveryFailed => 3,
        SkillRunOutcome::Cancelled => 4,
        SkillRunOutcome::LeaseExpired => 5,
        SkillRunOutcome::DeadlineReached => 6,
        SkillRunOutcome::NeedsIntervention => 7,
    }
}
fn run_phase(w: &mut Writer, v: SkillRunPhase) -> Result<(), CodecError> {
    match v {
        SkillRunPhase::Ready => w.byte(0),
        SkillRunPhase::Executing { step, child } => {
            w.byte(1);
            w.size(step.get())?;
            w.id(child.as_u128());
        }
        SkillRunPhase::RecoveryPending { failed_step } => {
            w.byte(2);
            w.size(failed_step.get())?;
        }
        SkillRunPhase::Recovering { failed_step, child } => {
            w.byte(3);
            w.size(failed_step.get())?;
            w.id(child.as_u128());
        }
        SkillRunPhase::Cancelling {
            active_child,
            cause,
        } => {
            w.byte(4);
            optional_child(w, active_child)?;
            match cause {
                ParentStopCause::Requested(r) => {
                    w.byte(0);
                    w.byte(reason(r));
                }
                ParentStopCause::LeaseExpired => w.byte(1),
                ParentStopCause::DeadlineReached => w.byte(2),
            }
        }
        SkillRunPhase::Succeeded => w.byte(5),
        SkillRunPhase::Failed => w.byte(6),
        SkillRunPhase::FailedRecovered => w.byte(7),
        SkillRunPhase::RecoveryFailed => w.byte(8),
        SkillRunPhase::Cancelled => w.byte(9),
        SkillRunPhase::LeaseExpired => w.byte(10),
        SkillRunPhase::DeadlineReached => w.byte(11),
        SkillRunPhase::NeedsIntervention => w.byte(12),
    }
    Ok(())
}
pub(super) fn reason(v: CancellationReason) -> u8 {
    match v {
        CancellationReason::CallerRequested => 0,
        CancellationReason::SessionEnded => 1,
        CancellationReason::Superseded => 2,
        CancellationReason::Shutdown => 3,
    }
}
pub(super) fn read_reason(v: u8) -> Result<CancellationReason, CodecError> {
    match v {
        0 => Ok(CancellationReason::CallerRequested),
        1 => Ok(CancellationReason::SessionEnded),
        2 => Ok(CancellationReason::Superseded),
        3 => Ok(CancellationReason::Shutdown),
        _ => Err(CodecError::Invalid("stop reason")),
    }
}
pub(super) fn work(v: TaskWorkKind) -> u8 {
    match v {
        TaskWorkKind::ModelCall => 0,
        TaskWorkKind::MotionAttempt => 1,
        TaskWorkKind::StateQuery => 2,
        TaskWorkKind::Recovery => 3,
        TaskWorkKind::ReferenceSearch => 4,
        TaskWorkKind::CandidateSubmission => 5,
        TaskWorkKind::SimulationTrial => 6,
    }
}
pub(super) fn read_work(v: u8) -> Result<TaskWorkKind, CodecError> {
    match v {
        0 => Ok(TaskWorkKind::ModelCall),
        1 => Ok(TaskWorkKind::MotionAttempt),
        2 => Ok(TaskWorkKind::StateQuery),
        3 => Ok(TaskWorkKind::Recovery),
        4 => Ok(TaskWorkKind::ReferenceSearch),
        5 => Ok(TaskWorkKind::CandidateSubmission),
        6 => Ok(TaskWorkKind::SimulationTrial),
        _ => Err(CodecError::Invalid("work kind")),
    }
}
