//! Actual Sim source registrations, recaptured through the production reader.
use super::*;
use crate::autonomous_sim::{
    evidence::EvidenceCapture,
    tests::{at, move_to, owner},
};
use kinetra_core::{
    MemoryConditions, MemoryId, MemorySource, MemorySourceStatus, RobotId, StateVersion,
    WorldEntityId,
};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
pub(super) struct Fixture {
    evidence: std::path::PathBuf,
    pub(super) directory: std::path::PathBuf,
    pub(super) scope: MemoryScope,
    pub(super) reference: MemorySourceReference,
    pub(super) record: kinetra_core::MemoryRecord,
}
fn fixture_nonce() -> u128 {
    use std::hash::{Hash, Hasher};
    let mut thread_hash = std::collections::hash_map::DefaultHasher::new();
    std::thread::current().id().hash(&mut thread_hash);
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    (time & u128::from(u64::MAX)) | (u128::from(thread_hash.finish() & u64::from(u32::MAX)) << 64)
}
impl Fixture {
    pub(super) fn new() -> Self {
        let nonce = fixture_nonce();
        let evidence = std::env::temp_dir().join(format!(
            "kinetra-lookup-source-{}-{nonce}",
            std::process::id()
        ));
        let directory = std::env::temp_dir().join(format!(
            "kinetra-lookup-store-{}-{nonce}",
            std::process::id()
        ));
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&directory)
            .expect("private source repository");
        let directory = directory.canonicalize().expect("canonical repository");
        let template = owner();
        let original = template.task.declaration();
        let identity = kinetra_core::TaskIdentity::new(
            kinetra_core::TaskId::from_u128(nonce),
            kinetra_core::SessionId::from_u128(nonce + 1),
            original.identity().principal(),
            at(0),
            at(180_000_000_000),
        )
        .expect("independent actual task");
        let declaration = kinetra_core::TaskDeclaration::new(
            identity,
            original.goal().clone(),
            original.limits(),
        )
        .expect("independent actual declaration");
        let mut owner =
            crate::autonomous_sim::AutonomousSim::new(declaration).expect("independent actual Sim");
        let scope = MemoryScope::new(
            owner.task.declaration().identity().principal(),
            RobotId::new(77).expect("operator robot"),
        )
        .expect("scope");
        let mut capture =
            EvidenceCapture::new_session(&owner, at(0).domain().id(), evidence.clone())
                .expect("independent original root");
        capture.bind_context_scope(scope).expect("original scope");
        let root = TaskOriginArchive::read_from(
            &mut File::open(evidence.join("origin.pb")).expect("original root"),
        )
        .expect("root");
        let mut time = 0;
        let outcome = move_to(&mut owner, WorldEntityId::from_u128(4), &mut time);
        capture
            .step(&owner, &outcome)
            .expect("actual original World publication");
        let reference = capture
            .context_receipts(&owner, scope)
            .expect("independent reference")
            .references()[0]
            .source();
        let bytes = fs::read(evidence.join("step-0.pb")).expect("closed full source");
        let binding = MemoryEpisodeBinding::new(
            reference,
            root.runtime_id(),
            root.generation(),
            MemoryConditions::new(StateVersion::new(1), owner.descriptor.revision())
                .expect("fixed Sim commissioning"),
            root.home().state().device_id(),
            setup::verifier().expect("independent limits"),
        )
        .expect("original association");
        let facts = AgentMemoryWorldEpisodeReader::new(
            MemoryWorldEpisodeBinding::new(binding, owner.profile).expect("fixed Sim profile"),
        )
        .decode::<4096, 256, 1>(&bytes)
        .expect("actual source replay");
        let MemorySourceKind::Episode { execution, .. } = reference.kind() else {
            panic!("actual child")
        };
        let record = facts
            .record(
                MemoryId::new(execution.as_u128()).expect("memory id"),
                MemoryRevision::FIRST,
                reference.recorded_at(),
                super::super::retention_now().expect("civil retention"),
            )
            .expect("original experience");
        let initial = kinetra_core::MemorySnapshot::new(scope, MemoryRevision::FIRST, &[], &[])
            .expect("explicit initial store");
        let store = kinetra_platform::process::MemoryArchiveStore::create(&directory, &initial)
            .expect("single writer");
        super::super::sources::publish(&directory, &root, &record, &bytes)
            .expect("actual independent registration");
        drop(store);
        Self {
            evidence,
            directory,
            scope,
            reference,
            record,
        }
    }
    pub(super) fn path(&self, kind: &str) -> std::path::PathBuf {
        let mut stem = String::with_capacity(64);
        for byte in self.reference.digest() {
            use std::fmt::Write as _;
            write!(&mut stem, "{byte:02x}").expect("finite filename");
        }
        self.directory.join(format!("source-{stem}.{kind}.pb"))
    }
    fn inspect(&self) -> Result<MemoryEpisodeProjection, LookupError> {
        inspect(&self.directory, self.scope, &self.reference, None)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.evidence).expect("own evidence");
        fs::remove_dir_all(&self.directory).expect("own closed repository");
    }
}
#[test]
fn current_registered_source_replays_actual_facts_and_rejects_foreign_scope_or_expired_read() {
    let fixture = Fixture::new();
    let facts = fixture.inspect().expect("production source recapture");
    assert_eq!(
        facts.inspect(&fixture.reference, &fixture.record),
        MemorySourceStatus::Verified
    );
    let other = MemoryScope::new(
        fixture.scope.principal(),
        RobotId::new(78).expect("other robot"),
    )
    .expect("other scope");
    assert!(matches!(
        inspect(&fixture.directory, other, &fixture.reference, None),
        Err(LookupError::Association)
    ));
    assert!(matches!(
        inspect(
            &fixture.directory,
            fixture.scope,
            &fixture.reference,
            Some(Instant::now())
        ),
        Err(LookupError::Expired)
    ));
    println!(
        "world_memory_registered_lookup actual_sim=true actual_registration=true production_reader=true current_full_files=true independent_world_replay=true foreign_scope=rejected expired=rejected provider=none"
    );
}
#[test]
fn each_read_rechecks_missing_corrupt_or_oversized_current_binding_and_origin() {
    let fixture = Fixture::new();
    for kind in ["binding", "origin", "world"] {
        let path = fixture.path(kind);
        let bytes = fs::read(&path).expect("original bytes");
        fs::remove_file(&path).expect("current removal");
        assert!(matches!(fixture.inspect(), Err(LookupError::Missing)));
        fs::write(&path, b"corrupt source metadata").expect("current corruption");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).expect("private corruption");
        assert!(fixture.inspect().is_err());
        fs::write(&path, &bytes).expect("exact original restore");
        assert_eq!(
            fixture.inspect().expect("restored source").evidence(),
            MemoryEvidence::VerifiedSuccess
        );
    }
    let file = fs::OpenOptions::new()
        .write(true)
        .open(fixture.path("origin"))
        .expect("origin");
    file.set_len(kinetra_protocol::MAX_TASK_ORIGIN_ARCHIVE_BYTES as u64 + 1)
        .expect("actual oversized origin");
    assert!(matches!(fixture.inspect(), Err(LookupError::TooLarge)));
}
#[test]
fn current_lookup_refuses_valid_foreign_world_and_unsafe_current_files() {
    let fixture = Fixture::new();
    let foreign = Fixture::new();
    for kind in ["binding", "origin"] {
        let own_path = fixture.path(kind);
        let original = fs::read(&own_path).expect("original association");
        let changed =
            fs::read(foreign.path(kind)).expect("independently valid foreign association");
        fs::write(&own_path, changed).expect("actual foreign association substitution");
        assert!(matches!(fixture.inspect(), Err(LookupError::Association)));
        fs::write(&own_path, original).expect("restore exact original association");
    }
    let path = fixture.path("world");
    let original = fs::read(&path).expect("original source");
    let changed = fs::read(foreign.path("world")).expect("valid foreign source");
    assert_ne!(fixture.reference.task(), foreign.reference.task());
    assert_ne!(changed, original);
    kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::decode_with_digest(&changed)
        .expect("independently valid foreign World");
    fs::write(&path, changed).expect("current substituted source");
    assert!(fixture.inspect().is_err());
    fs::write(&path, original).expect("restore original source");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).expect("unsafe permissions");
    assert!(matches!(fixture.inspect(), Err(LookupError::Unsafe)));
    fs::remove_file(&path).expect("remove unsafe fixture");
    std::os::unix::fs::symlink(foreign.path("world"), &path).expect("actual unsafe link");
    assert!(matches!(fixture.inspect(), Err(LookupError::Unsafe)));
}

fn service_result(
    service: &mut service::Service,
    id: &service::ReadId,
) -> Result<MemoryEpisodeProjection, service::ServiceError> {
    let end = Instant::now() + std::time::Duration::from_secs(5);
    loop {
        match service.poll(id)? {
            service::Poll::Complete(result) => {
                return match *result {
                    Ok(service::Value::Source(facts)) => Ok(*facts),
                    Ok(service::Value::Query(_) | service::Value::Prepared) => {
                        panic!("source result expected")
                    }
                    Err(error) => Err(error),
                };
            }
            service::Poll::Pending | service::Poll::Expired => {
                assert!(Instant::now() < end, "actual source worker completion");
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
    }
}
fn reap_service(service: &mut service::Service) {
    service.close();
    let end = Instant::now() + std::time::Duration::from_secs(5);
    while !service
        .try_join()
        .expect("actual ordinary thread termination")
    {
        assert!(Instant::now() < end);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}
#[test]
fn ordinary_source_worker_replays_actual_registration_and_recaptures_current_deletion() {
    let fixture = Fixture::new();
    let mut service = service::Service::spawn(fixture.directory.clone(), fixture.scope)
        .expect("production ordinary source worker");
    let id = service
        .submit(&fixture.reference, None)
        .expect("cold original source");
    let facts = service_result(&mut service, &id).expect("actual source replay");
    assert_eq!(
        facts.inspect(&fixture.reference, &fixture.record),
        MemorySourceStatus::Verified
    );
    assert!(matches!(
        service.poll(&id),
        Err(service::ServiceError::Identity)
    ));
    let bytes = fs::read(fixture.path("world")).expect("original bytes");
    fs::remove_file(fixture.path("world")).expect("current source deletion");
    let id = service
        .submit(&fixture.reference, None)
        .expect("new source recapture");
    assert!(matches!(
        service_result(&mut service, &id),
        Err(service::ServiceError::Source(LookupError::Missing))
    ));
    fs::write(fixture.path("world"), bytes).expect("exact original restoration");
    fs::set_permissions(fixture.path("world"), fs::Permissions::from_mode(0o600))
        .expect("private original");
    assert_eq!(
        service
            .cold_read(&fixture.reference)
            .expect("current restored source")
            .evidence(),
        MemoryEvidence::VerifiedSuccess
    );
    assert_eq!(service.outstanding(), 0);
    reap_service(&mut service);
    println!(
        "world_memory_lookup_worker actual_sim=true actual_registration=true ordinary_thread=true current_deleted=missing restored=verified bounded_credits=8 provider=none"
    );
}
#[test]
fn source_worker_expiration_retains_all_credits_until_actual_completion() {
    use kinetra_platform::process::MemoryIoBudget;
    let fixture = Fixture::new();
    let (entered, arrival) = std::sync::mpsc::sync_channel(1);
    let (release, gate) = std::sync::mpsc::sync_channel(1);
    // A stalled ordinary reader models non-cancellable file/replay work, not a slow device.
    let gate = std::sync::Mutex::new(gate);
    let once = std::sync::atomic::AtomicBool::new(false);
    let mut service = service::Service::spawn_with(
        fixture.directory.clone(),
        fixture.scope,
        move |directory, scope, reference, deadline| {
            if !once.swap(true, std::sync::atomic::Ordering::AcqRel) {
                entered.send(()).expect("bounded test arrival");
                gate.lock()
                    .expect("test gate")
                    .recv()
                    .expect("test release");
            }
            inspect(directory, scope, reference, deadline)
        },
    )
    .expect("single stalled worker");
    let budgets: Vec<_> = (0..8)
        .map(|_| {
            MemoryIoBudget::new(fixture.reference.task(), at(0)).expect("original finite budget")
        })
        .collect();
    let ids: Vec<_> = budgets
        .iter()
        .map(|budget| {
            service
                .submit(&fixture.reference, Some(*budget))
                .expect("eight total credits")
        })
        .collect();
    arrival
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("actual active source worker");
    assert!(matches!(
        service.submit(&fixture.reference, None),
        Err(service::ServiceError::Capacity)
    ));
    std::thread::sleep(std::time::Duration::from_millis(110));
    for id in &ids {
        assert!(matches!(service.poll(id), Ok(service::Poll::Expired)));
    }
    assert_eq!(service.outstanding(), 8);
    assert!(matches!(
        service.submit(&fixture.reference, None),
        Err(service::ServiceError::Capacity)
    ));
    assert!(!service.try_join().expect("does not join a blocked worker"));
    release.send(()).expect("release actual original thread");
    for id in ids {
        assert!(matches!(
            service_result(&mut service, &id),
            Err(service::ServiceError::Expired)
        ));
    }
    assert_eq!(service.outstanding(), 0);
    reap_service(&mut service);
}
#[test]
fn source_worker_inherits_actual_agent_query_deadline_without_refund_or_task_authority() {
    use kinetra_agent::{AgentMemoryQueries, AgentMemoryUnavailable, AgentMemoryView};
    use kinetra_platform::process::MemoryIoBudget;
    let fixture = Fixture::new();
    let mut owner = owner();
    let original = owner.task.declaration().clone();
    assert_ne!(original.identity(), fixture.reference.task());
    let queries =
        AgentMemoryQueries::new(fixture.scope, original.clone()).expect("current query owner");
    let read = queries
        .begin(&mut owner.task, "World", fixture.record.conditions(), at(0))
        .expect("original charged reservation");
    let budget = MemoryIoBudget::within_query(
        original.identity(),
        at(0),
        read.deadline(),
        read.wall_deadline(),
    )
    .expect("inherited original dual deadline");
    let (release, gate) = std::sync::mpsc::sync_channel(1);
    let gate = std::sync::Mutex::new(gate);
    let mut service = service::Service::spawn_with(
        fixture.directory.clone(),
        fixture.scope,
        move |directory, scope, reference, deadline| {
            gate.lock()
                .expect("test gate")
                .recv()
                .expect("test release");
            inspect(directory, scope, reference, deadline)
        },
    )
    .expect("actual ordinary worker");
    let id = service
        .submit(&fixture.reference, Some(budget))
        .expect("same query deadline handed off");
    std::thread::sleep(std::time::Duration::from_millis(110));
    assert!(matches!(service.poll(&id), Ok(service::Poll::Expired)));
    assert_eq!(service.outstanding(), 1);
    release.send(()).expect("release original work");
    assert!(matches!(
        service_result(&mut service, &id),
        Err(service::ServiceError::Expired)
    ));
    assert!(
        queries
            .finish(
                read,
                &owner.task,
                AgentMemoryView::Unavailable(AgentMemoryUnavailable::Source),
                at(0)
            )
            .is_err()
    );
    assert_eq!(owner.task.memory_queries_used(), 1);
    assert_eq!(
        owner
            .task
            .used(kinetra_runtime::TaskWorkKind::MotionAttempt),
        0
    );
    assert_eq!(owner.task.declaration(), &original);
    reap_service(&mut service);
    println!(
        "world_memory_lookup_worker_deadline actual_sim=true original_agent_admission=true distinct_history_task=true inherited_deadline=true late_result=rejected query_charge=1 motions=0 provider=none"
    );
}
#[test]
fn source_worker_rejects_foreign_ids_scope_and_shutdown_without_waiting_on_active_work() {
    let fixture = Fixture::new();
    let mut other = service::Service::spawn(fixture.directory.clone(), fixture.scope)
        .expect("independent actual handle");
    let foreign_id = other
        .submit(&fixture.reference, None)
        .expect("other original credit");
    let (entered, arrival) = std::sync::mpsc::sync_channel(1);
    let (release, gate) = std::sync::mpsc::sync_channel(1);
    let gate = std::sync::Mutex::new(gate);
    let mut service = service::Service::spawn_with(
        fixture.directory.clone(),
        fixture.scope,
        move |directory, scope, reference, deadline| {
            entered.send(()).expect("actual arrival");
            gate.lock()
                .expect("test gate")
                .recv()
                .expect("release original work");
            inspect(directory, scope, reference, deadline)
        },
    )
    .expect("one actual blocked reader");
    assert!(matches!(
        service.poll(&foreign_id),
        Err(service::ServiceError::Identity)
    ));
    let foreign = MemorySourceReference::new(
        MemoryScope::new(
            fixture.scope.principal(),
            RobotId::new(78).expect("foreign robot"),
        )
        .expect("scope"),
        fixture.reference.task(),
        fixture.reference.kind(),
        fixture.reference.digest(),
        fixture.reference.version(),
        fixture.reference.recorded_at(),
    )
    .expect("typed foreign reference");
    assert!(matches!(
        service.submit(&foreign, None),
        Err(service::ServiceError::Scope)
    ));
    let id = service
        .submit(&fixture.reference, None)
        .expect("actual original work");
    arrival
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("actual active worker");
    service.close();
    assert!(!service.try_join().expect("nonblocking shutdown"));
    assert!(matches!(
        service.submit(&fixture.reference, None),
        Err(service::ServiceError::Closed)
    ));
    release.send(()).expect("release active ordinary call");
    reap_service(&mut service);
    assert!(matches!(
        service.poll(&id),
        Err(service::ServiceError::Closed)
    ));
    service_result(&mut other, &foreign_id).expect("other original result");
    reap_service(&mut other);
}

#[test]
fn source_worker_never_delivers_unread_success_after_original_deadline_or_close() {
    use kinetra_platform::process::MemoryIoBudget;
    let fixture = Fixture::new();
    let mut service = service::Service::spawn(fixture.directory.clone(), fixture.scope)
        .expect("actual ordinary source reader");
    let budget = MemoryIoBudget::new(fixture.reference.task(), at(0)).expect("original budget");
    let id = service
        .submit(&fixture.reference, Some(budget))
        .expect("finite query");
    let fence = service
        .submit(&fixture.reference, None)
        .expect("cold completion fence");
    service_result(&mut service, &fence).expect("later actual source read finished");
    // Polling the later request retained the earlier reply without delivering it.
    let remaining = budget.deadline().saturating_duration_since(Instant::now());
    std::thread::sleep(remaining + std::time::Duration::from_millis(1));
    assert!(matches!(
        service_result(&mut service, &id),
        Err(service::ServiceError::Expired)
    ));
    let first = service
        .submit(&fixture.reference, None)
        .expect("cold source");
    let fence = service
        .submit(&fixture.reference, None)
        .expect("cold completion fence");
    service_result(&mut service, &fence).expect("actual completed source");
    service.close();
    assert!(matches!(
        service_result(&mut service, &first),
        Err(service::ServiceError::Closed)
    ));
    assert_eq!(service.outstanding(), 0);
    reap_service(&mut service);
}
#[test]
fn actual_source_worker_panic_is_persistently_reported_without_fabricated_completion() {
    let fixture = Fixture::new();
    let mut service =
        service::Service::spawn_with(fixture.directory.clone(), fixture.scope, |_, _, _, _| {
            panic!("deliberate ordinary source worker fault")
        })
        .expect("single fault worker");
    let id = service
        .submit(&fixture.reference, None)
        .expect("original actual credit");
    let end = Instant::now() + std::time::Duration::from_secs(5);
    loop {
        match service.try_join() {
            Err(service::ServiceError::Worker) => break,
            Ok(false) => {
                assert!(Instant::now() < end);
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            other => panic!("missing actual worker failure: {other:?}"),
        }
    }
    assert!(matches!(
        service.try_join(),
        Err(service::ServiceError::Worker)
    ));
    assert!(matches!(
        service.poll(&id),
        Err(service::ServiceError::Closed)
    ));
    assert_eq!(service.outstanding(), 0);
    assert!(matches!(
        service.submit(&fixture.reference, None),
        Err(service::ServiceError::Closed)
    ));
}
