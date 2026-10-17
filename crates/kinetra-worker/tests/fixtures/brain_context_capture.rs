//! Actual host-clock Worker Context records; no live provider or hardware claim.
use super::{Recorded, Session};
use kinetra_core::{
    ContextMemoryHealth, ContextRobotState, ContextTemporalStatus, RobotId, WorldEntityId,
};
use kinetra_protocol::{ContextQueryArchive, ContextQueryOutcome, TaskSessionCloseRecord};
use std::{
    fs::File,
    time::{SystemTime, UNIX_EPOCH},
};
fn recorded(context: bool) -> Recorded {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "kinetra-context-{}-{:?}-{nonce}",
        std::process::id(),
        std::thread::current().id()
    ));
    let mut session = Session::with_context_scope(Some(&directory), false, context);
    session.send("record");
    assert!(session.read().contains("recording_ready"));
    Recorded { directory, session }
}
fn query(session: &mut Session) -> ContextQueryArchive {
    session.send("context");
    let body: serde_json::Value = serde_json::from_str(&session.read()).expect("complete response");
    assert_eq!(body["execution_authority"], false);
    assert_eq!(body["historical_record"], true);
    let hex = body["context_query_archive_hex"]
        .as_str()
        .expect("complete record");
    let bytes = hex
        .as_bytes()
        .chunks_exact(2)
        .map(|v| u8::from_str_radix(std::str::from_utf8(v).expect("hex"), 16).expect("hex byte"))
        .collect::<Vec<_>>();
    ContextQueryArchive::read_from(&mut bytes.as_slice()).expect("strict complete canonical record")
}
#[test]
fn actual_worker_context_cold_record_preserves_query_scope_progress_and_verified_sources() {
    let mut r = recorded(true);
    let root = r.prefix(0).origin().clone();
    let version = r.session.state();
    let first = query(&mut r.session);
    let ContextQueryOutcome::Response(first_response) = first.outcome() else {
        panic!("response")
    };
    let first_packet = first_response.archive().recorded_packet();
    assert_eq!(first_packet.original(), root.declaration());
    assert_eq!(
        first_packet.scope().robot(),
        RobotId::new(77).expect("robot")
    );
    assert_eq!(first_packet.progress().usage().queries, 2);
    assert_eq!(
        first_packet.robot_temporal(),
        Some(ContextTemporalStatus::Current)
    );
    let Some(ContextRobotState::Motion(feedback)) = first_packet.robot() else {
        panic!("feedback")
    };
    assert!(feedback.state().velocity().is_stationary());
    let cold = ContextQueryArchive::read_from(
        &mut File::open(r.directory.join("context-query-2.pb")).expect("cold query"),
    )
    .expect("cold strict record");
    assert_eq!(cold, first);
    r.session.send(&format!("invoke {:032x} {version}", 4));
    assert!(r.session.read().contains("\"verified\":true"));
    let after = query(&mut r.session);
    let ContextQueryOutcome::Response(response) = after.outcome() else {
        panic!("after actual motion: {:?}", after.outcome())
    };
    let packet = response.archive().recorded_packet();
    assert_eq!(packet.progress().visited(), &[WorldEntityId::from_u128(4)]);
    assert_eq!(packet.progress().usage().motions, 1);
    assert_eq!(packet.progress().usage().queries, 3);
    assert_eq!(packet.omissions().receipt_sources_missing, 0);
    assert_eq!(packet.memory().health(), ContextMemoryHealth::NotRequested);
    assert_eq!(packet.receipts().len(), 1);
    assert_eq!(
        packet.receipts()[0].outcome(),
        kinetra_core::ContextReceiptOutcome::Success
    );
    let (_, independently_read_digest) =
        kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::read_from_with_digest(
            &mut File::open(r.directory.join("step-0.pb")).expect("independent source"),
        )
        .expect("complete original World source");
    assert_eq!(
        packet.receipts()[0].source().digest(),
        independently_read_digest
    );
    assert_eq!(packet.original(), root.declaration());
    let cold = ContextQueryArchive::read_from(
        &mut File::open(r.directory.join("context-query-4.pb")).expect("cold query"),
    )
    .expect("strict query");
    assert_eq!(cold, after);
    r.session.send("stop");
    let stopped = r.session.read();
    assert!(stopped.contains("\"stationary\":true"));
    assert!(stopped.contains("\"stopped\":true"));
    r.session.close();
    let close = TaskSessionCloseRecord::read_from(
        &mut File::open(r.directory.join("session-close.pb")).expect("close"),
        &root,
    )
    .expect("original close");
    assert_eq!(close.child_count(), 1);
    println!(
        "context_capture_live actual_worker=true original_scope=true actual_child=true query_records_cold_reopened=2 receipt_sources_verified=1 receipt_sources_missing=0 provider=none"
    );
}
#[test]
fn context_storage_collision_closes_original_task_without_overwriting_or_motion() {
    let mut r = recorded(true);
    let root = r.prefix(0).origin().clone();
    r.session.state();
    let independent_root = r.directory.join("independent-root.pb");
    std::fs::write(
        &independent_root,
        root.encode().expect("independent original root"),
    )
    .expect("retain root");
    let path = r.directory.join("context-query-2.pb");
    std::fs::write(&path, b"original collision").expect("fault stimulus");
    r.session.send("context");
    r.session.close_with_status(false);
    assert_eq!(
        std::fs::read(&path).expect("unchanged collision"),
        b"original collision"
    );
    let close = TaskSessionCloseRecord::read_from(
        &mut File::open(r.directory.join("session-close.pb")).expect("close"),
        &root,
    )
    .expect("original close");
    assert_eq!(close.child_count(), 0);
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
        .arg("--brain-sim-replay")
        .arg(&independent_root)
        .arg(&r.directory)
        .output()
        .expect("independent actual replay");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = String::from_utf8(output.stdout).expect("replay");
    assert!(report.contains("task_goal_verified=false"));
    assert!(report.contains("Stopped"), "{report}");
    println!(
        "context_capture_fault actual_worker=true fault=exclusive_collision original_task_unchanged=true stop_replayed=true physical_children=0 provider=none"
    );
}
#[test]
fn context_without_operator_robot_scope_is_rejected_and_original_task_stops() {
    let mut r = recorded(false);
    let root = r.prefix(0).origin().clone();
    r.session.state();
    r.session.send("context");
    r.session.close_with_status(false);
    let close = TaskSessionCloseRecord::read_from(
        &mut File::open(r.directory.join("session-close.pb")).expect("close"),
        &root,
    )
    .expect("original close");
    assert_eq!(close.child_count(), 0);
    assert!(!r.directory.join("context-query-2.pb").exists());
}

#[test]
fn query_during_actual_motion_uses_original_controlled_stop_without_capture_io() {
    let mut r = recorded(true);
    let root = r.prefix(0).origin().clone();
    let version = r.session.state();
    r.session.send(&format!("invoke {:032x} {version}", 4));
    r.session.send("context");
    let result = r.session.read();
    assert!(result.contains("\"verified\":false"));
    assert!(result.contains("\"stationary\":true"));
    assert!(result.contains("\"stopped\":true"));
    r.session.close_with_status(false);
    let close = TaskSessionCloseRecord::read_from(
        &mut File::open(r.directory.join("session-close.pb")).expect("close"),
        &root,
    )
    .expect("original close");
    assert_eq!(close.child_count(), 1);
    assert!(!r.directory.join("context-query-3.pb").exists());
    println!(
        "context_capture_control actual_worker=true rejected_during_motion=true actual_stop=true stationary=true capture_io=false provider=none"
    );
}
#[test]
fn context_local_delivery_failure_records_original_failure_then_stops_task() {
    use std::io::BufReader;
    use std::process::{Command, Stdio};
    let mut r = recorded(true);
    let root = r.prefix(0).origin().clone();
    let independent_root = r.directory.join("independent-root.pb");
    std::fs::write(&independent_root, root.encode().expect("root"))
        .expect("retain independent root");
    r.session.state();
    let mut dummy = Command::new("true")
        .stdout(Stdio::piped())
        .spawn()
        .expect("closed pipe fixture");
    let replacement = BufReader::new(dummy.stdout.take().expect("pipe"));
    dummy.wait().expect("fixture reaped");
    drop(std::mem::replace(&mut r.session.reader, replacement));
    r.session.send("context");
    r.session.close_with_status(false);
    let archive = ContextQueryArchive::read_from(
        &mut File::open(r.directory.join("context-query-2.pb")).expect("original query"),
    )
    .expect("cold complete historical query");
    assert!(matches!(
        archive.outcome(),
        ContextQueryOutcome::Response(_)
    ));
    let close = TaskSessionCloseRecord::read_from(
        &mut File::open(r.directory.join("session-close.pb")).expect("close"),
        &root,
    )
    .expect("original close");
    assert_eq!(close.child_count(), 0);
    let records = super::command_records(&r);
    assert_eq!(
        records
            .iter()
            .filter(|r| matches!(
                r.event(),
                kinetra_protocol::TaskCommandEvent::LocalWriteFailed
            ))
            .count(),
        1
    );
    let output = Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
        .arg("--brain-sim-replay")
        .arg(&independent_root)
        .arg(&r.directory)
        .output()
        .expect("independent replay");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = String::from_utf8(output.stdout).expect("report");
    assert!(report.contains("task_phase=Stopped"));
    assert!(report.contains("task_goal_verified=false"));
    println!(
        "context_capture_delivery actual_worker=true failure=local_pipe original_query_cold_reopened=true actual_failed_write=1 stop_replayed=true provider=none"
    );
}
fn response_packet(archive: &ContextQueryArchive) -> &kinetra_core::ContextPacket {
    let ContextQueryOutcome::Response(response) = archive.outcome() else {
        panic!("bounded context response: {:?}", archive.outcome())
    };
    response.archive().recorded_packet()
}
#[test]
fn each_actual_context_query_recaptures_deleted_corrupt_and_restored_world_sources() {
    use std::os::unix::fs::PermissionsExt;
    let mut r = recorded(true);
    let root = r.prefix(0).origin().clone();
    let version = r.session.state();
    r.session.send(&format!("invoke {:032x} {version}", 4));
    assert!(r.session.read().contains("\"verified\":true"));
    let original = query(&mut r.session);
    let reference = response_packet(&original).receipts()[0];
    let path = r.directory.join("step-0.pb");
    let bytes = std::fs::read(&path).expect("independent original source bytes");
    std::fs::remove_file(&path).expect("current source deletion stimulus");
    let missing = query(&mut r.session);
    let packet = response_packet(&missing);
    assert!(packet.receipts().is_empty());
    assert_eq!(packet.omissions().receipt_sources_missing, 1);
    assert_eq!(packet.omissions().receipt_sources_corrupt, 0);
    assert_eq!(packet.progress().visited(), &[WorldEntityId::from_u128(4)]);
    assert_eq!(packet.original(), root.declaration());
    let mut corrupt = bytes.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 1;
    std::fs::write(&path, &corrupt).expect("corruption stimulus");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
        .expect("private source");
    let invalid = query(&mut r.session);
    let packet = response_packet(&invalid);
    assert!(packet.receipts().is_empty());
    assert_eq!(packet.omissions().receipt_sources_corrupt, 1);
    assert_eq!(packet.omissions().receipt_sources_missing, 0);
    std::fs::write(&path, &bytes).expect("exact original restoration stimulus");
    let restored = query(&mut r.session);
    let packet = response_packet(&restored);
    assert_eq!(packet.receipts(), &[reference]);
    assert_eq!(packet.progress().usage().queries, 5);
    assert_eq!(packet.progress().usage().motions, 1);
    assert_eq!(packet.original(), root.declaration());
    r.session.send("stop");
    assert!(r.session.read().contains("\"stationary\":true"));
    r.session.close();
    println!(
        "context_receipt_current actual_worker=true actual_child=true deleted=missing corrupt=excluded restored=original query_charge=5 original_task_unchanged=true provider=none"
    );
}
#[test]
fn structurally_valid_foreign_world_episode_cannot_replace_original_receipt_source() {
    let mut original = recorded(true);
    let mut foreign = recorded(true);
    for r in [&mut original, &mut foreign] {
        let version = r.session.state();
        r.session.send(&format!("invoke {:032x} {version}", 4));
        assert!(r.session.read().contains("\"verified\":true"));
    }
    let source = query(&mut original.session);
    let reference = response_packet(&source).receipts()[0];
    let bytes =
        std::fs::read(foreign.directory.join("step-0.pb")).expect("actual foreign valid child");
    assert!(
        kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::decode_with_digest(&bytes).is_ok()
    );
    std::fs::write(original.directory.join("step-0.pb"), &bytes)
        .expect("foreign source replacement stimulus");
    let changed = query(&mut original.session);
    let packet = response_packet(&changed);
    assert!(packet.receipts().is_empty());
    assert_eq!(packet.omissions().receipt_sources_corrupt, 1);
    assert_eq!(packet.progress().visited(), &[WorldEntityId::from_u128(4)]);
    assert_eq!(packet.original().identity(), reference.source().task());
    for (r, success) in [(&mut original, false), (&mut foreign, true)] {
        r.session.send("stop");
        assert!(r.session.read().contains("\"stationary\":true"));
        // Foreign physical bytes cannot be accepted as the original session closure.
        r.session.close_with_status(success);
    }
    println!(
        "context_receipt_foreign actual_worker=true actual_children=2 independently_valid=true foreign_source=excluded original_progress_preserved=true foreign_close=refused provider=none"
    );
}
