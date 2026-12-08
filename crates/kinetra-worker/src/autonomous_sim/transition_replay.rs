//! Offline composition: original origin, independently sealed physics, full bytes.
use super::{OwnerError, setup, transition_codec};
use kinetra_protocol::TaskTransitionArchive;
use kinetra_runtime::{
    CapabilityRegistry, TaskJournalReplay, TaskReplayOperationInput, TaskReplaySummary,
    TaskReplayWorldContext, VisitGoalConfig, WorldChildOutcome, WorldMotionProfile,
};

#[cfg(test)]
pub(super) fn replay(
    archive: &TaskTransitionArchive,
    expected: &kinetra_protocol::TaskOriginArchive,
    physical: &[WorldChildOutcome],
    capabilities: &CapabilityRegistry,
    profile: &WorldMotionProfile,
    goal_config: VisitGoalConfig,
) -> Result<TaskReplaySummary, OwnerError> {
    replay_observed(
        archive,
        expected,
        physical,
        capabilities,
        profile,
        goal_config,
        &[],
    )
}
pub(super) fn replay_observed(
    archive: &TaskTransitionArchive,
    expected: &kinetra_protocol::TaskOriginArchive,
    physical: &[WorldChildOutcome],
    capabilities: &CapabilityRegistry,
    profile: &WorldMotionProfile,
    goal_config: VisitGoalConfig,
    observations: &[kinetra_core::TaskGoalObservation],
) -> Result<TaskReplaySummary, OwnerError> {
    let context = TaskReplayWorldContext::new(
        expected.declaration(),
        expected.home(),
        capabilities,
        profile,
        goal_config,
    );
    let context = goal_context(expected, context, observations)?;
    verify(archive, expected, physical, capabilities, context, None)
}
fn goal_context<'a>(
    root: &kinetra_protocol::TaskOriginArchive,
    context: TaskReplayWorldContext<'a>,
    sources: &'a [kinetra_core::TaskGoalObservation],
) -> Result<TaskReplayWorldContext<'a>, OwnerError> {
    match root.goal_evidence_policy() {
        kinetra_protocol::TaskGoalEvidencePolicy::OriginalOutcome if sources.is_empty() => {
            Ok(context)
        }
        kinetra_protocol::TaskGoalEvidencePolicy::IndependentObservation => {
            Ok(context.with_goal_observations(sources))
        }
        kinetra_protocol::TaskGoalEvidencePolicy::OriginalOutcome => Err(OwnerError::Scope),
    }
}
fn verify(
    archive: &TaskTransitionArchive,
    expected: &kinetra_protocol::TaskOriginArchive,
    physical: &[WorldChildOutcome],
    capabilities: &CapabilityRegistry,
    context: TaskReplayWorldContext<'_>,
    mut captured: Option<&mut Vec<kinetra_runtime::TaskReplayRecord>>,
) -> Result<TaskReplaySummary, OwnerError> {
    // File consistency is insufficient: expected root is independently retained.
    if setup::build("reopened task origin bytes", archive.origin().encode())?
        != setup::build("independent task origin bytes", expected.encode())?
    {
        return Err(OwnerError::Scope);
    }
    let payloads = archive.records().collect::<Vec<_>>();
    let operations = payloads
        .iter()
        .map(|bytes| {
            setup::build(
                "original task record decode",
                transition_codec::decode(bytes, capabilities),
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    let input = setup::build(
        "complete task operation input",
        TaskReplayOperationInput::new(
            expected.declaration(),
            &operations,
            archive.produced_count(),
            false,
        ),
    )?;
    let mut encoding_error = None;
    let result = TaskJournalReplay::world_operations(context, input, physical, |record| {
        if let kinetra_runtime::TaskTransition::Activated { proposal, .. } = record.transition() {
            if let Some(original) = physical
                .iter()
                .find(|p| p.proposal().execution_id() == proposal.execution_id())
            {
                let activation =
                    |p: &kinetra_core::IntentProposal<kinetra_core::WorldMotionIntent>| {
                        transition_codec::encode_parts(
                            0,
                            p.proposed_at(),
                            &kinetra_runtime::TaskTransition::Activated {
                                availability: p.availability(),
                                proposal: *p,
                            },
                        )
                    };
                match (activation(proposal), activation(original.proposal())) {
                    (Ok(rebuilt), Ok(original)) if rebuilt == original => {}
                    (Err(error), _) | (_, Err(error)) => {
                        encoding_error = Some(error);
                        return false;
                    }
                    _ => return false,
                }
            }
        }
        let valid = match transition_codec::encode(record) {
            Ok(bytes) => payloads
                .get(record.sequence())
                .is_some_and(|original| *original == bytes.as_slice()),
            Err(error) => {
                encoding_error = Some(error);
                false
            }
        };
        if valid {
            if let Some(records) = &mut captured {
                records.push(kinetra_runtime::TaskReplayRecord::from(record));
            }
        }
        valid
    });
    if let Some(error) = encoding_error {
        return setup::build("regenerated task record encode", Err(error));
    }
    setup::build("original task byte replay", result)
}

/// Complete Task progress byte reader on the ordinary trusted composition edge.
/// Expected root and source digest come from independently retained original metadata.
/// This does not inspect current filesystem availability, publish, or issue authority.
pub(super) fn progress_source(
    reference: &kinetra_core::MemorySourceReference,
    expected: &kinetra_protocol::TaskOriginArchive,
    bytes: &[u8],
) -> Result<kinetra_runtime::MemoryTaskProjection, OwnerError> {
    let (archive, digest) = setup::build(
        "complete original progress bundle",
        kinetra_protocol::TaskProgressArchive::<
            { super::EVENT_CAPACITY },
            { super::SOURCE_CAPACITY },
            1,
        >::decode_with_digest(bytes),
    )?;
    if reference.kind() != kinetra_core::MemorySourceKind::Task
        || reference.digest() != digest
        || reference.version().get() != u64::from(archive.version())
        || reference.task() != expected.declaration().identity()
    {
        return Err(OwnerError::Scope);
    }
    let (capabilities, profile, goal) = super::setup::replay_context(expected.declaration())?;
    let children = archive
        .children()
        .map(|bytes| {
            setup::build(
                "original bundled child",
                kinetra_protocol::WorldEpisodeArchive::<
                    { super::EVENT_CAPACITY },
                    { super::SOURCE_CAPACITY },
                    1,
                >::decode(bytes),
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    let physical = super::session_replay::outcomes(&children, profile)?;
    let context = TaskReplayWorldContext::new(
        expected.declaration(),
        expected.home(),
        &capabilities,
        &profile,
        goal,
    );
    let observations = archive
        .goal_observations()
        .map(|s| s.observation().clone())
        .collect::<Vec<_>>();
    let context = goal_context(expected, context, &observations)?;
    let mut records = Vec::with_capacity(archive.task().produced_count());
    verify(
        archive.task(),
        expected,
        &physical,
        &capabilities,
        context,
        Some(&mut records),
    )?;
    let input = setup::build(
        "original complete progress prefix",
        kinetra_runtime::TaskReplayInput::new(
            expected.declaration(),
            &records,
            archive.task().produced_count(),
            false,
        ),
    )?;
    setup::build(
        "independent original progress facts",
        kinetra_runtime::MemoryTaskProjection::from_world_history(
            *reference, context, input, &physical,
        ),
    )
}

/// Explicit offline inspection with an independently retained root and whole-file digest.
pub(crate) fn read_progress_source(
    mut args: impl Iterator<Item = std::ffi::OsString>,
) -> Result<String, OwnerError> {
    use std::{fs::File, io::Read, path::PathBuf};
    let trusted_path = PathBuf::from(args.next().ok_or(OwnerError::Scope)?);
    let path = PathBuf::from(args.next().ok_or(OwnerError::Scope)?);
    let hash = args
        .next()
        .and_then(|v| v.into_string().ok())
        .ok_or(OwnerError::Scope)?;
    let robot = args
        .next()
        .and_then(|v| v.into_string().ok())
        .and_then(|v| v.parse::<u128>().ok())
        .ok_or(OwnerError::Scope)?;
    if args.next().is_some() || hash.len() != 64 || !hash.is_ascii() {
        return Err(OwnerError::Scope);
    }
    let mut digest = [0; 32];
    for (slot, pair) in digest.iter_mut().zip(hash.as_bytes().chunks_exact(2)) {
        *slot = u8::from_str_radix(
            std::str::from_utf8(pair).map_err(|_| OwnerError::Scope)?,
            16,
        )
        .map_err(|_| OwnerError::Scope)?;
    }
    let expected = setup::build(
        "independent progress root",
        kinetra_protocol::TaskOriginArchive::read_from(&mut setup::build(
            "independent root open",
            File::open(trusted_path),
        )?),
    )?;
    let mut bytes = Vec::new();
    setup::build(
        "bounded complete progress read",
        setup::build("progress source open", File::open(path))?
            .take(kinetra_protocol::MAX_TASK_PROGRESS_ARCHIVE_BYTES as u64 + 1)
            .read_to_end(&mut bytes),
    )?;
    let archive = setup::build(
        "original progress framing",
        kinetra_protocol::TaskProgressArchive::<
            { super::EVENT_CAPACITY },
            { super::SOURCE_CAPACITY },
            1,
        >::decode(&bytes),
    )?;
    let (capabilities, _, _) = super::setup::replay_context(expected.declaration())?;
    let last = archive
        .task()
        .records()
        .last()
        .map(|raw| {
            setup::build(
                "original last progress timestamp",
                super::transition_codec::decode(raw, &capabilities),
            )
        })
        .transpose()?
        .map_or(expected.declaration().identity().declared_at(), |r| {
            r.recorded_at()
        });
    let scope = setup::build(
        "explicit original robot scope",
        kinetra_core::MemoryScope::new(
            expected.declaration().identity().principal(),
            setup::build("explicit robot", kinetra_core::RobotId::new(robot))?,
        ),
    )?;
    let reference = setup::build(
        "independent complete progress reference",
        kinetra_core::MemorySourceReference::new(
            scope,
            expected.declaration().identity(),
            kinetra_core::MemorySourceKind::Task,
            digest,
            kinetra_core::StateVersion::new(archive.version().into()),
            last,
        ),
    )?;
    let facts = progress_source(&reference, &expected, &bytes)?;
    Ok(format!(
        "task_progress_source=original_complete_bytes original_root=verified whole_digest=verified world_physics_task=verified historical_only=true new_execution=false\n{}",
        facts.body()
    ))
}
