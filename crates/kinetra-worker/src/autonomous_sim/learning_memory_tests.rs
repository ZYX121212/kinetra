//! Deterministic parked ordinary IO; original deadline and cancellation never join it.
use super::*;
use std::sync::mpsc;
fn held(owner: &LearningOwner) -> (Reader, mpsc::Receiver<()>, mpsc::SyncSender<()>) {
    let (started_tx, started_rx) = mpsc::sync_channel(1);
    let (release_tx, release_rx) = mpsc::sync_channel(1);
    let scope = MemoryScope::new(
        owner.budget.declaration().identity().principal(),
        RobotId::new(77).expect("robot"),
    )
    .expect("scope");
    let service = MemoryLookupService::spawn_preparation_held(
        PathBuf::from(owner.archive.directory()),
        scope,
        started_tx,
        release_rx,
    )
    .expect("held ordinary service");
    (
        Reader {
            service: Some(service),
            scope: Some(scope),
            pending: None,
            retired: Vec::with_capacity(MEMORY_IO_SLOTS),
            reads: 0,
            access: None,
        },
        started_rx,
        release_tx,
    )
}
#[test]
fn learning_query_expiry_retains_io_credit_and_original_charge_until_actual_completion() {
    let mut owner = LearningOwner::new().expect("owner");
    let (mut reader, started, release) = held(&owner);
    started
        .recv_timeout(Duration::from_secs(2))
        .expect("confirmed parked thread");
    assert!(
        reader
            .begin(&mut owner, "history")
            .expect("admission")
            .is_none()
    );
    owner.at = reader.pending.as_ref().expect("original read").until;
    let response = reader
        .poll(&mut owner)
        .expect("nonblocking refusal")
        .expect("expired");
    assert_eq!(response["health"], "Expired");
    assert!(response.get("memory_archive_hex").is_none());
    assert_eq!(reader.retired.len(), 1);
    assert_eq!(owner.budget.used(TaskWorkKind::StateQuery), 1);
    assert_eq!(response["completed_at_nanos"], response["deadline_nanos"]);
    release.send(()).expect("release parked thread");
    println!(
        "learning_memory_expiry parked_io=true exact_exclusive_deadline=true retained_credit=true original_query_charge=1 no_empty_success=true provider=none motions=0"
    );
}
#[test]
fn learning_query_cancellation_never_waits_for_parked_io_or_refunds_original_query() {
    let mut owner = LearningOwner::new().expect("owner");
    let (mut reader, started, release) = held(&owner);
    started
        .recv_timeout(Duration::from_secs(2))
        .expect("parked ordinary IO");
    reader.begin(&mut owner, "history").expect("admission");
    let original_directory = PathBuf::from(owner.archive.directory());
    let unavailable_directory = original_directory.with_extension("temporarily-unavailable");
    std::fs::rename(&original_directory, &unavailable_directory)
        .expect("make evidence IO unavailable");
    let now = Instant::now();
    let cancelled = reader.cancel(&owner).expect("original query");
    let response = cancelled.receipt;
    assert!(now.elapsed() < Duration::from_millis(100));
    assert_eq!(response["health"], "Cancelled");
    assert_eq!(response["query_ordinal"], 1);
    assert!(!reader.pending());
    assert_eq!(owner.budget.used(TaskWorkKind::StateQuery), 1);
    assert!(!original_directory.exists());
    std::fs::rename(unavailable_directory, original_directory).expect("restore evidence directory");
    release.send(()).expect("release");
    println!(
        "learning_memory_cancel parked_io=true unavailable_evidence=true nonblocking=true original_query_charge=1 source_result_not_delivered=true provider=none motions=0"
    );
}

#[test]
fn learning_stop_confirmation_precedes_unavailable_cancellation_evidence_without_false_clean_exit()
{
    let mut owner = LearningOwner::new().expect("owner");
    let (mut reader, started, release) = held(&owner);
    started
        .recv_timeout(Duration::from_secs(2))
        .expect("parked IO");
    reader.begin(&mut owner, "history").expect("admission");
    let directory = PathBuf::from(owner.archive.directory());
    let unavailable = directory.with_extension("stop-evidence-unavailable");
    std::fs::rename(&directory, &unavailable).expect("evidence unavailable");
    let mut confirmed = false;
    let result = super::super::stop_session(&mut owner, &mut reader, |receipt| {
        assert_eq!(receipt["stopped"], true);
        assert_eq!(receipt["stationary"], true);
        assert_eq!(receipt["task_completed"], false);
        confirmed = true;
        Ok(())
    });
    assert!(confirmed);
    assert!(result.is_err());
    assert_eq!(owner.phase, Phase::Stopped);
    assert!(!reader.pending());
    assert_eq!(owner.budget.used(TaskWorkKind::StateQuery), 1);
    std::fs::rename(unavailable, directory).expect("restore");
    release.send(()).expect("release");
    println!(
        "learning_memory_stop_ack parked_io=true evidence_unavailable=true stop_confirmed_before_evidence=true failed_evidence_not_clean_exit=true original_charge=true provider=none motions=0"
    );
}
