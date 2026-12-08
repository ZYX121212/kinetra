//! Ordinary post-control persistence and independent goal-measurement source join.
use super::{AutonomousSim, OwnerError, setup, transition_codec};
use kinetra_core::TaskGoalObservation;
use kinetra_protocol::{
    TaskGoalEvidencePolicy, TaskGoalObservationArchive, TaskOriginArchive, TaskTransitionArchive,
};
use kinetra_runtime::{TaskReplayOperation, TaskTransition};
use std::{
    fs::{File, OpenOptions},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

fn name(id: kinetra_core::EventId) -> String {
    format!("goal-observation-{:032x}.pb", id.as_u128())
}
fn check(root: &TaskOriginArchive, source: &TaskGoalObservationArchive) -> Result<(), OwnerError> {
    if root.goal_evidence_policy() != TaskGoalEvidencePolicy::IndependentObservation
        || source.runtime_id() != root.runtime_id()
        || source.generation() != root.generation()
        || source.observation().task() != root.declaration().identity()
        || source.observation().snapshot().source() != root.home().source()
    {
        return Err(OwnerError::Scope);
    }
    Ok(())
}
pub(super) fn persist_slot(
    owner: &AutonomousSim,
    slot: usize,
    root: &TaskOriginArchive,
    directory: &Path,
) -> Result<(), OwnerError> {
    let Some(source) = owner.goal_observations.get(slot).and_then(Option::as_ref) else {
        return Ok(());
    };
    let archive =
        TaskGoalObservationArchive::new(root.runtime_id(), root.generation(), source.clone());
    check(root, &archive)?;
    let path = directory.join(name(source.id()));
    let mut file = setup::build(
        "exclusive goal source",
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path),
    )?;
    setup::build("complete goal source write", archive.write_to(&mut file))?;
    setup::build("goal source sync", file.sync_all())?;
    drop(file);
    setup::build(
        "goal source directory sync",
        File::open(directory).and_then(|f| f.sync_all()),
    )?;
    let cold = setup::build(
        "cold goal source",
        TaskGoalObservationArchive::read_from(&mut setup::build(
            "goal source reopen",
            File::open(path),
        )?),
    )?;
    if setup::build("original goal source bytes", archive.encode())?
        != setup::build("cold goal source bytes", cold.encode())?
    {
        return Err(OwnerError::Scope);
    }
    Ok(())
}
pub(super) fn read(
    root: &TaskOriginArchive,
    prefix: &TaskTransitionArchive,
    directory: &Path,
) -> Result<Vec<TaskGoalObservationArchive>, OwnerError> {
    let (capabilities, _, _) = setup::replay_context(root.declaration())?;
    let mut sources =
        Vec::with_capacity(usize::from(root.declaration().limits().motion_attempts()));
    for raw in prefix.records() {
        let record = setup::build(
            "goal source reference record",
            transition_codec::decode(raw, &capabilities),
        )?;
        if let TaskReplayOperation::AcceptObservedGoal {
            observation,
            execution,
            intent,
        } = record.operation()
        {
            if sources.len() >= usize::from(root.declaration().limits().motion_attempts()) {
                return Err(OwnerError::Scope);
            }
            let source = setup::build(
                "independent original goal source",
                TaskGoalObservationArchive::read_from(&mut setup::build(
                    "original goal source open",
                    File::open(directory.join(name(*observation))),
                )?),
            )?;
            check(root, &source)?;
            if source.observation().id() != *observation
                || source.observation().execution_id() != *execution
                || source.observation().intent_id() != *intent
            {
                return Err(OwnerError::Scope);
            }
            sources.push(source);
        }
    }
    Ok(sources)
}
pub(super) fn accepted(owner: &AutonomousSim) -> Vec<TaskGoalObservation> {
    owner
        .task
        .journal()
        .records()
        .filter_map(|r| match r.transition() {
            TaskTransition::GoalObserved { observation, .. } => owner
                .goal_observations
                .iter()
                .flatten()
                .find(|s| s.id() == *observation)
                .cloned(),
            _ => None,
        })
        .collect()
}
