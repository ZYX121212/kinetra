//! A real parked IO worker proves expiry, retained credit and stop ordering.
use super::*;
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};
fn held() -> (
    LearningOwner,
    super::super::memory::Reader,
    Reader,
    mpsc::Receiver<()>,
    mpsc::SyncSender<()>,
) {
    let owner = LearningOwner::new().expect("owner");
    let memory = super::super::memory::Reader::bind(None, &owner).expect("disabled history");
    let (started_tx, started) = mpsc::sync_channel(1);
    let (release, release_rx) = mpsc::sync_channel(1);
    let service = Service::spawn_with_scan(move |job| {
        started_tx.send(()).expect("notify original job");
        release_rx.recv().expect("explicit test release");
        job.catalog.scan(job.until)
    })
    .expect("ordinary held IO");
    (
        owner,
        memory,
        Reader {
            service,
            pending: None,
            capture: None,
            evidence: None,
        },
        started,
        release,
    )
}
fn drain(reader: &mut Reader, owner: &mut LearningOwner) {
    let until = Instant::now() + Duration::from_secs(2);
    while reader.service.busy {
        assert!(Instant::now() < until, "actual job completion");
        reader.poll(owner).expect("drain retired job");
        thread::yield_now();
    }
}
#[test]
fn learning_context_parked_expiry_keeps_original_charge_and_credit_until_actual_completion() {
    let (mut owner, memory, mut reader, started, release) = held();
    assert!(
        reader
            .begin(&mut owner, &memory)
            .expect("admitted")
            .is_none()
    );
    started
        .recv_timeout(Duration::from_secs(2))
        .expect("confirmed live source job");
    owner.at = reader.pending.as_ref().expect("original query").until;
    let expired = reader
        .poll(&mut owner)
        .expect("nonblocking expiry")
        .expect("receipt");
    assert_eq!(expired["health"], "Expired");
    assert_eq!(expired["query_ordinal"], 1);
    assert!(expired["context_archive_hex"].is_null());
    assert!(reader.service.busy);
    let capacity = reader
        .begin(&mut owner, &memory)
        .expect("paid refusal")
        .expect("capacity");
    assert_eq!(capacity["health"], "Capacity");
    assert_eq!(capacity["query_ordinal"], 2);
    assert_eq!(owner.budget.used(TaskWorkKind::StateQuery), 2);
    release.send(()).expect("release actual job");
    drain(&mut reader, &mut owner);
    fs::remove_dir_all(owner.archive.directory()).expect("fixture cleanup");
    println!(
        "learning_context_expiry parked_io=true original_deadline=true credit_retained=true original_queries=2 no_archive_fallback=true provider=none motions=0"
    );
}
#[test]
fn learning_context_stop_ack_never_joins_source_io_and_record_failure_is_not_clean_exit() {
    let (mut owner, mut memory, mut reader, started, release) = held();
    reader.begin(&mut owner, &memory).expect("admitted");
    started
        .recv_timeout(Duration::from_secs(2))
        .expect("parked source worker");
    let path = PathBuf::from(owner.archive.directory());
    let unavailable = path.with_extension("context-stop-unavailable");
    fs::rename(&path, &unavailable).expect("evidence path unavailable");
    let mut confirmed = false;
    let stopped = super::super::stop_all(&mut owner, &mut memory, &mut reader, |value| {
        assert_eq!(value["stationary"], true);
        assert_eq!(value["task_completed"], false);
        confirmed = true;
        Ok(())
    });
    assert!(confirmed);
    assert!(stopped.is_err());
    assert!(!reader.pending());
    assert!(reader.service.busy);
    assert_eq!(owner.budget.used(TaskWorkKind::StateQuery), 1);
    assert_eq!(owner.phase, Phase::Stopped);
    fs::rename(unavailable, &path).expect("restore original directory");
    release.send(()).expect("release only after stop returned");
    drain(&mut reader, &mut owner);
    fs::remove_dir_all(path).expect("fixture cleanup");
    println!(
        "learning_context_stop parked_io=true stop_ack_before_io_release=true evidence_unavailable_not_clean_exit=true original_query_charge=1 provider=none motions=0"
    );
}
#[test]
fn learning_context_source_pins_reject_changed_bytes_permissions_links_and_replaced_directory() {
    let owner = LearningOwner::new().expect("owner");
    let catalog = owner.archive.context_catalog();
    let directory = PathBuf::from(owner.archive.directory());
    let path = directory.join("original-task.json");
    let original = fs::read(&path).expect("original");
    assert_eq!(
        catalog
            .scan(Instant::now() + Duration::from_secs(2))
            .expect("cold source")
            .sources
            .len(),
        1
    );
    let mut changed: Value = serde_json::from_slice(&original).expect("JSON");
    changed["execution_profile"]["position_gain_per_second"] = json!(99);
    fs::write(
        &path,
        serde_json::to_vec(&changed).expect("valid replacement"),
    )
    .expect("mutation");
    assert!(
        catalog
            .scan(Instant::now() + Duration::from_secs(2))
            .is_err()
    );
    fs::write(&path, &original).expect("restore original bytes");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).expect("unsafe mode");
    assert!(
        catalog
            .scan(Instant::now() + Duration::from_secs(2))
            .is_err()
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).expect("restore private mode");
    let link = directory.join("extra-hard-link");
    fs::hard_link(&path, &link).expect("link");
    assert!(
        catalog
            .scan(Instant::now() + Duration::from_secs(2))
            .is_err()
    );
    fs::remove_file(link).expect("remove link");
    let moved = directory.with_extension("original-root");
    fs::rename(&directory, &moved).expect("original root retained");
    fs::create_dir(&directory).expect("replacement root");
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).expect("mode");
    fs::write(&path, &original).expect("identical bytes in wrong root");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).expect("mode");
    assert!(
        catalog
            .scan(Instant::now() + Duration::from_secs(2))
            .is_err()
    );
    fs::remove_dir_all(&directory).expect("remove replacement");
    fs::rename(moved, &directory).expect("restore original inode");
    assert!(
        catalog
            .scan(Instant::now() + Duration::from_secs(2))
            .is_ok()
    );
    fs::remove_dir_all(directory).expect("cleanup");
}

#[test]
fn learning_context_cannot_reset_query_quota_already_spent_by_other_task_reads() {
    let mut owner = LearningOwner::new().expect("original owner");
    for _ in 0..47 {
        owner
            .budget
            .reserve(TaskWorkKind::StateQuery, owner.at)
            .expect("original credit");
    }
    let mut memory =
        super::super::memory::Reader::bind(None, &owner).expect("explicit disabled history");
    let last = memory
        .begin(&mut owner, "history")
        .expect("last original credit")
        .expect("disabled receipt");
    assert_eq!(last["query_ordinal"], 48);
    assert_eq!(last["health"], "Disabled");
    let mut context = Reader::new().expect("ordinary source worker");
    assert!(context.begin(&mut owner, &memory).is_err());
    assert!(!context.pending());
    assert!(!context.service.busy);
    assert_eq!(owner.budget.used(TaskWorkKind::StateQuery), 48);
    assert_eq!(memory.reads(), 1);
    assert!(
        !PathBuf::from(owner.archive.directory())
            .join("context-read-49-admitted.json")
            .exists()
    );
    fs::remove_dir_all(owner.archive.directory()).expect("fixture cleanup");
}
