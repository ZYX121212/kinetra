//! Actual Sim component bytes and independent complete-source replay; provider=none.
use super::*;
use kinetra_core::*;
use kinetra_protocol::{
    EpisodeArchive, TaskOriginArchive, TaskProgressArchive, TaskProgressArchiveError,
    TaskTransitionArchive, WorldEpisodeArchive, WorldSourceArchive,
};
use std::{
    fs::{self, File, OpenOptions},
    io::Write as _,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::PathBuf,
};
type Archive = TaskProgressArchive<4096, 256, 1>;
fn origin(fixture: &Fixture) -> TaskOriginArchive {
    TaskOriginArchive::new(
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(2).expect("generation"),
        fixture.owner.task.declaration().clone(),
        fixture.home.clone(),
    )
    .expect("independent fixture origin")
}
fn components(fixture: &Fixture, root: &TaskOriginArchive) -> Archive {
    let records = fixture
        .owner
        .task
        .journal()
        .records()
        .map(|r| super::super::transition_codec::encode(r).expect("original canonical record"))
        .collect();
    let prefix = TaskTransitionArchive::new(root.clone(), records, fixture.records.len(), false)
        .expect("actual producer count");
    let children = fixture
        .physical
        .iter()
        .enumerate()
        .map(|(slot, outcome)| {
            let physical = fixture.owner.steps[slot]
                .events()
                .copied()
                .collect::<Vec<_>>();
            let source = fixture
                .owner
                .source
                .events()
                .take_while(|e| {
                    e.recorded_at().as_nanos() <= outcome.proposal().proposed_at().as_nanos()
                })
                .copied()
                .collect::<Vec<_>>();
            let physical_count = physical.len() as u64;
            let source_count = source.len() as u64;
            WorldEpisodeArchive::new(
                EpisodeArchive::<4096, 1>::new(
                    root.runtime_id(),
                    root.generation(),
                    physical,
                    physical_count,
                    None,
                )
                .expect("original physical bytes"),
                WorldSourceArchive::<256>::new(
                    root.runtime_id(),
                    root.generation(),
                    source,
                    source_count,
                )
                .expect("original complete source prefix"),
            )
            .expect("original joined child")
            .encode()
            .expect("original full child bytes")
        })
        .collect();
    Archive::new(prefix, children).expect("complete canonical source")
}
fn reference(root: &TaskOriginArchive, bytes: &[u8], at: Timestamp) -> MemorySourceReference {
    let (_, digest) = Archive::decode_with_digest(bytes)
        .expect("structural source integrity, not semantic proof");
    MemorySourceReference::new(
        MemoryScope::new(
            root.declaration().identity().principal(),
            RobotId::new(77).expect("robot"),
        )
        .expect("scope"),
        root.declaration().identity(),
        MemorySourceKind::Task,
        digest,
        StateVersion::new(1),
        at,
    )
    .expect("independent source assertions")
}
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut text, "{byte:02x}").expect("string formatting");
    }
    text
}
fn save(root: &TaskOriginArchive, archive: &Archive, digest: [u8; 32]) -> (PathBuf, bool) {
    let retained = std::env::var_os("KINETRA_TASK_PROGRESS_SOURCE_EVIDENCE");
    let parent = retained
        .as_ref()
        .map_or_else(std::env::temp_dir, PathBuf::from);
    if retained.is_some() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&parent)
            .expect("owned evidence parent");
    }
    let path = parent.join(format!(
        "source-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("civil clock")
            .as_nanos()
    ));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&path)
        .expect("exclusive source fixture");
    let path = path.canonicalize().expect("canonical fixture");
    let mut original = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path.join("origin.pb"))
        .expect("exclusive root");
    root.write_to(&mut original).expect("root bytes");
    original.sync_all().expect("root sync");
    let mut source = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path.join("progress.task.pb"))
        .expect("exclusive source");
    archive.write_to(&mut source).expect("complete bytes");
    source.sync_all().expect("source sync");
    let mut pin = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path.join("expected-sha256.txt"))
        .expect("independent test digest pin");
    pin.write_all(hex(&digest).as_bytes())
        .expect("digest metadata");
    pin.sync_all().expect("pin sync");
    File::open(&path)
        .expect("directory")
        .sync_all()
        .expect("directory sync");
    (path, retained.is_some())
}
#[test]
fn task_progress_source_reopens_full_actual_task_world_and_physical_bytes_without_new_execution() {
    let fixture = Fixture::complete();
    let root = origin(&fixture);
    let archive = components(&fixture, &root);
    let bytes = archive.encode().expect("complete archive");
    let at = fixture
        .records
        .last()
        .expect("original final record")
        .recorded_at();
    let reference = reference(&root, &bytes, at);
    let before = (
        fixture.owner.state_version,
        fixture.owner.world_version,
        fixture.owner.task.journal().produced_count(),
    );
    let facts = super::super::transition_replay::progress_source(&reference, &root, &bytes)
        .expect("independent byte/World/physical/Task replay");
    assert!(facts.body().contains("phase=Completed"));
    assert!(facts.body().contains("final_return_confirmed=true"));
    let (path, retained) = save(&root, &archive, reference.digest());
    let cold =
        Archive::read_from(&mut File::open(path.join("progress.task.pb")).expect("source open"))
            .expect("independent cold decode");
    assert_eq!(cold.encode().expect("same source"), bytes);
    let output = super::super::transition_replay::read_progress_source(
        [
            path.join("origin.pb").into_os_string(),
            path.join("progress.task.pb").into_os_string(),
            hex(&reference.digest()).into(),
            "77".into(),
        ]
        .into_iter(),
    )
    .expect("same production read-only entry");
    assert!(output.contains(
        "whole_digest=verified world_physics_task=verified historical_only=true new_execution=false"
    ));
    assert!(output.contains(facts.body()));
    assert_eq!(
        (
            fixture.owner.state_version,
            fixture.owner.world_version,
            fixture.owner.task.journal().produced_count()
        ),
        before
    );
    if !retained {
        fs::remove_dir_all(path).expect("remove only owned fixture");
    }
    println!(
        "task_progress_source actual_sim=true complete_task_world_physical_bytes=true independent_root=true whole_digest=true private_cold_reopened=true production_reader=true original_goals=true no_new_execution=true provider=none"
    );
}
#[test]
fn task_progress_source_refuses_missing_physics_forged_goal_flags_and_substituted_whole_source() {
    let fixture = Fixture::complete();
    let root = origin(&fixture);
    let archive = components(&fixture, &root);
    let original = archive.encode().expect("original");
    let at = fixture.records.last().expect("time").recorded_at();
    let missing = Archive::new(
        archive.task().clone(),
        archive.children().take(2).map(<[u8]>::to_vec).collect(),
    )
    .expect("structurally valid incomplete physics")
    .encode()
    .expect("valid checksum");
    assert!(
        super::super::transition_replay::progress_source(
            &reference(&root, &missing, at),
            &root,
            &missing
        )
        .is_err()
    );
    let unused = Archive::new(
        TaskTransitionArchive::new(
            root.clone(),
            archive
                .task()
                .records()
                .take(5)
                .map(<[u8]>::to_vec)
                .collect(),
            5,
            false,
        )
        .expect("original shorter prefix"),
        archive.children().map(<[u8]>::to_vec).collect(),
    )
    .expect("structurally valid extra physical records")
    .encode()
    .expect("valid complete envelope");
    assert!(
        super::super::transition_replay::progress_source(
            &reference(&root, &unused, fixture.records[4].recorded_at()),
            &root,
            &unused
        )
        .is_err()
    );
    let mut records = archive
        .task()
        .records()
        .take(5)
        .map(<[u8]>::to_vec)
        .collect::<Vec<_>>();
    let last = &fixture.records[4];
    let TaskTransition::GoalAccepted {
        execution, intent, ..
    } = last.transition()
    else {
        panic!("original visit goal")
    };
    records[4] = super::super::transition_codec::encode_parts(
        4,
        last.recorded_at(),
        &TaskTransition::GoalAccepted {
            execution: *execution,
            intent: *intent,
            phase: TaskPlanPhase::Completed,
        },
    )
    .expect("forged source phase");
    let forged = Archive::new(
        TaskTransitionArchive::new(root.clone(), records, 5, false)
            .expect("canonical opaque records"),
        archive.children().take(1).map(<[u8]>::to_vec).collect(),
    )
    .expect("structural source only")
    .encode()
    .expect("resealed source");
    assert!(
        super::super::transition_replay::progress_source(
            &reference(&root, &forged, last.recorded_at()),
            &root,
            &forged
        )
        .is_err()
    );
    assert!(matches!(
        super::super::transition_replay::progress_source(
            &reference(&root, &original, at),
            &root,
            &missing
        ),
        Err(OwnerError::Scope)
    ));
    println!(
        "task_progress_source_fault actual_sim=true valid_checksum_not_progress=true missing_physics=refused extra_physics=refused forged_goal=refused source_substitution=refused provider=none"
    );
}
#[test]
fn task_progress_source_refuses_duplicate_order_and_foreign_original_runtime() {
    let fixture = Fixture::complete();
    let root = origin(&fixture);
    let archive = components(&fixture, &root);
    let duplicate = archive
        .children()
        .take(1)
        .map(<[u8]>::to_vec)
        .collect::<Vec<_>>();
    assert!(matches!(
        Archive::new(
            archive.task().clone(),
            vec![duplicate[0].clone(), duplicate[0].clone()]
        ),
        Err(TaskProgressArchiveError::Identity)
    ));
    let mut reversed = archive.children().map(<[u8]>::to_vec).collect::<Vec<_>>();
    reversed.reverse();
    assert!(matches!(
        Archive::new(archive.task().clone(), reversed),
        Err(TaskProgressArchiveError::Identity)
    ));
    let foreign = TaskOriginArchive::new(
        RuntimeId::new(99).expect("foreign runtime"),
        root.generation(),
        root.declaration().clone(),
        root.home().clone(),
    )
    .expect("foreign root same task identity");
    let empty = Archive::new(
        TaskTransitionArchive::new(foreign, vec![], 0, false).expect("foreign original"),
        vec![],
    )
    .expect("structural")
    .encode()
    .expect("foreign bytes");
    assert!(
        super::super::transition_replay::progress_source(
            &reference(&root, &empty, root.declaration().identity().declared_at()),
            &root,
            &empty
        )
        .is_err()
    );
    println!(
        "task_progress_source_identity actual_sim=true duplicate_child=refused noncanonical_order=refused foreign_runtime_root=refused provider=none"
    );
}

#[test]
fn task_progress_source_first_and_current_byte_replays_preserve_creation_on_revision_update() {
    let fixture = Fixture::complete();
    let root = origin(&fixture);
    let current = components(&fixture, &root);
    let first = Archive::new(
        TaskTransitionArchive::new(
            root.clone(),
            current
                .task()
                .records()
                .take(5)
                .map(<[u8]>::to_vec)
                .collect(),
            5,
            false,
        )
        .expect("original first prefix"),
        current.children().take(1).map(<[u8]>::to_vec).collect(),
    )
    .expect("original first complete bundle");
    let first_bytes = first.encode().expect("original first bytes");
    let current_bytes = current.encode().expect("original current bytes");
    let first_ref = reference(&root, &first_bytes, fixture.records[4].recorded_at());
    let current_ref = reference(
        &root,
        &current_bytes,
        fixture.records.last().expect("time").recorded_at(),
    );
    let first_facts =
        super::super::transition_replay::progress_source(&first_ref, &root, &first_bytes)
            .expect("original first complete replay");
    let current_facts =
        super::super::transition_replay::progress_source(&current_ref, &root, &current_bytes)
            .expect("original current complete replay")
            .extend_world_history(&first_facts)
            .expect("same full original prefix");
    let now = Timestamp::from_nanos(ClockDomain::realtime(1).expect("civil domain"), 1);
    let retention = MemoryRetention::new(
        now,
        now.checked_add(Duration::from_secs(86400)).expect("end"),
    )
    .expect("retention");
    let original = first_facts
        .record(MemoryId::new(99).expect("id"), retention)
        .expect("first fact");
    let replacement = current_facts
        .corrected_progress_record(&first_facts, &original, original.revision())
        .expect("byte-grounded revision");
    assert_eq!(replacement.id(), original.id());
    assert_eq!(replacement.created_at(), first_ref.recorded_at());
    assert_eq!(replacement.retention(), original.retention());
    assert_eq!(replacement.sources(), &[first_ref, current_ref]);
    assert_eq!(replacement.revision().get(), 2);
    assert_eq!(replacement.evidence(), MemoryEvidence::RecordedFact);
    assert!(replacement.body().contains("final_return_confirmed=true"));
    for source in replacement.sources() {
        assert_eq!(
            current_facts.inspect(source, &replacement),
            MemorySourceStatus::Verified
        );
    }
    println!(
        "task_progress_source_update actual_sim=true first_current_full_bytes=true canonical_task_prefix=true original_physics_retained=true creation_retention_unchanged=true exact_two_sources=true revision=2 authority=false provider=none"
    );
}

#[cfg(test)]
pub(in crate::autonomous_sim) struct QuerySourceFixture {
    pub(in crate::autonomous_sim) root: TaskOriginArchive,
    pub(in crate::autonomous_sim) first_bytes: Vec<u8>,
    pub(in crate::autonomous_sim) current_bytes: Vec<u8>,
    pub(in crate::autonomous_sim) first: MemoryRecord,
    pub(in crate::autonomous_sim) current: MemoryRecord,
}
#[cfg(test)]
pub(in crate::autonomous_sim) fn query_source_fixture() -> QuerySourceFixture {
    let fixture = Fixture::complete();
    let root = origin(&fixture);
    let archive = components(&fixture, &root);
    let first_archive = Archive::new(
        TaskTransitionArchive::new(
            root.clone(),
            archive
                .task()
                .records()
                .take(5)
                .map(<[u8]>::to_vec)
                .collect(),
            5,
            false,
        )
        .expect("original first prefix"),
        archive.children().take(1).map(<[u8]>::to_vec).collect(),
    )
    .expect("original first source");
    let first_bytes = first_archive.encode().expect("first bytes");
    let current_bytes = archive.encode().expect("current bytes");
    let first_ref = reference(&root, &first_bytes, fixture.records[4].recorded_at());
    let current_ref = reference(
        &root,
        &current_bytes,
        fixture.records.last().expect("time").recorded_at(),
    );
    let old = super::super::transition_replay::progress_source(&first_ref, &root, &first_bytes)
        .expect("first source replay");
    let new = super::super::transition_replay::progress_source(&current_ref, &root, &current_bytes)
        .expect("current source replay")
        .extend_world_history(&old)
        .expect("original prefix extended");
    let now = Timestamp::from_nanos(ClockDomain::realtime(1).expect("civil epoch"), 1);
    let retention = MemoryRetention::new(
        now,
        now.checked_add(Duration::from_secs(86400)).expect("end"),
    )
    .expect("retention");
    let first = old
        .record(MemoryId::new(101).expect("id"), retention)
        .expect("first record");
    let current = new
        .corrected_progress_record(&old, &first, first.revision())
        .expect("current revision");
    QuerySourceFixture {
        root,
        first_bytes,
        current_bytes,
        first,
        current,
    }
}
