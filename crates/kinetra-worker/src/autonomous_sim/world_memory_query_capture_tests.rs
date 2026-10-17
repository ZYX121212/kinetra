//! Deterministic actual publication races after candidate replay, before final recapture.
use super::super::tests::Fixture;
use super::*;
use kinetra_platform::process::MemoryArchiveStore;
use std::os::unix::fs::PermissionsExt;
fn publish(fixture: &Fixture) -> kinetra_core::MemorySnapshot {
    let mut store =
        MemoryArchiveStore::open(&fixture.directory, fixture.scope).expect("actual sole writer");
    let current = store.load().expect("current snapshot");
    let mut index = kinetra_runtime::MemoryIndex::from_snapshot(&current);
    index
        .insert(fixture.record.clone())
        .expect("original source-linked experience");
    let snapshot = index.snapshot().expect("complete snapshot");
    store
        .publish(current.generation(), &snapshot)
        .expect("actual atomic publication");
    snapshot
}
fn pinned(fixture: &Fixture) -> QueryCache {
    let captured =
        CapturedSource::capture(&fixture.directory, fixture.scope, &fixture.reference, None)
            .expect("independent original replay preparation");
    let mut cache = QueryCache::new();
    cache.entries.push((fixture.reference, Arc::new(captured)));
    cache
}
fn query(fixture: &Fixture) -> MemoryQuery {
    MemoryQuery::new(
        fixture.scope,
        fixture.reference.task(),
        "World",
        fixture.record.conditions(),
        Some(fixture.record.retention().anchor()),
    )
    .expect("original bounded query")
}
#[test]
fn current_snapshot_publication_during_source_scan_is_unavailable_not_old_healthy_hits() {
    let fixture = Fixture::new();
    let snapshot = publish(&fixture);
    let mut cache = pinned(&fixture);
    let mut writer = MemoryArchiveStore::open(&fixture.directory, fixture.scope)
        .expect("independent actual writer");
    let result = read_with_recheck(
        &fixture.directory,
        &query(&fixture),
        Instant::now() + std::time::Duration::from_millis(100),
        &mut cache,
        || {
            let mut index = kinetra_runtime::MemoryIndex::from_snapshot(&snapshot);
            index
                .remove(
                    fixture.record.id(),
                    fixture.record.revision(),
                    fixture.record.created_at(),
                )
                .expect("trusted current deletion");
            writer
                .publish(
                    snapshot.generation(),
                    &index.snapshot().expect("complete tombstone"),
                )
                .expect("actual competing publication");
        },
    );
    assert!(matches!(result, Err(LookupError::Association)));
    drop(writer);
}
#[test]
fn current_source_deletion_after_fact_capture_is_rechecked_before_historical_delivery() {
    let fixture = Fixture::new();
    publish(&fixture);
    let mut cache = pinned(&fixture);
    let captured = read_with_recheck(
        &fixture.directory,
        &query(&fixture),
        Instant::now() + std::time::Duration::from_millis(100),
        &mut cache,
        || {
            std::fs::remove_file(fixture.path("world")).expect("actual source removal after scan");
        },
    )
    .expect("loaded index with explicit source degradation");
    let index = kinetra_runtime::MemoryIndex::from_snapshot(&captured.snapshot);
    let result = index
        .query(&query(&fixture), &captured)
        .expect("non-IO final historical filtering");
    assert!(result.hits().is_empty());
    assert_eq!(result.exclusions().source_missing, 1);
    assert!(
        captured
            .world_selection(&fixture.reference, &fixture.record)
            .is_none()
    );
}

#[test]
fn startup_preparation_replays_sources_but_every_query_rechecks_current_files() {
    let fixture = Fixture::new();
    publish(&fixture);
    let mut cache = QueryCache::new();
    let stop = std::sync::atomic::AtomicBool::new(false);
    cache
        .prepare(&fixture.directory, fixture.scope, &stop)
        .expect("ordinary actual source preparation");
    assert_eq!(cache.entries.len(), 1);
    let current_query = query(&fixture);
    let evaluate = |cache: &mut QueryCache| {
        let capture = read(
            &fixture.directory,
            &current_query,
            Instant::now() + std::time::Duration::from_millis(100),
            cache,
        )
        .expect("original query current files");
        let index = kinetra_runtime::MemoryIndex::from_snapshot(&capture.snapshot);
        let result = index
            .query(&current_query, &capture)
            .expect("historical filtering");
        (
            result.hits().len(),
            result.exclusions().source_missing,
            result.exclusions().source_corrupt,
        )
    };
    assert_eq!(evaluate(&mut cache).0, 1);
    for kind in ["binding", "origin", "world"] {
        let path = fixture.path(kind);
        let bytes = std::fs::read(&path).expect("original file");
        std::fs::remove_file(&path).expect("actual current deletion");
        let result = evaluate(&mut cache);
        assert_eq!(result.0, 0);
        assert_eq!(result.1, 1);
        std::fs::write(&path, &bytes).expect("restore original bytes");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
            .expect("private original restore");
        assert_eq!(evaluate(&mut cache).0, 1);
        std::fs::write(&path, b"changed source after preparation").expect("actual corruption");
        let result = evaluate(&mut cache);
        assert_eq!(result.0, 0);
        assert_eq!(result.2, 1);
        std::fs::write(&path, &bytes).expect("restore original source");
    }
    println!(
        "memory_source_preparation actual_sim=true independent_source_replay=true current_binding_origin_world_rechecked=true corruption_excluded=true historical_only=true query_deadline_unchanged=true provider=none"
    );
}
#[test]
fn startup_preparation_cannot_reintroduce_deleted_records_or_deliver_stopped_work() {
    let fixture = Fixture::new();
    let snapshot = publish(&fixture);
    let mut cache = QueryCache::new();
    cache
        .prepare(
            &fixture.directory,
            fixture.scope,
            &std::sync::atomic::AtomicBool::new(false),
        )
        .expect("original preparation");
    let mut stopped = QueryCache::new();
    stopped
        .prepare(
            &fixture.directory,
            fixture.scope,
            &std::sync::atomic::AtomicBool::new(true),
        )
        .expect("stopped bounded preparation");
    assert!(stopped.entries.is_empty());
    let mut store =
        MemoryArchiveStore::open(&fixture.directory, fixture.scope).expect("sole writer");
    let mut index = kinetra_runtime::MemoryIndex::from_snapshot(&snapshot);
    index
        .remove(
            fixture.record.id(),
            fixture.record.revision(),
            fixture.record.created_at(),
        )
        .expect("actual deletion");
    store
        .publish(snapshot.generation(), &index.snapshot().expect("tombstone"))
        .expect("current publication");
    let current = read(
        &fixture.directory,
        &query(&fixture),
        Instant::now() + std::time::Duration::from_millis(100),
        &mut cache,
    )
    .expect("current query");
    assert!(current.snapshot.records().is_empty());
    println!(
        "memory_source_preparation_current actual_sim=true current_tombstone_preserved=true stopped_preparation_no_source=true original_query_not_fabricated=true provider=none"
    );
}
fn prepared(service: &mut super::super::service::Service) {
    let deadline = Instant::now() + std::time::Duration::from_secs(5);
    while service
        .preparation_pending()
        .expect("nonblocking preparation poll")
    {
        assert!(
            Instant::now() < deadline,
            "actual source preparation finished"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}
#[test]
fn ordinary_preparation_shares_eight_credits_and_never_publishes_a_query_snapshot() {
    use super::super::service::{Poll, Service, Value};
    let fixture = Fixture::new();
    publish(&fixture);
    let (started, arrival) = std::sync::mpsc::sync_channel(1);
    let (release, gate) = std::sync::mpsc::sync_channel(1);
    let mut service =
        Service::spawn_preparation_held(fixture.directory.clone(), fixture.scope, started, gate)
            .expect("actual ordinary service");
    arrival
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("preparation entered actual thread");
    assert_eq!(service.outstanding(), 1);
    let ids = (0..7)
        .map(|_| {
            service
                .submit(&fixture.reference, None)
                .expect("remaining original credits")
        })
        .collect::<Vec<_>>();
    assert_eq!(service.outstanding(), 8);
    assert!(matches!(
        service.submit(&fixture.reference, None),
        Err(super::super::service::ServiceError::Capacity)
    ));
    release.send(()).expect("release original work");
    prepared(&mut service);
    for id in ids {
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        loop {
            match service.poll(&id).expect("actual source reply") {
                Poll::Complete(result) => {
                    assert!(matches!(*result, Ok(Value::Source(_))));
                    break;
                }
                Poll::Pending => {
                    assert!(Instant::now() < deadline);
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                Poll::Expired => panic!("independent cold source has no query lease"),
            }
        }
    }
    assert_eq!(service.outstanding(), 0);
    service.close();
    println!(
        "memory_source_preparation_credits actual_thread=true preparation_credit=1 total_credits=8 ninth_refused=true no_query_snapshot=true provider=none"
    );
}
#[test]
fn original_query_expires_behind_held_preparation_and_close_never_waits_for_it() {
    use super::super::service::{Poll, Service};
    let fixture = Fixture::new();
    publish(&fixture);
    let (started, arrival) = std::sync::mpsc::sync_channel(1);
    let (release, gate) = std::sync::mpsc::sync_channel(1);
    let mut service =
        Service::spawn_preparation_held(fixture.directory.clone(), fixture.scope, started, gate)
            .expect("ordinary service");
    arrival
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("actual held preparation");
    let mut owner = crate::autonomous_sim::tests::owner();
    let original = owner.task.declaration().identity();
    let facade =
        kinetra_agent::AgentMemoryQueries::new(fixture.scope, owner.task.declaration().clone())
            .expect("original facade");
    let at = crate::autonomous_sim::tests::at(0);
    let read = facade
        .begin(&mut owner.task, "World", fixture.record.conditions(), at)
        .expect("original charged query");
    let budget = kinetra_platform::process::MemoryIoBudget::within_query(
        original,
        at,
        read.deadline(),
        read.wall_deadline(),
    )
    .expect("original inherited deadline");
    let query = MemoryQuery::new(
        fixture.scope,
        original,
        "World",
        fixture.record.conditions(),
        Some(fixture.record.retention().anchor()),
    )
    .expect("original current task query");
    let id = service
        .submit_query(query, budget)
        .expect("same original query lease");
    std::thread::sleep(std::time::Duration::from_millis(110));
    assert!(matches!(service.poll(&id), Ok(Poll::Expired)));
    assert_eq!(service.outstanding(), 2);
    assert!(
        facade
            .finish(
                read,
                &owner.task,
                kinetra_agent::AgentMemoryView::Unavailable(
                    kinetra_agent::AgentMemoryUnavailable::Source
                ),
                at
            )
            .is_err()
    );
    assert_eq!(owner.task.memory_queries_used(), 1);

    service.close();
    assert!(!service.try_join().expect("never joins active work"));
    release.send(()).expect("release same original thread");
    let deadline = Instant::now() + std::time::Duration::from_secs(5);
    while !service.try_join().expect("same worker termination") {
        assert!(Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(service.poll(&id).is_err());
    println!(
        "memory_source_preparation_deadline actual_thread=true original_deadline=expired query_charge=1 no_renewal=true close_nonblocking=true same_worker_reaped=true snapshot_not_delivered=true provider=none"
    );
}
