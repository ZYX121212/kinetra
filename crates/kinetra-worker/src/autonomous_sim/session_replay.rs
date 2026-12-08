//! Read-only reconstruction; original bytes grant no permission to execute again.
use super::{EVENT_CAPACITY, OwnerError, SOURCE_CAPACITY, setup, transition_replay};
use kinetra_protocol::{
    TaskCommandCloseRecord, TaskCommandRecord, TaskCommandScope, TaskOriginArchive,
    TaskSessionCloseRecord, TaskTransitionArchive, WorldEpisodeArchive, WorldSourceArchive,
};
use kinetra_runtime::{
    TaskReplaySummary, WorldChildSettlementAdapter, WorldReplayConfig, WorldSourceHistory,
};
use std::{
    ffi::OsString,
    fs::File,
    path::{Path, PathBuf},
};

pub(crate) fn read(
    mut args: impl Iterator<Item = OsString>,
) -> Result<TaskReplaySummary, OwnerError> {
    // The caller supplies a separately retained root; never discover trust from this directory.
    let root_path = PathBuf::from(args.next().ok_or(OwnerError::Scope)?);
    let directory = PathBuf::from(args.next().ok_or(OwnerError::Scope)?);
    if args.next().is_some() {
        return Err(OwnerError::Scope);
    }
    let origin = setup::build(
        "independent replay root",
        TaskOriginArchive::read_from(&mut setup::build(
            "independent root open",
            File::open(root_path),
        )?),
    )?;
    let binding = setup::build(
        "original session close",
        TaskSessionCloseRecord::read_from(
            &mut setup::build(
                "session close open",
                File::open(directory.join("session-close.pb")),
            )?,
            &origin,
        ),
    )?;
    let identity = origin.declaration().identity();
    let scope = setup::build(
        "independent command scope",
        TaskCommandScope::new(
            identity.id(),
            identity.session(),
            identity.declared_at().domain().id(),
        ),
    )?;
    let close = setup::build(
        "original command close",
        TaskCommandCloseRecord::read_from(
            &mut setup::build(
                "command close open",
                File::open(directory.join("command-close.pb")),
            )?,
            scope,
        ),
    )?;
    let extent = setup::build("original command extent", close.extent())?;
    let records = commands(&directory, scope, extent.record_count())?;
    let prefix = binding.final_prefix_index();
    let task = setup::build(
        "original final task",
        TaskTransitionArchive::read_from(&mut setup::build(
            "task prefix open",
            File::open(directory.join(format!("session-prefix-{prefix}.pb"))),
        )?),
    )?;
    let world = if binding.world_count() == 0 {
        None
    } else {
        Some(setup::build(
            "original final World",
            WorldSourceArchive::<SOURCE_CAPACITY>::read_from(&mut setup::build(
                "World prefix open",
                File::open(directory.join(format!("world-prefix-{prefix}.pb"))),
            )?),
        )?)
    };
    if let Some(world) = &world {
        setup::build(
            "complete final World history",
            WorldSourceHistory::new(world.events(), binding.world_count() as u64, None),
        )?;
    }
    let children = read_children(&directory, binding.child_count())?;
    let rebound = setup::build(
        "independent close binding",
        TaskSessionCloseRecord::new(&close, prefix, &origin, &task, world.as_ref(), &children),
    )?;
    if setup::build("original binding bytes", binding.encode())?
        != setup::build("reopened binding bytes", rebound.encode())?
    {
        return Err(OwnerError::Scope);
    }
    setup::build(
        "complete original components",
        binding.verify_components(&origin, &records, &task, world.as_ref(), &children),
    )?;
    let (capabilities, profile, goal) = setup::replay_context(origin.declaration())?;
    let outcomes = outcomes(&children, profile)?;
    let sources = super::goal_sources::read(&origin, &task, &directory)?;
    let observations = sources
        .iter()
        .map(|s| s.observation().clone())
        .collect::<Vec<_>>();
    transition_replay::replay_observed(
        &task,
        &origin,
        &outcomes,
        &capabilities,
        &profile,
        goal,
        &observations,
    )
}

fn read_children(directory: &Path, count: usize) -> Result<Vec<Child>, OwnerError> {
    (0..count)
        .map(|index| {
            setup::build(
                "original physical child",
                WorldEpisodeArchive::<EVENT_CAPACITY, SOURCE_CAPACITY, 1>::read_from(
                    &mut setup::build(
                        "physical child open",
                        File::open(directory.join(format!("step-{index}.pb"))),
                    )?,
                ),
            )
        })
        .collect::<Result<Vec<_>, OwnerError>>()
}

fn commands(
    directory: &Path,
    scope: TaskCommandScope,
    count: u16,
) -> Result<Vec<TaskCommandRecord>, OwnerError> {
    (0..count)
        .map(|index| {
            setup::build(
                "original command record",
                TaskCommandRecord::read_from(
                    &mut setup::build(
                        "command record open",
                        File::open(directory.join(format!("command-{index}.pb"))),
                    )?,
                    scope,
                ),
            )
        })
        .collect::<Result<Vec<_>, OwnerError>>()
}

type Child = WorldEpisodeArchive<EVENT_CAPACITY, SOURCE_CAPACITY, 1>;
pub(super) fn outcomes(
    children: &[Child],
    profile: kinetra_runtime::WorldMotionProfile,
) -> Result<Vec<kinetra_runtime::WorldChildOutcome>, OwnerError> {
    children
        .iter()
        .map(|child| {
            let history = setup::build(
                "complete physical World source",
                WorldSourceHistory::new(
                    child.source().events(),
                    child.source().events().len() as u64,
                    None,
                ),
            )?;
            setup::build(
                "independent physical causal outcome",
                WorldChildSettlementAdapter::world_outcome::<3>(
                    child.execution().execution_id(),
                    child.execution().events(),
                    None,
                    history,
                    WorldReplayConfig::new(profile, setup::verifier()?),
                ),
            )
        })
        .collect::<Result<Vec<_>, OwnerError>>()
}
