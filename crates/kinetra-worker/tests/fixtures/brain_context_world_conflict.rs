//! Actual independent tasks, original registered World facts, changed scene and recovered action.
use super::*;
use kinetra_core::{ContextMemoryUse, WorldEntityId};
fn reader(repository: &SharedMemory) -> Recorded {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "kinetra-context-conflict-{}-{nonce}",
        std::process::id()
    ));
    let mut session =
        Session::with_memory_repository(Some(&directory), true, true, true, Some(&repository.0));
    session.send("record");
    assert!(session.read().contains("recording_ready"));
    session.state();
    let mut recording = Recorded { directory, session };
    let preparation = memory_query(&mut recording, "World");
    if let kinetra_protocol::MemoryQueryOutcome::Rejected(reason) = preparation.outcome() {
        assert_eq!(
            reason.code(),
            kinetra_protocol::AgentMemoryRejectionCode::Expired
        );
    }
    recording
}
fn assert_historical(
    packet: &kinetra_core::ContextPacket,
    record: &kinetra_core::MemoryRecord,
    usage: ContextMemoryUse,
    memory_charge: u16,
) {
    assert!(
        matches!(packet.memory().entries(), [ContextMemoryEntry::Historical {
        record: original, usage: actual }] if **original == *record && *actual == usage),
        "expected {usage:?}, recorded {:?}",
        packet.memory().entries()
    );
    assert_eq!(packet.progress().usage().memory_queries, memory_charge);
}
#[test]
fn actual_worker_foreign_historical_frame_never_compares_positions_and_recovery_uses_new_selection()
{
    let repository = SharedMemory::new();
    let mut task_a = recorded_into(&repository);
    task_a.session.close();
    let snapshot = repository.snapshot();
    let record = &snapshot.records()[0];
    let source = record.sources()[0];
    let original_world = std::fs::read(warehouse_path(&repository, &source, "world"))
        .expect("independent original World source");
    drop(task_a);
    let mut task_b = reader(&repository);
    let root = independent_root(&task_b);
    let original_query = delivered_memory_query(&mut task_b, "World");
    let memory_charge = response(&original_query).ordinal();
    assert_eq!(
        response(&original_query)
            .hits()
            .expect("original query")
            .records(),
        snapshot.records()
    );
    let query_bytes = original_query.encode().expect("original query bytes");
    let query_digest = kinetra_protocol::MemoryQueryArchive::decode_with_digest(&query_bytes)
        .expect("whole digest")
        .1;
    let before = context(&mut task_b);
    assert_historical(
        packet(&before),
        record,
        ContextMemoryUse::Historical,
        memory_charge,
    );
    assert_ne!(packet(&before).original().identity(), source.task());
    assert_ne!(
        packet(&before).control_frame(),
        task_a_frame(&original_world)
    );
    let original_selection = packet(&before)
        .world()
        .iter()
        .find(|view| view.selection().record().entity_id() == WorldEntityId::from_u128(4))
        .expect("original current selected entity")
        .selection();
    let version = task_b.session.state();
    task_b.session.send(&format!("invoke {:032x} {version}", 4));
    let failed: serde_json::Value =
        serde_json::from_str(&task_b.session.read()).expect("actual first action result");
    assert_eq!(failed["verified"], false);
    assert_eq!(failed["simulation_scene_change"], true);
    assert_eq!(failed["feedback"]["stationary"], true);
    assert_eq!(failed["feedback"]["task_completed"], false);
    let changed_version = task_b.session.state();
    assert!(changed_version > version);
    let changed = context(&mut task_b);
    let current = packet(&changed);
    assert_historical(current, record, ContextMemoryUse::Historical, memory_charge);
    assert_eq!(current.memory().health(), ContextMemoryHealth::Available);
    assert_eq!(
        current
            .memory()
            .reference()
            .expect("unchanged original query")
            .digest(),
        query_digest
    );
    assert_eq!(
        current.memory().queried_at(),
        Some(response(&original_query).completed_at())
    );
    let new_selection = current
        .world()
        .iter()
        .find(|view| view.selection().record().entity_id() == WorldEntityId::from_u128(4))
        .expect("independently current observation");
    assert!(new_selection.is_current());
    assert_ne!(
        new_selection.selection().record().geometry(),
        original_selection.record().geometry()
    );
    assert!(current.progress().visited().is_empty());
    assert_eq!(current.progress().usage().motions, 1);
    assert_cold_context(&task_b, &changed, &repository, &source, &original_world);
    let fresh_version = task_b.session.state();
    task_b
        .session
        .send(&format!("invoke {:032x} {fresh_version}", 4));
    assert_recovery(&mut task_b);
    assert_complete_recovery_context(&mut task_b, memory_charge);
    // Complete command-producer replay requires observed EOF. Stop acknowledgement
    // alone deliberately does not prove that a still-open input producer ended.
    task_b.session.close();
    assert_eq!(
        super::super::command_close(&task_b)
            .ingress_end()
            .expect("actual EOF")
            .reason(),
        kinetra_protocol::TaskCommandIngressEndReason::Eof
    );
    assert_original_recovery_replay(&task_b, &root);
    assert!(repository.snapshot().records().contains(record));
    println!(
        "context_world_frames actual_workers=2 independent_original_world=true current_scene_changed=true historical_body_unchanged=true original_query_retained=true foreign_frame_not_compared=true fresh_selection_recovery=true original_context_cold_reopened=true complete_two_receipt_context=true original_charge_retained=true owner_alive=true original_recovery_replayed=true provider=none"
    );
}

fn assert_cold_context(
    task_b: &Recorded,
    changed: &ContextQueryArchive,
    repository: &SharedMemory,
    source: &kinetra_core::MemorySourceReference,
    original_world: &[u8],
) {
    let cold = ContextQueryArchive::read_from(
        &mut std::fs::File::open(super::original_context_path(task_b, changed))
            .expect("original recorded Context"),
    )
    .expect("complete original cold Context");
    assert_eq!(&cold, changed);
    assert_eq!(
        std::fs::read(warehouse_path(repository, source, "world"))
            .expect("unchanged original source"),
        original_world
    );
}

fn task_a_frame(bytes: &[u8]) -> kinetra_core::FrameId {
    let archive = kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::decode(bytes)
        .expect("original source frame");
    archive
        .execution()
        .events()
        .iter()
        .find_map(|event| {
            if let kinetra_core::ExecutionEventPayload::WorldIntentProposed { proposal } =
                event.payload()
            {
                Some(proposal.intent().selection().record().geometry().frame())
            } else {
                None
            }
        })
        .expect("recorded original World frame")
}

fn assert_recovery(task_b: &mut Recorded) {
    let recovered: serde_json::Value =
        serde_json::from_str(&task_b.session.read()).expect("actual new selection outcome");
    assert_eq!(recovered["verified"], true);
    assert_eq!(recovered["feedback"]["stationary"], true);
    assert_eq!(recovered["feedback"]["task_completed"], false);
}

fn assert_complete_recovery_context(task_b: &mut Recorded, memory_charge: u16) {
    let archive = context(task_b);
    let ContextQueryOutcome::Response(response) = archive.outcome() else {
        panic!("complete compact recovery Context");
    };
    assert_eq!(response.ordinal(), memory_charge + 7);
    assert_eq!(response.archive().encode().expect("complete archive")[8], 2);
    let complete = response.archive().recorded_packet();
    assert_eq!(complete.receipts().len(), 2);
    assert_ne!(
        complete.receipts()[0].outcome(),
        kinetra_core::ContextReceiptOutcome::Success
    );
    assert_eq!(
        complete.receipts()[1].outcome(),
        kinetra_core::ContextReceiptOutcome::Success
    );
    assert_eq!(complete.progress().usage().memory_queries, memory_charge);
    let cold = ContextQueryArchive::read_from(
        &mut std::fs::File::open(super::original_context_path(task_b, &archive))
            .expect("original complete compact Context"),
    )
    .expect("complete recorded response");
    assert_eq!(cold, archive);
    task_b.session.send("progress");
    let progress = task_b.session.read();
    assert!(progress.contains("\"steps\":2"));
    assert!(progress.contains("\"task_completed\":false"));
}

fn assert_original_recovery_replay(recording: &Recorded, root: &std::path::Path) {
    let output = Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
        .args(["--brain-sim-replay"])
        .arg(root)
        .arg(&recording.directory)
        .env_remove("OPENAI_API_KEY")
        .env_remove("DEEPSEEK_API_KEY")
        .output()
        .expect("actual independent physical replay");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = String::from_utf8(output.stdout).expect("public replay report");
    assert!(report.contains("physical_children=2"));
    assert!(report.contains("task_goal_verified=false"));
    assert!(report.contains("new_execution=unavailable"));
}

fn independent_root(task_b: &Recorded) -> std::path::PathBuf {
    let root = task_b.directory.join("independent-root.pb");
    std::fs::write(
        &root,
        task_b
            .prefix(0)
            .origin()
            .encode()
            .expect("independent root"),
    )
    .expect("retain root before scene change");
    root
}
