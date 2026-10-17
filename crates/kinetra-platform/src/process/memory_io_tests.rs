//! Real private files plus explicitly controlled worker-stage stalls/panics.
use super::super::MemoryArchiveStore;
use super::*;
use kinetra_core::*;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::PathBuf,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).expect("test entropy");
        let path = std::env::temp_dir().join(format!(
            "kinetra-memory-io-{:032x}",
            u128::from_be_bytes(bytes)
        ));
        fs::create_dir(&path).expect("fresh directory");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).expect("private directory");
        Self(path.canonicalize().expect("canonical private directory"))
    }
    fn write(&self, name: &str, bytes: &[u8]) {
        let mut file = fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(self.0.join(name))
            .expect("test private file");
        file.write_all(bytes).expect("test bytes");
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("ordinary test cleanup after worker join");
    }
}
fn at(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(1).expect("test clock"), n)
}
fn scope() -> MemoryScope {
    MemoryScope::new(PrincipalId::from_u128(3), RobotId::new(1).expect("robot")).expect("scope")
}
fn task() -> TaskIdentity {
    TaskIdentity::new(
        TaskId::from_u128(10),
        SessionId::from_u128(20),
        scope().principal(),
        at(0),
        at(1_000_000_000),
    )
    .expect("original finite test task")
}
fn budget() -> MemoryIoBudget {
    MemoryIoBudget::new(task(), at(1)).expect("paused simulation clock; independent 100ms wall cap")
}
fn snapshot(revision: u64) -> MemorySnapshot {
    MemorySnapshot::new(
        scope(),
        MemoryRevision::new(revision).expect("revision"),
        &[],
        &[],
    )
    .expect("bounded snapshot")
}
fn prepared() -> Temp {
    let directory = Temp::new();
    drop(
        MemoryArchiveStore::create(&directory.0, &snapshot(1))
            .expect("explicit test fixture publication"),
    );
    directory
}
fn config(directory: &Temp, sources: Vec<MemoryIoSource>) -> MemoryIoConfig {
    MemoryIoConfig::new(
        directory.0.clone(),
        scope(),
        MemoryIoOpen::Existing,
        sources,
    )
    .expect("operator configuration")
}
fn wait(service: &mut MemoryIoService, id: MemoryIoId) -> MemoryIoReceipt {
    let limit = Instant::now() + Duration::from_secs(5);
    loop {
        if let MemoryIoPoll::Complete(receipt) = service
            .try_poll(id)
            .expect("worker remains alive through receipt")
        {
            return *receipt;
        }
        assert!(Instant::now() < limit, "actual receipt timeout");
        thread::sleep(Duration::from_millis(1));
    }
}
fn finish(service: &MemoryIoService, task: &mut MemoryIoTask) {
    service.close();
    let limit = Instant::now() + Duration::from_secs(5);
    while !task.try_join().expect("actual healthy worker exit") {
        assert!(Instant::now() < limit);
        thread::sleep(Duration::from_millis(1));
    }
}
fn ready(directory: &Temp) -> (MemoryIoService, MemoryIoTask) {
    let (mut service, id, task) =
        spawn_memory_io(config(directory, vec![]), budget()).expect("start");
    assert!(matches!(
        wait(&mut service, id).into_result(),
        Ok(MemoryIoValue::Loaded { .. })
    ));
    (service, task)
}
fn gated(
    directory: &Temp,
    sequence: u64,
    stage: Hook,
) -> (
    MemoryIoService,
    MemoryIoId,
    MemoryIoTask,
    mpsc::Receiver<()>,
    mpsc::SyncSender<()>,
) {
    let (entered_tx, entered) = mpsc::sync_channel(1);
    let (release, release_rx) = mpsc::sync_channel(1);
    let mut fired = false;
    let (service, id, task) = spawn_inner(
        config(directory, vec![]),
        budget(),
        99,
        move |id, current| {
            if !fired
                && id.sequence == sequence
                && std::mem::discriminant(&current) == std::mem::discriminant(&stage)
            {
                fired = true;
                entered_tx.send(()).expect("test gate observer");
                release_rx
                    .recv()
                    .expect("explicit controlled stage release");
            }
        },
    )
    .expect("start gated ordinary worker");
    (service, id, task, entered, release)
}

#[test]
fn healthy_startup_publication_reload_and_cold_reopen_preserve_original_binding() {
    let directory = prepared();
    let (mut service, startup, mut worker) =
        spawn_memory_io(config(&directory, vec![]), budget()).expect("start");
    let receipt = wait(&mut service, startup);
    assert_eq!(receipt.id(), startup);
    assert_eq!(receipt.budget().task(), task());
    assert!(receipt.within_budget());
    assert!(
        matches!(receipt.into_result(), Ok(MemoryIoValue::Loaded { snapshot: value, .. }) if value == snapshot(1))
    );
    let id = service
        .try_submit(
            budget(),
            MemoryIoOperation::Publish {
                expected: MemoryRevision::FIRST,
                snapshot: snapshot(2),
            },
        )
        .expect("admission is not persistence");
    let receipt = wait(&mut service, id);
    assert!(receipt.within_budget());
    assert!(
        matches!(receipt.into_result(), Ok(MemoryIoValue::Committed(commit)) if commit.generation().get() == 2)
    );
    let id = service
        .try_submit(budget(), MemoryIoOperation::Load)
        .expect("reload");
    assert!(
        matches!(wait(&mut service, id).into_result(), Ok(MemoryIoValue::Loaded { snapshot: value, .. }) if value == snapshot(2))
    );
    assert_eq!(service.outstanding(), 0);
    finish(&service, &mut worker);
    let reopened = MemoryArchiveStore::open(&directory.0, scope())
        .expect("actual worker released original lock");
    assert_eq!(reopened.load().expect("cold read"), snapshot(2));
    drop(reopened);
}
#[test]
fn eight_credits_include_startup_and_timeouts_never_admit_unbounded_retries() {
    let directory = prepared();
    let original = fs::read(directory.0.join("memory.archive")).expect("old bytes");
    let (mut service, startup, mut worker, entered, release) =
        gated(&directory, 1, Hook::BeforeOperation);
    entered
        .recv_timeout(Duration::from_secs(5))
        .expect("specific worker confirmed blocked");
    let mut ids = vec![startup];
    for _ in 0..7 {
        ids.push(
            service
                .try_submit(budget(), MemoryIoOperation::Load)
                .expect("eight total credits"),
        );
    }
    let rejected = service
        .try_submit(
            budget(),
            MemoryIoOperation::Publish {
                expected: MemoryRevision::FIRST,
                snapshot: snapshot(2),
            },
        )
        .expect_err("ninth refused");
    assert!(matches!(rejected.reason, MemoryIoError::Capacity));
    assert!(
        matches!(*rejected.operation, MemoryIoOperation::Publish { snapshot: value, .. } if value == snapshot(2))
    );
    thread::sleep(Duration::from_millis(120));
    assert!(matches!(
        service.try_poll(startup),
        Ok(MemoryIoPoll::ReadExpired)
    ));
    assert_eq!(service.outstanding(), 8);
    assert!(matches!(
        service.try_submit(budget(), MemoryIoOperation::Load),
        Err(MemoryIoSubmitError {
            reason: MemoryIoError::Capacity,
            ..
        })
    ));
    assert!(
        !worker
            .try_join()
            .expect("not terminated by observation timeout")
    );
    release.send(()).expect("release actual blocked handle");
    for id in ids {
        assert!(matches!(
            wait(&mut service, id).into_result(),
            Err(MemoryIoError::Expired)
        ));
    }
    assert_eq!(service.outstanding(), 0);
    finish(&service, &mut worker);
    assert_eq!(
        fs::read(directory.0.join("memory.archive")).expect("retained bytes"),
        original
    );
}
#[test]
fn expiry_before_rename_is_uncommitted_and_keeps_old_complete_bytes() {
    let directory = prepared();
    let old = fs::read(directory.0.join("memory.archive")).expect("old");
    let (mut service, startup, mut worker, entered, release) =
        gated(&directory, 2, Hook::BeforeRename);
    wait(&mut service, startup).into_result().expect("startup");
    let id = service
        .try_submit(
            budget(),
            MemoryIoOperation::Publish {
                expected: MemoryRevision::FIRST,
                snapshot: snapshot(2),
            },
        )
        .expect("publish");
    entered
        .recv_timeout(Duration::from_secs(5))
        .expect("actual pre-rename gate");
    thread::sleep(Duration::from_millis(120));
    assert!(matches!(
        service.try_poll(id),
        Ok(MemoryIoPoll::MutationPending)
    ));
    assert_eq!(service.outstanding(), 1);
    assert_eq!(
        fs::read(directory.0.join("memory.archive")).expect("old published file"),
        old
    );
    release.send(()).expect("release");
    assert!(matches!(
        wait(&mut service, id).into_result(),
        Err(MemoryIoError::Expired)
    ));
    assert_eq!(
        fs::read(directory.0.join("memory.archive")).expect("unchanged"),
        old
    );
    assert!(!directory.0.join(".memory.pending").exists());
    finish(&service, &mut worker);
}
#[test]
fn expiry_after_rename_retains_writer_and_returns_actual_late_commit() {
    let directory = prepared();
    let (mut service, startup, mut worker, entered, release) =
        gated(&directory, 2, Hook::AfterRename);
    wait(&mut service, startup).into_result().expect("startup");
    let id = service
        .try_submit(
            budget(),
            MemoryIoOperation::Publish {
                expected: MemoryRevision::FIRST,
                snapshot: snapshot(2),
            },
        )
        .expect("publish");
    entered
        .recv_timeout(Duration::from_secs(5))
        .expect("actual post-rename gate");
    thread::sleep(Duration::from_millis(120));
    assert!(matches!(
        service.try_poll(id),
        Ok(MemoryIoPoll::MutationPending)
    ));
    assert!(matches!(
        MemoryArchiveStore::open(&directory.0, scope()),
        Err(super::super::MemoryStoreError::Locked)
    ));
    assert!(!worker.try_join().expect("active same handle"));
    release.send(()).expect("release");
    let receipt = wait(&mut service, id);
    assert!(!receipt.within_budget());
    let MemoryIoValue::Committed(commit) = receipt.into_result().expect("actual late durability")
    else {
        panic!("actual commit");
    };
    assert_eq!(commit.generation().get(), 2);
    assert_eq!(
        commit.sha256(),
        <[u8; 32]>::from(Sha256::digest(
            fs::read(directory.0.join("memory.archive")).expect("new bytes")
        ))
    );
    let old_expected = service
        .try_submit(
            budget(),
            MemoryIoOperation::Publish {
                expected: MemoryRevision::FIRST,
                snapshot: snapshot(3),
            },
        )
        .expect("explicit conflict request");
    assert!(matches!(
        wait(&mut service, old_expected).into_result(),
        Err(MemoryIoError::Store(
            super::super::MemoryStoreError::RevisionConflict
        ))
    ));
    finish(&service, &mut worker);
    let reopened =
        MemoryArchiveStore::open(&directory.0, scope()).expect("only after actual termination");
    assert_eq!(reopened.load().expect("confirmed version"), snapshot(2));
    drop(reopened);
}
#[test]
fn late_poll_suppresses_an_early_read_result_and_foreign_or_consumed_ids_fail() {
    let directory = prepared();
    let (mut service, mut worker) = ready(&directory);
    let id = service
        .try_submit(budget(), MemoryIoOperation::Load)
        .expect("read");
    let limit = Instant::now() + Duration::from_secs(5);
    while service.output.slots() == 0 {
        assert!(Instant::now() < limit);
        thread::sleep(Duration::from_millis(1));
    }
    thread::sleep(Duration::from_millis(120));
    let receipt = wait(&mut service, id);
    assert!(receipt.completed_at() < receipt.budget().deadline());
    assert!(!receipt.within_budget());
    assert!(matches!(receipt.into_result(), Err(MemoryIoError::Expired)));
    assert!(matches!(service.try_poll(id), Err(MemoryIoError::Identity)));
    assert!(matches!(
        service.try_poll(MemoryIoId {
            generation: 0,
            sequence: 1
        }),
        Err(MemoryIoError::Identity)
    ));
    finish(&service, &mut worker);
}
#[test]
fn task_clock_remaining_budget_and_foreign_scope_are_checked_before_admission() {
    let short = TaskIdentity::new(
        task().id(),
        task().session(),
        task().principal(),
        at(0),
        at(5_000_000),
    )
    .expect("original five-ms task");
    let b = MemoryIoBudget::new(short, at(0)).expect("short remaining duration");
    assert_eq!(
        b.deadline().duration_since(b.started_at()),
        Duration::from_millis(5)
    );
    assert!(matches!(
        MemoryIoBudget::new(short, at(5_000_000)),
        Err(MemoryIoError::Budget)
    ));
    let foreign_clock =
        Timestamp::from_nanos(ClockDomain::monotonic(1).expect("foreign domain"), 0);
    assert!(matches!(
        MemoryIoBudget::new(short, foreign_clock),
        Err(MemoryIoError::Budget)
    ));
    let directory = prepared();
    let (mut service, mut worker) = ready(&directory);
    let other = TaskIdentity::new(
        task().id(),
        task().session(),
        PrincipalId::from_u128(4),
        at(0),
        at(1_000_000_000),
    )
    .expect("foreign principal");
    assert!(matches!(
        service.try_submit(
            MemoryIoBudget::new(other, at(0)).expect("valid foreign time"),
            MemoryIoOperation::Load
        ),
        Err(MemoryIoSubmitError {
            reason: MemoryIoError::Scope,
            ..
        })
    ));
    assert_eq!(service.outstanding(), 0);
    finish(&service, &mut worker);
}
#[test]
fn failed_startup_never_fabricates_empty_memory_or_retries_a_new_writer() {
    for corrupted in [false, true] {
        let directory = Temp::new();
        if corrupted {
            directory.write("memory.archive", b"corrupt closed archive");
        }
        let before = fs::read(directory.0.join("memory.archive")).ok();
        let (mut service, id, mut worker) =
            spawn_memory_io(config(&directory, vec![]), budget()).expect("spawn is not readiness");
        assert!(matches!(
            wait(&mut service, id).into_result(),
            Err(MemoryIoError::Store(_))
        ));
        let next = service
            .try_submit(
                budget(),
                MemoryIoOperation::Publish {
                    expected: MemoryRevision::FIRST,
                    snapshot: snapshot(2),
                },
            )
            .expect("tracked request");
        assert!(matches!(
            wait(&mut service, next).into_result(),
            Err(MemoryIoError::NotReady)
        ));
        finish(&service, &mut worker);
        assert_eq!(fs::read(directory.0.join("memory.archive")).ok(), before);
    }
}

const ORIGINAL: &[u8] = include_bytes!("../../../kinetra-agent/tests/memory_episode_source.pb");
fn reference() -> MemorySourceReference {
    let clock = ClockDomain::simulation(0x18db_af1c_0d00_daa8_68cc).expect("original clock");
    let time = |n| Timestamp::from_nanos(clock, n);
    let original_task = TaskIdentity::new(
        TaskId::from_u128(0xaf1c_0d00_daa8_68cc),
        SessionId::from_u128(0x18db_af1c_0d00_daa8_68cc),
        scope().principal(),
        time(0),
        time(180_000_000_000),
    )
    .expect("independent original association");
    MemorySourceReference::new(
        scope(),
        original_task,
        MemorySourceKind::Episode {
            episode: EpisodeId::from_u128(0x0413_bc01_1d84_4d66_50e2_5da6),
            execution: ExecutionId::from_u128(0x0413_bc01_1d84_4d66_50e2_5d43),
        },
        Sha256::digest(ORIGINAL).into(),
        StateVersion::new(2),
        time(29_636_720_289),
    )
    .expect("independent fixture reference, not current file digest")
}
fn source(directory: &Temp) -> MemoryIoSource {
    MemoryIoSource::new(reference(), directory.0.clone(), "source.pb".into())
        .expect("operator-selected source")
}
#[test]
fn actual_saved_source_is_recaptured_and_deleted_changed_or_linked_files_are_rejected() {
    let directory = prepared();
    directory.write("source.pb", ORIGINAL);
    let (mut service, id, mut worker) =
        spawn_memory_io(config(&directory, vec![source(&directory)]), budget()).expect("start");
    wait(&mut service, id).into_result().expect("ready");
    let id = service
        .try_submit(budget(), MemoryIoOperation::Source(reference()))
        .expect("capture");
    assert!(
        matches!(wait(&mut service, id).into_result(), Ok(MemoryIoValue::Source { reference: original, bytes }) if original == reference() && bytes == ORIGINAL)
    );
    directory.write(
        "source.pb",
        b"changed source with same registered reference",
    );
    let id = service
        .try_submit(budget(), MemoryIoOperation::Source(reference()))
        .expect("recapture");
    assert!(matches!(
        wait(&mut service, id).into_result(),
        Err(MemoryIoError::SourceChanged)
    ));
    fs::remove_file(directory.0.join("source.pb")).expect("actual deletion");
    let id = service
        .try_submit(budget(), MemoryIoOperation::Source(reference()))
        .expect("recapture missing");
    assert!(matches!(
        wait(&mut service, id).into_result(),
        Err(MemoryIoError::SourceMissing)
    ));
    directory.write("outside.pb", ORIGINAL);
    std::os::unix::fs::symlink(
        directory.0.join("outside.pb"),
        directory.0.join("source.pb"),
    )
    .expect("actual symlink");
    let id = service
        .try_submit(budget(), MemoryIoOperation::Source(reference()))
        .expect("unsafe recapture");
    assert!(matches!(
        wait(&mut service, id).into_result(),
        Err(MemoryIoError::Store(
            super::super::MemoryStoreError::UnsafePath
        ))
    ));
    assert_eq!(
        fs::read(directory.0.join("outside.pb")).expect("external target unchanged"),
        ORIGINAL
    );
    finish(&service, &mut worker);
}
#[test]
fn trusted_source_registration_is_explicit_bounded_and_not_fact_verification() {
    let directory = prepared();
    directory.write("source.pb", ORIGINAL);
    let (mut service, mut worker) = ready(&directory);
    let id = service
        .try_submit(budget(), MemoryIoOperation::Source(reference()))
        .expect("not implicitly discovered");
    assert!(matches!(
        wait(&mut service, id).into_result(),
        Err(MemoryIoError::SourceMissing)
    ));
    let id = service
        .try_submit(
            budget(),
            MemoryIoOperation::RegisterSource(source(&directory)),
        )
        .expect("trusted entry registration");
    assert!(
        matches!(wait(&mut service, id).into_result(), Ok(MemoryIoValue::Registered(value)) if value == reference())
    );
    let id = service
        .try_submit(
            budget(),
            MemoryIoOperation::RegisterSource(source(&directory)),
        )
        .expect("tracked duplicate");
    assert!(matches!(
        wait(&mut service, id).into_result(),
        Err(MemoryIoError::Configuration)
    ));
    assert!(matches!(
        MemoryIoSource::new(reference(), directory.0.clone(), "../escape".into()),
        Err(MemoryIoError::Configuration)
    ));
    let file = fs::OpenOptions::new()
        .write(true)
        .open(directory.0.join("source.pb"))
        .expect("sparse oversized source");
    file.set_len(kinetra_protocol::MAX_EPISODE_ARCHIVE_BYTES as u64 + 1)
        .expect("actual source size limit");
    drop(file);
    let id = service
        .try_submit(budget(), MemoryIoOperation::Source(reference()))
        .expect("oversized source request");
    assert!(matches!(
        wait(&mut service, id).into_result(),
        Err(MemoryIoError::SourceTooLarge)
    ));
    finish(&service, &mut worker);
}
#[test]
fn caller_drop_and_join_poll_never_wait_for_a_blocked_worker_or_remove_its_lock() {
    let directory = prepared();
    let old = fs::read(directory.0.join("memory.archive")).expect("old");
    let (mut service, startup, mut worker, entered, release) =
        gated(&directory, 2, Hook::BeforeRename);
    wait(&mut service, startup).into_result().expect("ready");
    service
        .try_submit(
            budget(),
            MemoryIoOperation::Publish {
                expected: MemoryRevision::FIRST,
                snapshot: snapshot(2),
            },
        )
        .expect("publication queued");
    entered
        .recv_timeout(Duration::from_secs(5))
        .expect("actual handle blocked");
    drop(service);
    assert!(!worker.try_join().expect("drop did not join"));
    assert!(directory.0.join(".memory.writer.lock").exists());
    release.send(()).expect("release after caller returned");
    let limit = Instant::now() + Duration::from_secs(5);
    while !worker.try_join().expect("actual cancelled worker exit") {
        assert!(Instant::now() < limit);
        thread::sleep(Duration::from_millis(1));
    }
    assert!(!directory.0.join(".memory.writer.lock").exists());
    assert_eq!(
        fs::read(directory.0.join("memory.archive")).expect("old retained"),
        old
    );
}
#[test]
fn actual_worker_panic_is_typed_and_unconfirmed_mutation_stays_unknown() {
    for write in [false, true] {
        let directory = prepared();
        let (mut service, startup, mut worker) =
            spawn_inner(config(&directory, vec![]), budget(), 100, |id, _| {
                assert!(id.sequence != 2, "explicit controlled worker panic");
            })
            .expect("start");
        wait(&mut service, startup).into_result().expect("ready");
        let operation = if write {
            MemoryIoOperation::Publish {
                expected: MemoryRevision::FIRST,
                snapshot: snapshot(2),
            }
        } else {
            MemoryIoOperation::Load
        };
        let id = service.try_submit(budget(), operation).expect("request");
        let limit = Instant::now() + Duration::from_secs(5);
        loop {
            match worker.try_join() {
                Err(MemoryIoError::Worker) => break,
                Ok(false) => {
                    assert!(Instant::now() < limit);
                    thread::sleep(Duration::from_millis(1));
                }
                other => panic!("expected actual thread panic: {other:?}"),
            }
        }
        assert!(matches!(worker.try_join(), Err(MemoryIoError::Worker)));
        assert!(matches!(
            (write, service.try_poll(id)),
            (true, Err(MemoryIoError::MutationUnknown)) | (false, Err(MemoryIoError::Closed))
        ));
    }
}

fn catalog_reference(id: u128) -> MemorySourceReference {
    let identity = TaskIdentity::new(
        TaskId::from_u128(id),
        task().session(),
        scope().principal(),
        at(0),
        at(1_000_000_000),
    )
    .expect("synthetic metadata only; no file or physical claims");
    MemorySourceReference::new(
        scope(),
        identity,
        MemorySourceKind::Task,
        [1; 32],
        StateVersion::new(1),
        at(1),
    )
    .expect("synthetic reference")
}
fn catalog_source(directory: &Temp, id: u128) -> MemoryIoSource {
    MemoryIoSource::new(
        catalog_reference(id),
        directory.0.clone(),
        format!("source-{id}.pb").into(),
    )
    .expect("synthetic closed operator association")
}
#[test]
fn exact_source_catalog_capacity_can_be_reclaimed_without_deleting_original_files() {
    let directory = prepared();
    let sources = (1..=MEMORY_IO_SOURCE_SLOTS)
        .map(|i| catalog_source(&directory, i as u128))
        .collect();
    let conf = config(&directory, sources);
    let (mut service, startup, mut worker) =
        spawn_memory_io(conf, budget()).expect("exact finite catalog");
    wait(&mut service, startup).into_result().expect("start");
    let extra = MEMORY_IO_SOURCE_SLOTS as u128 + 1;
    let id = service
        .try_submit(
            budget(),
            MemoryIoOperation::RegisterSource(catalog_source(&directory, extra)),
        )
        .expect("tracked capacity request");
    assert!(matches!(
        wait(&mut service, id).into_result(),
        Err(MemoryIoError::Capacity)
    ));
    directory.write("source-1.pb", b"original independently retained source");
    let id = service
        .try_submit(
            budget(),
            MemoryIoOperation::ForgetSource(catalog_reference(1)),
        )
        .expect("trusted association removal");
    assert!(
        matches!(wait(&mut service, id).into_result(), Ok(MemoryIoValue::Forgotten(reference)) if reference == catalog_reference(1))
    );
    assert_eq!(
        fs::read(directory.0.join("source-1.pb")).expect("physical source is untouched"),
        b"original independently retained source"
    );
    let id = service
        .try_submit(
            budget(),
            MemoryIoOperation::RegisterSource(catalog_source(&directory, extra)),
        )
        .expect("explicit reuse of reclaimed catalog capacity");
    assert!(
        matches!(wait(&mut service, id).into_result(), Ok(MemoryIoValue::Registered(reference)) if reference == catalog_reference(extra))
    );
    finish(&service, &mut worker);
    let oversized = (1..=MEMORY_IO_SOURCE_SLOTS + 1)
        .map(|i| catalog_source(&directory, i as u128))
        .collect();
    assert!(matches!(
        MemoryIoConfig::new(
            directory.0.clone(),
            scope(),
            MemoryIoOpen::Existing,
            oversized
        ),
        Err(MemoryIoError::Configuration)
    ));
}
#[test]
fn explicit_new_store_startup_is_a_causal_write_and_refuses_existing_archives() {
    let directory = Temp::new();
    let initial = MemoryIoConfig::new(
        directory.0.clone(),
        scope(),
        MemoryIoOpen::Create(snapshot(1)),
        vec![],
    )
    .expect("explicit create");
    let (mut service, id, mut worker) = spawn_memory_io(initial, budget()).expect("spawn");
    let receipt = wait(&mut service, id);
    assert_eq!(receipt.id(), id);
    assert_eq!(receipt.budget().task(), task());
    assert!(
        matches!(receipt.into_result(), Ok(MemoryIoValue::Committed(commit)) if commit.generation() == MemoryRevision::FIRST)
    );
    finish(&service, &mut worker);
    let original = fs::read(directory.0.join("memory.archive")).expect("original publication");
    let duplicate = MemoryIoConfig::new(
        directory.0.clone(),
        scope(),
        MemoryIoOpen::Create(snapshot(2)),
        vec![],
    )
    .expect("configuration doesn't perform IO");
    let (mut service, id, mut worker) =
        spawn_memory_io(duplicate, budget()).expect("tracked attempt");
    assert!(matches!(
        wait(&mut service, id).into_result(),
        Err(MemoryIoError::Store(super::super::MemoryStoreError::Exists))
    ));
    finish(&service, &mut worker);
    assert_eq!(
        fs::read(directory.0.join("memory.archive")).expect("original retained"),
        original
    );
}

#[test]
fn world_source_registration_refuses_unknown_versions_and_task_only_references() {
    let directory = prepared();
    let original = reference();
    assert!(MemoryIoSource::world(original, directory.0.clone(), "source.pb".into()).is_err());
    let task_only = MemorySourceReference::new(
        original.scope(),
        original.task(),
        MemorySourceKind::Task,
        original.digest(),
        StateVersion::new(1),
        original.recorded_at(),
    );
    let task_only = task_only.expect("valid historical task source");
    assert!(MemoryIoSource::world(task_only, directory.0.clone(), "source.pb".into()).is_err());
}

#[test]
fn registered_world_source_has_separate_hard_ceiling_and_does_not_expand_plain_episode_reads() {
    let directory = prepared();
    let original = reference();
    let world = MemorySourceReference::new(
        original.scope(),
        original.task(),
        original.kind(),
        original.digest(),
        StateVersion::new(1),
        original.recorded_at(),
    )
    .expect("operator World v1 association");
    directory.write(
        "source.pb",
        b"closed metadata fixture, no physical truth claim",
    );
    let file = fs::OpenOptions::new()
        .write(true)
        .open(directory.0.join("source.pb"))
        .expect("private sparse file");
    file.set_len(kinetra_protocol::MAX_EPISODE_ARCHIVE_BYTES as u64 + 1)
        .expect("beyond plain ceiling");
    let (mut service, startup, mut worker) = spawn_memory_io(
        config(
            &directory,
            vec![
                source(&directory),
                MemoryIoSource::world(world, directory.0.clone(), "source.pb".into())
                    .expect("explicit World catalog"),
            ],
        ),
        budget(),
    )
    .expect("worker");
    assert!(matches!(
        wait(&mut service, startup).into_result(),
        Ok(MemoryIoValue::Loaded { .. })
    ));
    let id = service
        .try_submit(budget(), MemoryIoOperation::Source(original))
        .expect("plain read");
    assert!(matches!(
        wait(&mut service, id).into_result(),
        Err(MemoryIoError::SourceTooLarge)
    ));
    file.set_len(kinetra_protocol::MAX_WORLD_EPISODE_ARCHIVE_BYTES as u64 + 1)
        .expect("beyond whole World ceiling");
    let id = service
        .try_submit(budget(), MemoryIoOperation::Source(world))
        .expect("World read");
    assert!(matches!(
        wait(&mut service, id).into_result(),
        Err(MemoryIoError::SourceTooLarge)
    ));
    finish(&service, &mut worker);
}

#[test]
fn query_deadlines_are_not_renewed_between_original_io_substeps() {
    let wall = Instant::now() + Duration::from_millis(60);
    let query_deadline = at(90_000_000);
    let first =
        MemoryIoBudget::within_query(task(), at(1), query_deadline, wall).expect("original query");
    thread::sleep(Duration::from_millis(15));
    let next = MemoryIoBudget::within_query(task(), at(2), query_deadline, wall)
        .expect("same query substep");
    assert_eq!(first.deadline(), wall);
    assert_eq!(next.deadline(), wall);
    assert_eq!(next.task(), first.task());
    assert!(next.started_at() > first.started_at());
    assert!(MemoryIoBudget::within_query(task(), query_deadline, query_deadline, wall).is_err());
    let foreign = Timestamp::from_nanos(ClockDomain::simulation(2).expect("foreign clock"), 3);
    assert!(MemoryIoBudget::within_query(task(), at(2), foreign, wall).is_err());
    assert!(MemoryIoBudget::within_query(task(), at(2), at(1_000_000_001), wall).is_err());
    assert!(MemoryIoBudget::within_query(task(), at(2), query_deadline, Instant::now()).is_err());
}

#[test]
fn expired_inherited_query_keeps_active_io_credit_and_suppresses_late_result() {
    let directory = prepared();
    let (mut service, startup, mut worker, entered, release) =
        gated(&directory, 2, Hook::BeforeOperation);
    assert!(matches!(
        wait(&mut service, startup).into_result(),
        Ok(MemoryIoValue::Loaded { .. })
    ));
    let wall = Instant::now() + Duration::from_millis(30);
    let original =
        MemoryIoBudget::within_query(task(), at(1), at(90_000_000), wall).expect("query substep");
    let id = service
        .try_submit(original, MemoryIoOperation::Load)
        .expect("accepted once");
    entered
        .recv_timeout(Duration::from_secs(2))
        .expect("actual blocked original IO");
    thread::sleep(Duration::from_millis(40));
    assert!(matches!(
        service.try_poll(id),
        Ok(MemoryIoPoll::ReadExpired)
    ));
    assert_eq!(service.outstanding(), 1);
    assert!(MemoryIoBudget::within_query(task(), at(2), at(90_000_000), wall).is_err());
    release.send(()).expect("release original worker");
    let receipt = wait(&mut service, id);
    assert_eq!(receipt.budget().deadline(), wall);
    assert!(!receipt.within_budget());
    assert!(matches!(receipt.into_result(), Err(MemoryIoError::Expired)));
    assert_eq!(service.outstanding(), 0);
    finish(&service, &mut worker);
}
