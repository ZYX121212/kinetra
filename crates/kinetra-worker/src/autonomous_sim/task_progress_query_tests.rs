//! Complete actual Sim source files on the production ordinary recapture path; provider=none.
use super::*;
use crate::autonomous_sim::replay_tests::task_progress_archives::{
    QuerySourceFixture, query_source_fixture,
};
use kinetra_core::*;
use kinetra_platform::process::MemoryArchiveStore;
use kinetra_protocol::{
    EpisodeArchive, TaskOriginArchive, TaskProgressArchive, TaskTransitionArchive,
    WorldEpisodeArchive, WorldSourceArchive,
};
use std::{
    fs::{self, OpenOptions},
    io::Write as _,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::PathBuf,
    time::Duration,
};
struct Fixture {
    directory: PathBuf,
    data: QuerySourceFixture,
}
impl Fixture {
    fn new() -> Self {
        let data = query_source_fixture();
        let directory = std::env::temp_dir().join(format!(
            "kinetra-progress-query-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("civil clock")
                .as_nanos()
        ));
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&directory)
            .expect("private fixture");
        let directory = directory.canonicalize().expect("canonical fixture");
        let fixture = Self { directory, data };
        fixture.write_source(&fixture.data.first.sources()[0], &fixture.data.first_bytes);
        fixture.write_source(
            &fixture.data.current.sources()[1],
            &fixture.data.current_bytes,
        );
        fixture.publish(&fixture.data.current);
        fixture
    }
    fn path(&self, reference: &MemorySourceReference) -> PathBuf {
        use std::fmt::Write;
        let mut stem = String::with_capacity(64);
        for byte in reference.digest() {
            write!(&mut stem, "{byte:02x}").expect("string formatting");
        }
        self.directory.join(format!("source-{stem}.task.pb"))
    }
    fn write_source(&self, reference: &MemorySourceReference, bytes: &[u8]) {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(self.path(reference))
            .expect("exclusive source");
        file.write_all(bytes).expect("complete source");
        file.sync_all().expect("source sync");
    }
    fn publish(&self, current: &MemoryRecord) {
        let mut index = kinetra_runtime::MemoryIndex::new(self.data.first.scope());
        index.insert(self.data.first.clone()).expect("first");
        index
            .correct(self.data.first.revision(), current.clone())
            .expect("current");
        MemoryArchiveStore::create(&self.directory, &index.snapshot().expect("snapshot"))
            .expect("actual sole writer");
    }
    fn query(&self) -> MemoryQuery {
        MemoryQuery::new(
            self.data.first.scope(),
            self.data.root.declaration().identity(),
            "task-progress-v1",
            None,
            Some(self.data.first.retention().anchor()),
        )
        .expect("same task")
    }
    fn prepared(&self) -> QueryCache {
        let mut cache = QueryCache::new();
        cache
            .prepare(
                &self.directory,
                self.data.first.scope(),
                &std::sync::atomic::AtomicBool::new(false),
            )
            .expect("independent ordinary preparation");
        cache
    }
    fn evaluate(&self, cache: &mut QueryCache) -> (usize, usize, usize) {
        let captured = read(
            &self.directory,
            &self.query(),
            Instant::now() + Duration::from_millis(100),
            cache,
        )
        .expect("unchanged original query deadline");
        let index = kinetra_runtime::MemoryIndex::from_snapshot(&captured.snapshot);
        let result = index
            .query(&self.query(), &captured)
            .expect("non IO final view");
        if let Some(record) = result.hits().first() {
            assert_eq!(**record, self.data.current);
        }
        (
            result.hits().len(),
            result.exclusions().source_missing,
            result.exclusions().source_corrupt,
        )
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}
#[test]
fn task_progress_query_joins_independent_current_sources_and_rechecks_each_missing_corrupt_restored_file()
 {
    let fixture = Fixture::new();
    let mut cache = fixture.prepared();
    assert_eq!(fixture.evaluate(&mut cache), (1, 0, 0));
    for (reference, bytes) in [
        (
            &fixture.data.current.sources()[0],
            &fixture.data.first_bytes,
        ),
        (
            &fixture.data.current.sources()[1],
            &fixture.data.current_bytes,
        ),
    ] {
        let path = fixture.path(reference);
        fs::remove_file(&path).expect("actual deletion");
        assert_eq!(fixture.evaluate(&mut cache), (0, 1, 0));
        fixture.write_source(reference, bytes);
        assert_eq!(fixture.evaluate(&mut cache), (1, 0, 0));
        fs::write(&path, b"changed current source").expect("actual source change");
        assert_eq!(fixture.evaluate(&mut cache), (0, 0, 1));
        fs::write(&path, bytes).expect("original bytes restored");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).expect("private original");
        assert_eq!(fixture.evaluate(&mut cache), (1, 0, 0));
    }
    println!(
        "task_progress_query actual_sim=true production_recapture=true first_current_joined=true exact_latest_revision=true both_current_files_rechecked=true deleted=missing corrupt=excluded restored=original original_deadline_ms=100 provider=none"
    );
}
#[test]
fn task_progress_query_post_scan_anchor_loss_and_foreign_task_do_not_deliver_old_healthy_progress()
{
    let fixture = Fixture::new();
    let mut cache = fixture.prepared();
    let original = fixture.data.current.clone();
    let capture = read_with_recheck(
        &fixture.directory,
        &fixture.query(),
        Instant::now() + Duration::from_millis(100),
        &mut cache,
        || {
            fs::remove_file(fixture.path(&original.sources()[0])).expect("actual publication race");
        },
    )
    .expect("explicit missing source view");
    let index = kinetra_runtime::MemoryIndex::from_snapshot(&capture.snapshot);
    let result = index
        .query(&fixture.query(), &capture)
        .expect("final current source gate");
    assert!(result.hits().is_empty());
    assert_eq!(result.exclusions().source_missing, 1);
    fs::remove_file(fixture.path(&original.sources()[1])).expect("current source also gone");
    let task = fixture.data.root.declaration().identity();
    let foreign = TaskIdentity::new(
        TaskId::from_u128(2),
        task.session(),
        task.principal(),
        task.declared_at(),
        task.deadline(),
    )
    .expect("foreign task");
    let query = MemoryQuery::new(
        original.scope(),
        foreign,
        "task-progress-v1",
        None,
        Some(original.retention().anchor()),
    )
    .expect("foreign task query");
    let mut cold = QueryCache::new();
    let captured = read(
        &fixture.directory,
        &query,
        Instant::now() + Duration::from_millis(100),
        &mut cold,
    )
    .expect("bounded isolation");
    let index = kinetra_runtime::MemoryIndex::from_snapshot(&captured.snapshot);
    let result = index.query(&query, &captured).expect("isolated");
    assert!(result.hits().is_empty());
    assert_eq!(result.exclusions().task_scope, 1);
    assert_eq!(result.exclusions().source_missing, 0);
    assert!(captured.proofs.is_empty());
    println!(
        "task_progress_query_race actual_sim=true post_scan_anchor_loss=excluded foreign_task_excluded_before_source=true missing_foreign_files_not_inspected=true no_renewal=true provider=none"
    );
}

fn rebase_current(
    data: &QuerySourceFixture,
) -> (Vec<u8>, TaskOriginArchive, MemorySourceReference) {
    let archive =
        TaskProgressArchive::<4096, 256, 1>::decode(&data.current_bytes).expect("original current");
    let expected = TaskOriginArchive::new(
        RuntimeId::new(99).expect("alternate runtime"),
        data.root.generation(),
        data.root.declaration().clone(),
        data.root.home().clone(),
    )
    .expect("same task/home, different runtime");
    let children = archive
        .children()
        .map(|bytes| {
            let child = WorldEpisodeArchive::<4096, 256, 1>::decode(bytes).expect("original child");
            let physical = child.execution().events().to_vec();
            let source = child.source().events().to_vec();
            let count = physical.len() as u64;
            let source_count = source.len() as u64;
            WorldEpisodeArchive::new(
                EpisodeArchive::<4096, 1>::new(
                    expected.runtime_id(),
                    expected.generation(),
                    physical,
                    count,
                    None,
                )
                .expect("alternate runtime physical header"),
                WorldSourceArchive::<256>::new(
                    expected.runtime_id(),
                    expected.generation(),
                    source,
                    source_count,
                )
                .expect("alternate runtime source header"),
            )
            .expect("consistent alternate root")
            .encode()
            .expect("canonical child")
        })
        .collect();
    let prefix = TaskTransitionArchive::new(
        expected.clone(),
        archive.task().records().map(<[u8]>::to_vec).collect(),
        archive.task().produced_count(),
        false,
    )
    .expect("same complete Task records");
    let bytes = TaskProgressArchive::<4096, 256, 1>::new(prefix, children)
        .expect("internally consistent alternate root")
        .encode()
        .expect("complete bytes");
    let (_, digest) =
        TaskProgressArchive::<4096, 256, 1>::decode_with_digest(&bytes).expect("canonical source");
    let old = data.current.sources()[1];
    let reference = MemorySourceReference::new(
        old.scope(),
        old.task(),
        old.kind(),
        digest,
        old.version(),
        old.recorded_at(),
    )
    .expect("same task identity metadata");
    (bytes, expected, reference)
}
#[test]
fn task_progress_query_rejects_two_individually_valid_sources_with_different_complete_runtime_roots()
 {
    let fixture = Fixture::new();
    let (bytes, alternate, reference) = rebase_current(&fixture.data);
    let first = crate::autonomous_sim::transition_replay::progress_source(
        &fixture.data.current.sources()[0],
        &fixture.data.root,
        &fixture.data.first_bytes,
    )
    .expect("independent first");
    let current =
        crate::autonomous_sim::transition_replay::progress_source(&reference, &alternate, &bytes)
            .expect("individually valid alternate current");
    assert!(
        current.extend_world_history(&first).is_ok(),
        "domain witness deliberately does not authenticate archive runtime headers"
    );
    fixture.write_source(&reference, &bytes);
    let original = &fixture.data.current;
    let mixed = MemoryRecord::new(
        original.id(),
        original.revision(),
        original.scope(),
        original.kind(),
        original.created_at(),
        original.retention(),
        original.evidence(),
        None,
        original.body(),
        &["task-progress-v1"],
        &[original.sources()[0], reference],
    )
    .expect("valid data shape only");
    let mut store = MemoryArchiveStore::open(&fixture.directory, original.scope())
        .expect("trusted fixture writer");
    let snapshot = store.load().expect("current");
    let substituted = MemorySnapshot::new(
        snapshot.scope(),
        snapshot.generation().next().expect("next"),
        &[mixed],
        &[],
    )
    .expect("malformed producer association fixture");
    store
        .publish(snapshot.generation(), &substituted)
        .expect("atomic fixture substitution");
    drop(store);
    let mut cache = fixture.prepared();
    assert_eq!(fixture.evaluate(&mut cache), (0, 0, 1));
    println!(
        "task_progress_query_roots actual_sim=true individually_valid_sources=true same_task_identity=true full_runtime_root_mismatch=excluded no_self_reported_anchor=true provider=none"
    );
}

#[test]
fn task_progress_query_runs_on_original_bounded_source_thread_and_retires_its_credit() {
    use super::super::service::{Poll, Service, Value};
    let fixture = Fixture::new();
    let mut service = Service::spawn(fixture.directory.clone(), fixture.data.first.scope())
        .expect("original ordinary source worker");
    let preparation_limit = Instant::now() + Duration::from_secs(5);
    while service.preparation_pending().expect("source preparation") {
        assert!(Instant::now() < preparation_limit);
        std::thread::sleep(Duration::from_millis(1));
    }
    let task = fixture.data.root.declaration().identity();
    let budget = kinetra_platform::process::MemoryIoBudget::new(
        task,
        fixture.data.current.sources()[1].recorded_at(),
    )
    .expect("unchanged original task window and 100 ms wait");
    let id = service
        .submit_query(fixture.query(), budget)
        .expect("original query credit");
    let limit = Instant::now() + Duration::from_secs(1);
    let capture = loop {
        assert!(Instant::now() < limit);
        match service.poll(&id).expect("original source result") {
            Poll::Pending => std::thread::sleep(Duration::from_millis(1)),
            Poll::Expired => panic!("prepared current query must fit its original deadline"),
            Poll::Complete(result) => match *result {
                Ok(Value::Query(capture)) => break capture,
                _ => panic!("actual bounded query result"),
            },
        }
    };
    let index = kinetra_runtime::MemoryIndex::from_snapshot(&capture.snapshot);
    let result = index
        .query(&fixture.query(), capture.as_ref())
        .expect("immutable non IO delivery");
    assert_eq!(result.hits(), &[&fixture.data.current]);
    assert_eq!(service.outstanding(), 0);
    service.close();
    let limit = Instant::now() + Duration::from_secs(1);
    while !service.try_join().expect("ordinary worker reap") {
        assert!(Instant::now() < limit);
        std::thread::sleep(Duration::from_millis(1));
    }
    println!(
        "task_progress_query_service actual_sim=true original_source_worker=true bounded_credit=true prepared_current_bytes=true original_wait_ms=100 immutable_delivery=true outstanding=0 reaped=true provider=none"
    );
}

#[test]
fn repeated_progress_preparation_keeps_the_existing_source_cache_bound() {
    let fixture = Fixture::new();
    let mut cache = fixture.prepared();
    let first = cache
        .entries
        .iter()
        .find(|(r, _)| *r == fixture.data.first.sources()[0])
        .expect("prepared first")
        .clone();
    cache.entries = vec![first; kinetra_platform::process::MEMORY_IO_SOURCE_SLOTS];
    cache
        .prepare(
            &fixture.directory,
            fixture.data.first.scope(),
            &std::sync::atomic::AtomicBool::new(false),
        )
        .expect("bounded refresh");
    assert_eq!(
        cache.entries.len(),
        kinetra_platform::process::MEMORY_IO_SOURCE_SLOTS
    );
    assert!(
        cache
            .entries
            .iter()
            .any(|(r, _)| *r == fixture.data.current.sources()[1])
    );
    println!(
        "task_progress_prepare_refresh cache_bound_retained=true oldest_cache_evicted=true current_source_prepared=true current_files_still_required=true provider=none"
    );
}

#[test]
fn context_recapture_skips_changed_records_but_rechecks_exact_original_sources() {
    let fixture = Fixture::new();
    fs::remove_file(fixture.path(&fixture.data.first.sources()[0])).expect("remove initial source");
    fs::remove_file(fixture.path(&fixture.data.current.sources()[1]))
        .expect("remove current source");
    let mut cache = QueryCache::new();
    let changed = read_context(
        &fixture.directory,
        &fixture.query(),
        Instant::now() + Duration::from_millis(100),
        &mut cache,
        std::slice::from_ref(&fixture.data.first),
    )
    .expect("current warehouse metadata");
    assert!(changed.proofs.is_empty());
    assert!(changed.snapshot.records().contains(&fixture.data.current));
    let exact = read_context(
        &fixture.directory,
        &fixture.query(),
        Instant::now() + Duration::from_millis(100),
        &mut cache,
        std::slice::from_ref(&fixture.data.current),
    )
    .expect("exact original needs sources");
    assert_eq!(exact.proofs.len(), 2);
    assert_eq!(
        exact.inspect(&fixture.data.current.sources()[1], &fixture.data.current),
        MemorySourceStatus::Missing
    );
    println!(
        "context_progress_selection changed_revision_before_source_io=true exact_original_requires_both_sources=true current_snapshot_rechecked=true original_deadline=true provider=none"
    );
}
#[test]
fn trusted_publisher_prewarm_is_not_current_file_availability_or_execution_authority() {
    let fixture = Fixture::new();
    let first = crate::autonomous_sim::transition_replay::progress_source(
        &fixture.data.first.sources()[0],
        &fixture.data.root,
        &fixture.data.first_bytes,
    )
    .expect("independent initial bytes");
    let latest = crate::autonomous_sim::transition_replay::progress_source(
        &fixture.data.current.sources()[1],
        &fixture.data.root,
        &fixture.data.current_bytes,
    )
    .expect("independent current bytes");
    let joined = latest
        .extend_world_history(&first)
        .expect("complete extension");
    let hint = super::super::task_source::PreparedTaskProgress::new(
        &fixture.data.root,
        &fixture.data.current.sources()[1],
        joined,
        &fixture.data.current,
    )
    .expect("trusted verified publisher");
    let mut cache = fixture.prepared();
    cache
        .entries
        .retain(|(r, _)| *r != fixture.data.current.sources()[1]);
    cache.prewarm(&hint);
    assert_eq!(fixture.evaluate(&mut cache).0, 1);
    fs::remove_file(fixture.path(&fixture.data.current.sources()[1])).expect("actual source loss");
    assert_eq!(fixture.evaluate(&mut cache).0, 0);
    println!(
        "context_progress_prewarm trusted_complete_replay=true bounded_existing_cache=true original_root_retained=true current_file_loss=excluded availability_not_cached=true authority=false provider=none"
    );
}
