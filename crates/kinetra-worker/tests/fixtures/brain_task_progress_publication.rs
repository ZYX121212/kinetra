//! Actual Worker produces progress without model-supplied bytes or warehouse records.
use super::*;
use kinetra_core::{MemoryRecord, MemorySourceReference};
fn start(repository: &SharedMemory, scene_change: bool) -> Recorded {
    let directory = std::env::temp_dir().join(format!(
        "kinetra-task-progress-producer-{}-{:?}-{}",
        std::process::id(),
        std::thread::current().id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    let mut session = Session::with_task_memory(
        Some(&directory),
        scene_change,
        true,
        false,
        Some(&repository.0),
        TaskMemory::Progress,
    );
    session.send("record");
    assert!(session.read().contains("recording_ready"));
    Recorded { directory, session }
}
fn progress(repository: &SharedMemory) -> MemoryRecord {
    repository
        .snapshot()
        .records()
        .iter()
        .find(|r| r.tags().iter().any(|t| t.as_ref() == "task-progress-v1"))
        .expect("automatic progress record")
        .clone()
}
fn source_path(repository: &SharedMemory, reference: &MemorySourceReference) -> std::path::PathBuf {
    use std::fmt::Write as _;
    let mut digest = String::with_capacity(64);
    for b in reference.digest() {
        write!(&mut digest, "{b:02x}").expect("string formatting");
    }
    repository.0.join(format!("source-{digest}.task.pb"))
}
fn invoke(reader: &mut Recorded, entity: u128) -> serde_json::Value {
    let revision = reader.session.state();
    reader
        .session
        .send(&format!("invoke {entity:032x} {revision}"));
    serde_json::from_str(&reader.session.read()).expect("physical result and durable progress")
}
#[test]
fn actual_worker_automatically_publishes_complete_progress_and_only_meaningful_revisions() {
    let repository = SharedMemory::new();
    let mut reader = start(&repository, false);
    let initial = repository.snapshot();
    assert_eq!(initial.records().len(), 1);
    let root = reader.prefix(0).origin().clone();
    assert_eq!(invoke(&mut reader, 4)["verified"], true);
    let first = progress(&repository);
    assert_eq!(first.revision(), kinetra_core::MemoryRevision::FIRST);
    assert_eq!(first.sources().len(), 1);
    let first_bytes =
        std::fs::read(source_path(&repository, &first.sources()[0])).expect("automatic source");
    let snapshot = repository.snapshot();
    reader.session.send("model");
    assert!(reader.session.read().contains("model_attempt_reserved"));
    assert_eq!(repository.snapshot(), snapshot);
    let (query, context) = first_views(&mut reader, &first);
    let mut updated = None;
    assert_eq!(repository.snapshot(), snapshot);
    for (entity, revision) in [(5, 2), (6, 3)] {
        let result = invoke(&mut reader, entity);
        assert_eq!(result["verified"], true);
        let current = progress(&repository);
        assert_eq!(current.revision().get(), revision);
        assert_eq!(current.id(), first.id());
        assert_eq!(current.created_at(), first.created_at());
        assert_eq!(current.retention(), first.retention());
        assert_eq!(current.sources()[0], first.sources()[0]);
        assert_eq!(current.sources().len(), 2);
        let bytes =
            std::fs::read(source_path(&repository, &current.sources()[1])).expect("current source");
        let (archive, digest) =
            kinetra_protocol::TaskProgressArchive::<4096, 256, 1>::decode_with_digest(&bytes)
                .expect("complete current source");
        assert_eq!(archive.task().origin(), &root);
        assert_eq!(digest, current.sources()[1].digest());
        assert_eq!(
            archive.children().count(),
            usize::try_from(revision).expect("three children")
        );
        if entity == 5 {
            let changed = delivered_context(&mut reader);
            assert!(matches!(
                context_memory::packet(&changed).memory().entries(),
                [kinetra_core::ContextMemoryEntry::Excluded {
                    reason: kinetra_core::ContextMemoryExclusion::WithdrawnOrChanged,
                    ..
                }]
            ));
            let latest_query = delivered_memory_query(&mut reader, "task-progress-v1");
            assert_eq!(
                response(&latest_query)
                    .hits()
                    .expect("current query")
                    .records(),
                std::slice::from_ref(&current)
            );
            let latest_context = delivered_context(&mut reader);
            assert_context_progress(&latest_context, &current);
            updated = Some(UpdatedContextEvidence {
                query: latest_query,
                context: latest_context,
                withdrawn: changed,
                source: bytes.clone(),
            });
        }
        if entity == 6 {
            assert_eq!(result["feedback"]["task_completed"], true);
            assert!(current.body().contains("final_return_confirmed=true"));
        }
    }
    reader.session.close();
    assert_eq!(progress(&repository).revision().get(), 3);
    verify_current_source(
        &reader,
        &repository,
        &query,
        &context,
        updated.as_ref().expect("updated progress Context"),
    );
    assert_eq!(
        std::fs::read(source_path(&repository, &first.sources()[0])).expect("retained initial"),
        first_bytes
    );
    assert!(
        repository
            .snapshot()
            .records()
            .contains(&initial.records()[0])
    );
    println!(
        "task_progress_publish actual_worker=true automatic_sources=true revisions=3 exact_initial_anchor=true creation_retention_unchanged=true original_root=true charges_only_no_revision=true actual_query=true context_full_progress=true updated_two_sources=true old_revision_withdrawn=true original_limits_retained=true all_three_goals=true provider=none"
    );
}
#[test]
fn actual_worker_progress_publication_refuses_lost_anchor_and_durable_removal_without_revival() {
    for fault in ["anchor", "removal", "missing", "corrupt"] {
        let repository = SharedMemory::new();
        let mut reader = start(&repository, false);
        assert_eq!(invoke(&mut reader, 4)["verified"], true);
        let first = progress(&repository);
        if fault == "removal" {
            let snapshot = repository.snapshot();
            let mut index = kinetra_runtime::MemoryIndex::from_snapshot(&snapshot);
            index
                .remove(first.id(), first.revision(), first.created_at())
                .expect("trusted removal");
            let mut store = kinetra_platform::process::MemoryArchiveStore::open(
                &repository.0,
                snapshot.scope(),
            )
            .expect("sole writer");
            store
                .publish(snapshot.generation(), &index.snapshot().expect("tombstone"))
                .expect("durable tombstone");
        } else if fault == "missing" {
            std::fs::remove_file(repository.0.join("memory.archive")).expect("actual archive loss");
        } else if fault == "corrupt" {
            std::fs::write(
                repository.0.join("memory.archive"),
                b"original damaged warehouse",
            )
            .expect("actual storage damage");
        } else {
            std::fs::remove_file(source_path(&repository, &first.sources()[0]))
                .expect("actual anchor loss");
        }
        let original = std::fs::read(repository.0.join("memory.archive")).ok();
        let revision = reader.session.state();
        reader
            .session
            .send(&format!("invoke {:032x} {revision}", 5));
        let mut response = String::new();
        assert_eq!(
            reader
                .session
                .reader
                .read_line(&mut response)
                .expect("terminal publication refusal"),
            0
        );
        reader.session.close_with_status(false);
        assert_eq!(
            std::fs::read(repository.0.join("memory.archive")).ok(),
            original
        );
        assert!(reader.directory.join("step-1.pb").exists());
        assert!(!reader.directory.join("step-2.pb").exists());
    }
    println!(
        "task_progress_publish_fault actual_worker=true current_anchor_loss=refused durable_removal=not_revived warehouse_unchanged=true missing_warehouse_not_recreated=true corrupt_warehouse_not_replaced=true settled_physics_retained=true no_false_ack=true provider=none"
    );
}

#[test]
fn actual_worker_progress_preserves_failed_motion_and_stop_without_completion() {
    let repository = SharedMemory::new();
    let mut reader = start(&repository, true);
    assert_eq!(invoke(&mut reader, 4)["verified"], false);
    let failed = progress(&repository);
    assert!(failed.body().contains("final_return_confirmed=false"));
    assert!(failed.body().contains(
        "Unresolved targets=[00000000000000000000000000000004,00000000000000000000000000000005,"
    ));
    reader.session.send("stop");
    assert!(reader.session.read().contains("\"stopped\":true"));
    reader.session.close();
    let stopped = progress(&repository);
    assert_eq!(stopped.id(), failed.id());
    assert!(stopped.revision() > failed.revision());
    assert_eq!(stopped.sources()[0], failed.sources()[0]);
    assert!(stopped.body().contains("final_return_confirmed=false"));
    assert!(stopped.body().contains("physical_outcomes=1"));
    assert!(reader.directory.join("step-0.pb").exists());
    assert!(!reader.directory.join("step-1.pb").exists());
    println!(
        "task_progress_publish_failure actual_worker=true changed_scene=true failed_physics_retained=true original_unresolved_targets=true stop_advances_revision=true final_return=false no_second_motion=true provider=none"
    );
}

fn verify_current_source(
    reader: &Recorded,
    repository: &SharedMemory,
    query: &kinetra_protocol::MemoryQueryArchive,
    context: &kinetra_protocol::ContextQueryArchive,
    updated: &UpdatedContextEvidence,
) {
    let record = progress(repository);
    let path = source_path(repository, &record.sources()[1]);
    let digest = path
        .file_name()
        .expect("source name")
        .to_str()
        .expect("source hex")
        .strip_prefix("source-")
        .expect("source prefix")
        .strip_suffix(".task.pb")
        .expect("source suffix");
    let output = Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
        .arg("--task-progress-source-replay")
        .arg(reader.directory.join("origin.pb"))
        .arg(&path)
        .arg(digest)
        .arg("77")
        .env_remove("OPENAI_API_KEY")
        .env_remove("DEEPSEEK_API_KEY")
        .output()
        .expect("actual complete-source replay");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = String::from_utf8(output.stdout).expect("replay report");
    assert!(report.contains("phase=Completed"));
    assert!(report.contains("physical_outcomes=3"));
    assert!(report.contains("final_return_confirmed=true"));
    if let Some(parent) = std::env::var_os("KINETRA_TASK_PROGRESS_PUBLICATION_EVIDENCE") {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        let destination = std::path::PathBuf::from(parent);
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&destination)
            .expect("exclusive retained evidence");
        for (from, name) in [
            (reader.directory.join("origin.pb"), "origin.pb"),
            (
                source_path(repository, &record.sources()[0]),
                "initial.task.pb",
            ),
            (path.clone(), "current.task.pb"),
            (repository.0.join("memory.archive"), "memory.archive"),
        ] {
            std::fs::copy(from, destination.join(name)).expect("retain original bytes");
        }
        for (name, bytes) in [
            (
                "memory-query.pb",
                query.encode().expect("original delivered query"),
            ),
            (
                "context-query.pb",
                context.encode().expect("original refusal"),
            ),
            ("cli.log", report.into_bytes()),
            (
                "updated-memory-query.pb",
                updated.query.encode().expect("latest query"),
            ),
            (
                "updated-context-query.pb",
                updated.context.encode().expect("latest complete Context"),
            ),
            (
                "withdrawn-context-query.pb",
                updated
                    .withdrawn
                    .encode()
                    .expect("withdrawn original revision"),
            ),
            ("updated.task.pb", updated.source.clone()),
        ] {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(destination.join(name))
                .expect("exclusive retained record");
            file.write_all(&bytes).expect("complete original record");
            file.sync_all().expect("sync evidence");
        }
    }
    println!(
        "task_progress_publish_replay actual_worker_source=true independent_original_root=true actual_cli=true full_task_world_physics=true original_charge_history=true original_goals_complete=true provider=none"
    );
}

#[test]
fn actual_worker_refuses_missing_warehouse_before_initial_progress_without_empty_replacement() {
    let repository = SharedMemory::new();
    let mut reader = start(&repository, false);
    std::fs::remove_file(repository.0.join("memory.archive"))
        .expect("remove declaration warehouse");
    let revision = reader.session.state();
    reader
        .session
        .send(&format!("invoke {:032x} {revision}", 4));
    let mut response = String::new();
    assert_eq!(
        reader
            .session
            .reader
            .read_line(&mut response)
            .expect("truthful terminal refusal"),
        0
    );
    reader.session.close_with_status(false);
    assert!(!repository.0.join("memory.archive").exists());
    assert!(reader.directory.join("step-0.pb").exists());
    assert!(!reader.directory.join("step-1.pb").exists());
    println!(
        "task_progress_publish_initial_loss actual_worker=true missing_warehouse_not_recreated=true no_empty_replacement=true original_physics_retained=true no_false_ack=true provider=none"
    );
}

struct UpdatedContextEvidence {
    query: kinetra_protocol::MemoryQueryArchive,
    context: kinetra_protocol::ContextQueryArchive,
    withdrawn: kinetra_protocol::ContextQueryArchive,
    source: Vec<u8>,
}
fn assert_context_progress(
    context: &kinetra_protocol::ContextQueryArchive,
    expected: &MemoryRecord,
) {
    assert!(matches!(context_memory::packet(context).memory().entries(),
        [kinetra_core::ContextMemoryEntry::Historical { record, .. }] if record.as_ref() == expected));
    let kinetra_protocol::ContextQueryOutcome::Response(response) = context.outcome() else {
        panic!("complete context");
    };
    assert_eq!(
        response
            .archive()
            .encode()
            .expect("complete compact context")[8],
        2
    );
}
fn first_views(
    reader: &mut Recorded,
    first: &MemoryRecord,
) -> (
    kinetra_protocol::MemoryQueryArchive,
    kinetra_protocol::ContextQueryArchive,
) {
    let query = delivered_memory_query(reader, "task-progress-v1");
    assert_eq!(
        response(&query)
            .hits()
            .expect("actual query delivery")
            .records(),
        std::slice::from_ref(first)
    );
    let context = delivered_context(reader);
    assert!(
        matches!(context_memory::packet(&context).memory().entries(),
        [kinetra_core::ContextMemoryEntry::Historical { record, .. }] if record.as_ref() == first)
    );
    let kinetra_protocol::ContextQueryOutcome::Response(context_response) = context.outcome()
    else {
        panic!("complete context");
    };
    assert_eq!(
        context_response
            .archive()
            .encode()
            .expect("complete compact context")[8],
        2
    );
    (query, context)
}
fn delivered_context(reader: &mut Recorded) -> kinetra_protocol::ContextQueryArchive {
    use kinetra_protocol::{AgentContextRejectionCode, ContextQueryOutcome};
    let mut previous: Option<(kinetra_protocol::AgentContextQueryRequest, u16)> = None;
    for attempt in 0..4 {
        let context = context_memory::context(reader);
        let request = context.outcome().request();
        let ordinal = match context.outcome() {
            ContextQueryOutcome::Response(response) => response.ordinal(),
            ContextQueryOutcome::Rejected(rejected) => {
                assert_eq!(rejected.code(), AgentContextRejectionCode::Expired);
                let wait = request
                    .declaration()
                    .identity()
                    .deadline()
                    .checked_duration_since(request.requested_at())
                    .expect("original window")
                    .min(std::time::Duration::from_millis(100));
                assert!(
                    rejected
                        .wall_elapsed()
                        .is_some_and(|elapsed| elapsed >= wait)
                );
                rejected.ordinal().expect("original paid Context")
            }
        };
        if let Some((original, charge)) = &previous {
            assert_eq!(request.declaration(), original.declaration());
            assert_eq!(request.context_id().get(), original.context_id().get() + 1);
            assert_eq!(ordinal, charge + 1);
        }
        if matches!(context.outcome(), ContextQueryOutcome::Response(_)) {
            return context;
        }
        previous = Some((request.clone(), ordinal));
        if attempt < 3 {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }
    panic!("complete current Context within separately charged original deadlines");
}
