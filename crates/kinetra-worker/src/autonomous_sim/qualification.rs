//! Explicit local mechanism qualification; not a planner or GPT task entry.
use super::{AutonomousSim, OwnerError, setup};
use kinetra_core::{
    ClockId, PrincipalId, RuntimeGenerationId, RuntimeId, SessionId, TaskDeclaration, TaskId,
    TaskIdentity, TaskLimits, VisitAndReturnGoal, WorldEntityId,
};
use kinetra_runtime::TaskPlanPhase;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub(crate) fn check(args: impl Iterator<Item = String>) -> Result<(), OwnerError> {
    let (cancel, archive_target) = arguments(args)?;
    let nonce = setup::build(
        "qualification epoch",
        SystemTime::now().duration_since(UNIX_EPOCH),
    )?
    .as_nanos();
    let clock = ClockId::new(nonce).ok_or(OwnerError::Scope)?;
    let origin = Instant::now();
    let now = || crate::app::control_timestamp(origin, clock);
    let at = now();
    let declaration = declaration(at)?;
    let mut owner = AutonomousSim::new(declaration)?;
    let mut evidence = match archive_target {
        ArchiveTarget::None => None,
        ArchiveTarget::Origin(path) => {
            publish_origin(&owner, clock, &path)?;
            None
        }
        ArchiveTarget::Evidence(path) => {
            Some(super::evidence::EvidenceCapture::new(&owner, clock, path)?)
        }
    };
    let entities = owner.entities();
    // Fixed stimuli only for this explicit mechanism check. Real GPT must choose
    // its own tool calls through the future production task adapter.
    for entity in [entities[1], entities[0], entities[2]] {
        owner.refresh_world(now(), Duration::from_secs(30))?;
        let selection = owner.selection(entity, now())?;
        owner.start_step(selection, now())?;
        if cancel {
            // Exercise cancellation after a real dispatched motion.
            owner.tick(now())?;
            std::thread::sleep(Duration::from_millis(10));
            owner.cancel(now())?;
        }
        let mut finished = false;
        for _ in 0..(super::MAX_CYCLES * 3 + 6) {
            if owner.tick(now())? {
                finished = true;
                break;
            }
            // Ordinary host scheduling; no hard real-time claim or model wait.
            std::thread::sleep(Duration::from_millis(10));
        }
        if !finished {
            return Err(OwnerError::Scope);
        }
        let outcome = owner.settle_step(&now)?;
        if let Some(capture) = evidence.as_mut() {
            capture.step(&owner, &outcome)?;
        }
        if cancel {
            if owner.phase() != TaskPlanPhase::Stopped
                || owner.goal.completion().is_some()
                || !outcome
                    .observation()
                    .is_some_and(|o| o.velocity().is_stationary())
            {
                return Err(OwnerError::Scope);
            }
            println!(
                "autonomous_sim_check=cancelled persistent_device=true original_outcome=true stationary=true task_goal=false model=none task_acceptance=false"
            );
            return Ok(());
        }
        if outcome.settlement().kind() != kinetra_runtime::ChildSettlementKind::VerifiedSuccess {
            return Err(OwnerError::Scope);
        }
    }
    let completion = owner.goal.completion().ok_or(OwnerError::Scope)?;
    if owner.phase() != TaskPlanPhase::Completed
        || !completion.observation().velocity().is_stationary()
    {
        return Err(OwnerError::Scope);
    }
    if let Some(capture) = evidence {
        capture.finish()?;
    }
    println!(
        "autonomous_sim_check=completed persistent_device=true steps=3 original_home=true original_world=true original_outcomes=true stationary=true monotonic=true model=none task_acceptance=false"
    );
    Ok(())
}

pub(super) fn persist_origin(
    owner: &AutonomousSim,
    clock: ClockId,
    path: &std::path::Path,
) -> Result<kinetra_protocol::TaskOriginArchive, OwnerError> {
    // Startup ordinary IO, before any query, plan or actuator dispatch. This
    // root file is not a complete task journal or physical success proof.
    let archive = setup::build(
        "original task origin",
        (match owner.goal_evidence {
            kinetra_protocol::TaskGoalEvidencePolicy::OriginalOutcome => {
                kinetra_protocol::TaskOriginArchive::new
            }
            kinetra_protocol::TaskGoalEvidencePolicy::IndependentObservation => {
                kinetra_protocol::TaskOriginArchive::new_with_goal_observations
            }
        })(
            RuntimeId::new(clock.get()).ok_or(OwnerError::Scope)?,
            clock
                .get()
                .checked_add(1)
                .and_then(RuntimeGenerationId::new)
                .ok_or(OwnerError::Scope)?,
            owner.task.declaration().clone(),
            owner.goal.home_anchor().clone(),
        ),
    )?;
    setup::build("task origin publication", archive.publish_new(path))?;
    Ok(archive)
}

pub(super) fn publish_origin(
    owner: &AutonomousSim,
    clock: ClockId,
    path: &std::path::Path,
) -> Result<kinetra_protocol::TaskOriginArchive, OwnerError> {
    let archive = persist_origin(owner, clock, path)?;
    println!(
        "task_origin_archive=true original_home=true synced_closed_reopened=true task_journal=false"
    );
    Ok(archive)
}

enum ArchiveTarget {
    None,
    Origin(std::path::PathBuf),
    Evidence(std::path::PathBuf),
}

fn arguments(mut args: impl Iterator<Item = String>) -> Result<(bool, ArchiveTarget), OwnerError> {
    let (cancel, origin_archive) = match args.next() {
        None => (false, ArchiveTarget::None),
        Some(arg) if arg == "--cancel" => (true, ArchiveTarget::None),
        Some(arg) if arg == "--origin-archive" => (
            false,
            ArchiveTarget::Origin(std::path::PathBuf::from(
                args.next().ok_or(OwnerError::Scope)?,
            )),
        ),
        Some(arg) if arg == "--evidence-directory" => (
            false,
            ArchiveTarget::Evidence(std::path::PathBuf::from(
                args.next().ok_or(OwnerError::Scope)?,
            )),
        ),
        _ => return Err(OwnerError::Scope),
    };
    if args.next().is_some() {
        return Err(OwnerError::Scope);
    }
    Ok((cancel, origin_archive))
}

fn declaration(at: kinetra_core::Timestamp) -> Result<TaskDeclaration, OwnerError> {
    setup::build(
        "qualification task",
        TaskDeclaration::new(
            setup::build(
                "qualification task identity",
                TaskIdentity::new(
                    TaskId::from_u128(1),
                    SessionId::from_u128(2),
                    PrincipalId::from_u128(3),
                    at,
                    setup::build(
                        "original task deadline",
                        at.checked_add(Duration::from_secs(180)),
                    )?,
                ),
            )?,
            setup::build(
                "qualification goal",
                VisitAndReturnGoal::new(
                    &[WorldEntityId::from_u128(4), WorldEntityId::from_u128(5)],
                    WorldEntityId::from_u128(6),
                ),
            )?,
            TaskLimits::SIMULATION,
        ),
    )
}
