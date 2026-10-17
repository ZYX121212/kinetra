//! World Memory public adapter behavior over actual independent Sim sources; no provider claim.
use super::*;
use kinetra_agent::{
    AgentMemoryEpisodeReader, AgentMemoryWorldEpisodeReader, MemoryEpisodeBinding,
    MemoryEpisodeProjection, MemoryWorldEpisodeBinding,
};
use kinetra_core::{
    Device, MemoryConditions, MemoryEvidence, MemoryId, MemoryKind, MemoryQuery, MemoryRetention,
    MemoryRevision, MemorySource, MemorySourceReference, MemorySourceStatus, PrincipalId,
    SessionId, SkillRevision, StateVersion, TaskDeclaration, TaskId, TaskIdentity,
};
use kinetra_protocol::{MemoryArchive, TaskOriginArchive, WorldEpisodeArchive};
use kinetra_runtime::MemoryIndex;
use std::fs::File;
fn retention_time(nanos: u64) -> kinetra_core::Timestamp {
    kinetra_core::Timestamp::from_nanos(
        kinetra_core::ClockDomain::realtime(77).expect("trusted fixture civil clock"),
        nanos,
    )
}
struct Fixture {
    owner: AutonomousSim,
    queries: Queries,
    recording: Recording,
    root: TaskOriginArchive,
    time: u64,
}
impl Fixture {
    fn new() -> Self {
        let owner = owner();
        let queries = queries(&owner);
        let recording = Recording::new(&owner, &queries);
        // The original root is retained before physical motion, independently of later Memory.
        let root = TaskOriginArchive::read_from(
            &mut File::open(recording.directory.join("origin.pb")).expect("independent root"),
        )
        .expect("original root");
        Self {
            owner,
            queries,
            recording,
            root,
            time: 0,
        }
    }
    fn success(&mut self) {
        let outcome = move_to(&mut self.owner, WorldEntityId::from_u128(4), &mut self.time);
        self.recording.step(&self.owner, &outcome);
    }
    fn reference(&self) -> MemorySourceReference {
        self.recording
            .capture
            .context_receipts(&self.owner, self.queries.scope())
            .expect("current independent source")
            .references()[0]
            .source()
    }
    fn bytes(&self) -> Vec<u8> {
        std::fs::read(self.recording.directory.join("step-0.pb"))
            .expect("complete cold World source")
    }
    fn conditions(&self) -> MemoryConditions {
        // Explicit fixed Sim body commissioning, not a body revision inferred from archive bytes.
        MemoryConditions::new(StateVersion::new(1), self.owner.descriptor.revision())
            .expect("commissioned Sim profile")
    }
    fn binding(&self) -> MemoryEpisodeBinding {
        MemoryEpisodeBinding::new(
            self.reference(),
            self.root.runtime_id(),
            self.root.generation(),
            self.conditions(),
            self.owner.device.id(),
            crate::autonomous_sim::setup::verifier().expect("independent physical limits"),
        )
        .expect("original association")
    }
    fn reader(
        &self,
        reference: &MemorySourceReference,
        device: kinetra_core::DeviceId,
        conditions: MemoryConditions,
        profile: WorldMotionProfile,
    ) -> AgentMemoryWorldEpisodeReader {
        AgentMemoryWorldEpisodeReader::new(
            MemoryWorldEpisodeBinding::new(
                MemoryEpisodeBinding::new(
                    *reference,
                    self.root.runtime_id(),
                    self.root.generation(),
                    conditions,
                    device,
                    crate::autonomous_sim::setup::verifier().expect("trusted limits"),
                )
                .expect("binding"),
                profile,
            )
            .expect("World binding"),
        )
    }
    fn project(&self) -> MemoryEpisodeProjection {
        AgentMemoryWorldEpisodeReader::new(
            MemoryWorldEpisodeBinding::new(self.binding(), self.owner.profile)
                .expect("independent World profile"),
        )
        .decode::<4096, 256, 1>(&self.bytes())
        .expect("complete original World and physical replay")
    }
}
#[test]
fn actual_world_experience_cold_memory_reopen_can_be_queried_by_independent_task_without_current_authority()
 {
    let mut fixture = Fixture::new();
    fixture.success();
    let projection = fixture.project();
    assert_eq!(projection.evidence(), MemoryEvidence::VerifiedSuccess);
    assert_eq!(projection.source(), fixture.reference());
    assert!(projection.body().contains("Historical World execution"));
    assert!(
        projection
            .body()
            .contains("not current state or task completion")
    );
    let retention = MemoryRetention::new(retention_time(1), retention_time(3_600_000_000_001))
        .expect("operator retention");
    let record = projection
        .record(
            MemoryId::new(1).expect("memory"),
            MemoryRevision::FIRST,
            at(fixture.time),
            retention,
        )
        .expect("experience record");
    assert_eq!(record.kind(), MemoryKind::Experience);
    let mut index = MemoryIndex::new(fixture.queries.scope());
    index.insert(record.clone()).expect("index experience");
    let archive = MemoryArchive::new(index.snapshot().expect("finite snapshot"));
    let path = fixture.recording.directory.join("experience-memory.pb");
    let mut file = File::create(&path).expect("fixture owned Memory");
    archive.write_to(&mut file).expect("complete Memory");
    file.sync_all().expect("sync");
    drop(file);
    let cold = MemoryArchive::read_from(&mut File::open(path).expect("cold Memory"))
        .expect("strict historical Memory");
    let restored = MemoryIndex::from_snapshot(cold.snapshot());
    let original = fixture.root.declaration();
    let declared = at(fixture.time + 1);
    let next = TaskDeclaration::new(
        TaskIdentity::new(
            TaskId::from_u128(7),
            SessionId::from_u128(8),
            PrincipalId::from_u128(3),
            declared,
            at(fixture.time + 180_000_000_001),
        )
        .expect("independent task"),
        original.goal().clone(),
        original.limits(),
    )
    .expect("task B");
    let mut next_owner = AutonomousSim::new(next.clone()).expect("independent actual Sim B");
    next_owner
        .refresh_world(declared, Duration::from_secs(30))
        .expect("independent current World B");
    let current = next_owner
        .feedback(declared)
        .expect("independent current robot B");
    let query = MemoryQuery::new(
        fixture.queries.scope(),
        next.identity(),
        "World",
        Some(fixture.conditions()),
        Some(retention_time(2)),
    )
    .expect("task B historical query");
    let result = restored.query(&query, &projection).expect("history query");
    assert_eq!(result.hits(), &[&record]);
    assert_eq!(result.hits()[0].sources()[0].task(), original.identity());
    assert_ne!(next.identity(), original.identity());
    assert_eq!(next_owner.retained_steps, 0);
    assert!(!next_owner.goal.visited(WorldEntityId::from_u128(4)));
    assert!(current.velocity().is_stationary());
    assert_ne!(
        current.pose().frame(),
        fixture.owner.profile.control_frame()
    );
    assert_eq!(next_owner.task.declaration(), &next);
    println!(
        "world_memory_projection actual_sim=true original_world_replay=true memory_cold_reopened=true task_b_distinct=true current_robot_world_b=true historical_only=true restored_execution=false provider=none"
    );
}
#[test]
fn world_memory_failure_and_cancellation_are_never_promoted_to_success() {
    let mut failed = Fixture::new();
    let outcome = failed_world_step(&mut failed.owner, &mut failed.time);
    failed.recording.step(&failed.owner, &outcome);
    let projection = failed.project();
    assert_eq!(projection.evidence(), MemoryEvidence::VerifiedFailure);
    assert!(!failed.owner.goal.visited(WorldEntityId::from_u128(4)));
    let mut cancelled = Fixture::new();
    cancelled
        .owner
        .refresh_world(at(0), Duration::from_secs(30))
        .expect("truth");
    let selection = cancelled
        .owner
        .selection(WorldEntityId::from_u128(4), at(0))
        .expect("selection");
    cancelled.owner.start_step(selection, at(0)).expect("child");
    cancelled.owner.tick(at(0)).expect("controller");
    cancelled.owner.cancel(at(20_000_000)).expect("cancel");
    cancelled.time = 20_000_000;
    let outcome = finish(&mut cancelled.owner, &mut cancelled.time);
    cancelled.recording.step(&cancelled.owner, &outcome);
    assert_eq!(cancelled.project().evidence(), MemoryEvidence::Cancelled);
    assert!(!cancelled.owner.goal.visited(WorldEntityId::from_u128(4)));
}
#[test]
fn world_reader_requires_original_digest_version_device_skill_and_profile() {
    let mut fixture = Fixture::new();
    fixture.success();
    let bytes = fixture.bytes();
    let source = fixture.reference();
    let digest = MemorySourceReference::new(
        source.scope(),
        source.task(),
        source.kind(),
        [1; 32],
        source.version(),
        source.recorded_at(),
    )
    .expect("wrong original digest");
    assert!(
        fixture
            .reader(
                &digest,
                fixture.owner.device.id(),
                fixture.conditions(),
                fixture.owner.profile
            )
            .decode::<4096, 256, 1>(&bytes)
            .is_err()
    );
    let version = MemorySourceReference::new(
        source.scope(),
        source.task(),
        source.kind(),
        source.digest(),
        StateVersion::new(2),
        source.recorded_at(),
    )
    .expect("wrong version");
    assert!(
        fixture
            .reader(
                &version,
                fixture.owner.device.id(),
                fixture.conditions(),
                fixture.owner.profile
            )
            .decode::<4096, 256, 1>(&bytes)
            .is_err()
    );
    assert!(
        fixture
            .reader(
                &source,
                kinetra_core::DeviceId::from_u128(99),
                fixture.conditions(),
                fixture.owner.profile
            )
            .decode::<4096, 256, 1>(&bytes)
            .is_err()
    );
    let conditions = MemoryConditions::new(
        StateVersion::new(1),
        SkillRevision::new(2).expect("different skill"),
    )
    .expect("other conditions");
    assert!(
        fixture
            .reader(
                &source,
                fixture.owner.device.id(),
                conditions,
                fixture.owner.profile
            )
            .decode::<4096, 256, 1>(&bytes)
            .is_err()
    );
}
#[test]
fn world_reader_requires_independent_world_profile_and_explicit_world_adapter() {
    let mut fixture = Fixture::new();
    fixture.success();
    let bytes = fixture.bytes();
    let source = fixture.reference();
    let profile = WorldMotionProfile::new(
        FrameId::from_u128(99),
        fixture.owner.profile.minimum_confidence(),
    );
    assert!(
        fixture
            .reader(
                &source,
                fixture.owner.device.id(),
                fixture.conditions(),
                profile
            )
            .decode::<4096, 256, 1>(&bytes)
            .is_err()
    );
    assert!(
        MemoryWorldEpisodeBinding::new(
            fixture.binding(),
            WorldMotionProfile::new(
                FrameId::from_u128(0),
                fixture.owner.profile.minimum_confidence()
            )
        )
        .is_err()
    );
    assert!(
        AgentMemoryEpisodeReader::new(fixture.binding())
            .decode::<4096, 1>(&bytes)
            .is_err(),
        "plain source reader never silently substitutes a World profile"
    );
}
#[test]
fn body_summary_or_current_record_mutation_cannot_claim_verified_world_memory() {
    let mut fixture = Fixture::new();
    fixture.success();
    let projection = fixture.project();
    let retention =
        MemoryRetention::new(retention_time(1), retention_time(1_000_000_001)).expect("retention");
    let record = projection
        .record(
            MemoryId::new(1).expect("id"),
            MemoryRevision::FIRST,
            at(fixture.time),
            retention,
        )
        .expect("record");
    let altered = kinetra_core::MemoryRecord::new(
        record.id(),
        record.revision(),
        record.scope(),
        record.kind(),
        record.created_at(),
        record.retention(),
        record.evidence(),
        record.conditions(),
        "model says success everywhere",
        &["episode"],
        record.sources(),
    )
    .expect("untrusted shape");
    assert_eq!(
        projection.inspect(&projection.source(), &altered),
        MemorySourceStatus::Corrupt
    );
    assert!(
        projection
            .world_selection(&projection.source(), &altered)
            .is_none()
    );
    let mut index = MemoryIndex::new(record.scope());
    index.insert(record).expect("original record");
    let other = MemoryConditions::new(StateVersion::new(2), fixture.owner.descriptor.revision())
        .expect("different body commissioning");
    let query = MemoryQuery::new(
        fixture.queries.scope(),
        fixture.owner.task.declaration().identity(),
        "",
        Some(other),
        Some(retention_time(2)),
    )
    .expect("other body query");
    assert!(
        index
            .query(&query, &projection)
            .expect("conditions filter")
            .hits()
            .is_empty()
    );
}
#[test]
fn valid_foreign_world_history_cannot_join_original_physical_episode_even_with_resealed_digest() {
    let mut fixture = Fixture::new();
    fixture.success();
    let bytes = fixture.bytes();
    let original = WorldEpisodeArchive::<4096, 256, 1>::decode_with_digest(&bytes)
        .expect("original bundle")
        .0;
    let identity = TaskIdentity::new(
        TaskId::from_u128(9),
        SessionId::from_u128(10),
        PrincipalId::from_u128(3),
        at(0),
        at(180_000_000_000),
    )
    .expect("other task");
    let mut foreign = AutonomousSim::new(
        TaskDeclaration::new(
            identity,
            fixture.root.declaration().goal().clone(),
            fixture.root.declaration().limits(),
        )
        .expect("foreign declaration"),
    )
    .expect("foreign Sim");
    foreign
        .refresh_world(at(0), Duration::from_secs(30))
        .expect("independent foreign World");
    let source_events = foreign.source.events().copied().collect::<Vec<_>>();
    let binding =
        MemoryWorldEpisodeBinding::new(fixture.binding(), fixture.owner.profile).expect("binding");
    assert!(
        MemoryEpisodeProjection::from_world_events(
            binding,
            original.execution().events(),
            &source_events
        )
        .is_err()
    );
    let source = kinetra_protocol::WorldSourceArchive::<256>::new(
        fixture.root.runtime_id(),
        fixture.root.generation(),
        source_events.clone(),
        source_events.len() as u64,
    )
    .expect("resealed foreign source");
    let physical = kinetra_protocol::EpisodeArchive::<4096, 1>::decode_with_digest(
        &original.execution().encode().expect("physical"),
    )
    .expect("physical member")
    .0;
    let resealed = WorldEpisodeArchive::new(physical, source)
        .expect("structurally valid join")
        .encode()
        .expect("canonical resealed file");
    let (_, digest) = WorldEpisodeArchive::<4096, 256, 1>::decode_with_digest(&resealed)
        .expect("structurally valid bytes");
    let expected = fixture.reference();
    let mistaken = MemorySourceReference::new(
        expected.scope(),
        expected.task(),
        expected.kind(),
        digest,
        expected.version(),
        expected.recorded_at(),
    )
    .expect("binding with resealed digest alone");
    let original_binding = MemoryEpisodeBinding::new(
        mistaken,
        fixture.root.runtime_id(),
        fixture.root.generation(),
        fixture.conditions(),
        fixture.owner.device.id(),
        crate::autonomous_sim::setup::verifier().expect("independent limits"),
    )
    .expect("binding");
    let reader = AgentMemoryWorldEpisodeReader::new(
        MemoryWorldEpisodeBinding::new(original_binding, fixture.owner.profile)
            .expect("World binding"),
    );
    assert!(
        reader.decode::<4096, 256, 1>(&resealed).is_err(),
        "digest equality does not prove World/physical semantic agreement"
    );
}

fn io_receipt(
    service: &mut kinetra_platform::process::MemoryIoService,
    id: kinetra_platform::process::MemoryIoId,
) -> Result<kinetra_platform::process::MemoryIoValue, kinetra_platform::process::MemoryIoError> {
    use kinetra_platform::process::MemoryIoPoll;
    let end = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if let MemoryIoPoll::Complete(receipt) = service.try_poll(id)? {
            assert_eq!(receipt.id(), id);
            return receipt.into_result();
        }
        assert!(
            std::time::Instant::now() < end,
            "actual ordinary worker receipt"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}
#[test]
fn actual_world_source_is_recaptured_on_ordinary_io_worker_and_missing_changed_sources_are_unavailable()
 {
    use kinetra_platform::process::{
        MemoryArchiveStore, MemoryIoBudget, MemoryIoConfig, MemoryIoError, MemoryIoOpen,
        MemoryIoOperation, MemoryIoSource, MemoryIoValue, spawn_memory_io,
    };
    let mut fixture = Fixture::new();
    fixture.success();
    let source = fixture.reference();
    let bytes = fixture.bytes();
    let scope = fixture.queries.scope();
    let directory = fixture
        .recording
        .directory
        .canonicalize()
        .expect("operator canonical private directory");
    let snapshot = kinetra_core::MemorySnapshot::new(scope, MemoryRevision::FIRST, &[], &[])
        .expect("explicit fixture repository");
    drop(MemoryArchiveStore::create(&directory, &snapshot).expect("closed original store"));
    let config = MemoryIoConfig::new(
        directory.clone(),
        scope,
        MemoryIoOpen::Existing,
        vec![
            MemoryIoSource::world(source, directory.clone(), "step-0.pb".into())
                .expect("trusted original World association"),
        ],
    )
    .expect("bounded operator catalog");
    let next = TaskIdentity::new(
        TaskId::from_u128(21),
        SessionId::from_u128(22),
        scope.principal(),
        at(fixture.time),
        at(fixture.time + 180_000_000_000),
    )
    .expect("independent querying task");
    let budget = || {
        MemoryIoBudget::new(next, at(fixture.time))
            .expect("original task and independent wall deadline")
    };
    let (mut service, startup, mut worker) =
        spawn_memory_io(config, budget()).expect("ordinary worker");
    assert!(matches!(
        io_receipt(&mut service, startup),
        Ok(MemoryIoValue::Loaded { .. })
    ));
    let id = service
        .try_submit(budget(), MemoryIoOperation::Source(source))
        .expect("source request");
    let Ok(MemoryIoValue::Source {
        reference,
        bytes: captured,
    }) = io_receipt(&mut service, id)
    else {
        panic!("complete original World IO")
    };
    assert_eq!(reference, source);
    assert_eq!(captured, bytes);
    let projection = AgentMemoryWorldEpisodeReader::new(
        MemoryWorldEpisodeBinding::new(fixture.binding(), fixture.owner.profile)
            .expect("independent profile"),
    )
    .decode::<4096, 256, 1>(&captured)
    .expect("independent source and physics replay");
    assert_eq!(projection.evidence(), MemoryEvidence::VerifiedSuccess);
    let path = fixture.recording.directory.join("step-0.pb");
    std::fs::write(&path, b"changed closed source").expect("actual changed bytes");
    let id = service
        .try_submit(budget(), MemoryIoOperation::Source(source))
        .expect("recapture changed source");
    assert!(matches!(
        io_receipt(&mut service, id),
        Err(MemoryIoError::SourceChanged)
    ));
    std::fs::remove_file(&path).expect("actual deletion");
    let id = service
        .try_submit(budget(), MemoryIoOperation::Source(source))
        .expect("recapture missing source");
    assert!(matches!(
        io_receipt(&mut service, id),
        Err(MemoryIoError::SourceMissing)
    ));
    service.close();
    let end = std::time::Instant::now() + Duration::from_secs(5);
    while !worker.try_join().expect("actual worker termination") {
        assert!(std::time::Instant::now() < end);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(service.outstanding(), 0);
    assert_ne!(source.task(), next);
    println!(
        "world_memory_io actual_sim=true ordinary_io_worker=true original_world_replay=true task_b_distinct=true changed=unavailable deleted=missing outstanding=0 provider=none"
    );
}

#[test]
fn actual_sim_agent_query_pins_all_io_substeps_and_late_completion_stays_charged() {
    use kinetra_agent::{
        AgentMemoryQueries, AgentMemorySnapshot, AgentMemoryUnavailable, AgentMemoryView,
    };
    use kinetra_platform::process::{
        MemoryArchiveStore, MemoryIoBudget, MemoryIoConfig, MemoryIoOpen, MemoryIoOperation,
        MemoryIoValue, spawn_memory_io,
    };
    let mut fixture = Fixture::new();
    let original = fixture.owner.task.declaration().clone();
    let scope = fixture.queries.scope();
    let snapshot = kinetra_core::MemorySnapshot::new(scope, MemoryRevision::FIRST, &[], &[])
        .expect("explicit repository");
    let directory = fixture
        .recording
        .directory
        .canonicalize()
        .expect("canonical private directory");
    drop(MemoryArchiveStore::create(&directory, &snapshot).expect("closed original store"));
    let queries = AgentMemoryQueries::new(scope, original.clone()).expect("original facade");
    let conditions = fixture.conditions();
    let read = queries
        .begin(&mut fixture.owner.task, "World", Some(conditions), at(0))
        .expect("one charged query");
    let task_deadline = read.deadline();
    let wall_deadline = read.wall_deadline();
    let budget = || {
        MemoryIoBudget::within_query(original.identity(), at(0), task_deadline, wall_deadline)
            .expect("same original query deadline")
    };
    let config = MemoryIoConfig::new(directory, scope, MemoryIoOpen::Existing, vec![])
        .expect("operator catalog");
    let (mut service, startup, mut worker) =
        spawn_memory_io(config, budget()).expect("ordinary IO worker");
    assert!(matches!(
        io_receipt(&mut service, startup),
        Ok(MemoryIoValue::Loaded { .. })
    ));
    let id = service
        .try_submit(budget(), MemoryIoOperation::Load)
        .expect("second IO substep");
    let Ok(MemoryIoValue::Loaded {
        snapshot: loaded, ..
    }) = io_receipt(&mut service, id)
    else {
        panic!("current repository reload")
    };
    let view = AgentMemorySnapshot::new(&loaded);
    let result = queries
        .finish(
            read,
            &fixture.owner.task,
            AgentMemoryView::Ready {
                snapshot: &view,
                sources: &MissingSource,
                conditions: Some(conditions),
                retention_now: Some(retention_time(2)),
            },
            at(0),
        )
        .expect("original query completes");
    assert_eq!(result.query_ordinal(), 1);
    assert!(result.hits().is_empty());
    let late = queries
        .begin(&mut fixture.owner.task, "World", Some(conditions), at(0))
        .expect("second charged query");
    std::thread::sleep(Duration::from_millis(110));
    assert!(
        MemoryIoBudget::within_query(
            original.identity(),
            at(0),
            late.deadline(),
            late.wall_deadline()
        )
        .is_err()
    );
    assert!(
        queries
            .finish(
                late,
                &fixture.owner.task,
                AgentMemoryView::Unavailable(AgentMemoryUnavailable::Source),
                at(0)
            )
            .is_err()
    );
    assert_eq!(fixture.owner.task.memory_queries_used(), 2);
    assert_eq!(fixture.owner.task.declaration(), &original);
    assert_eq!(fixture.owner.retained_steps, 0);
    service.close();
    let end = std::time::Instant::now() + Duration::from_secs(5);
    while !worker.try_join().expect("actual worker exit") {
        assert!(std::time::Instant::now() < end);
        std::thread::sleep(Duration::from_millis(1));
    }
    println!(
        "world_memory_query_deadline actual_sim=true original_agent_admission=true shared_io_deadline=true query_charge=2 late_result=rejected original_task_unchanged=true motions=0 provider=none"
    );
}

struct MissingSource;
impl MemorySource for MissingSource {
    fn inspect(
        &self,
        _source: &MemorySourceReference,
        _record: &kinetra_core::MemoryRecord,
    ) -> MemorySourceStatus {
        MemorySourceStatus::Missing
    }
}

#[test]
fn automatic_experience_export_refuses_a_session_without_original_close() {
    let mut fixture = Fixture::new();
    fixture.success();
    let retention = MemoryRetention::new(retention_time(1), retention_time(1_000_000_001))
        .expect("explicit retention");
    assert!(
        fixture
            .recording
            .capture
            .export_sim_experience(&fixture.owner, retention)
            .is_err()
    );
    assert!(!fixture.recording.directory.join("memory.archive").exists());
}

#[path = "world_memory_conflict_tests.rs"]
mod conflict;

#[test]
fn world_correction_factory_refuses_stale_reused_fabricated_and_unchanged_geometry() {
    let mut fixture = Fixture::new();
    let outcome = failed_world_step(&mut fixture.owner, &mut fixture.time);
    fixture.recording.step(&fixture.owner, &outcome);
    let original = fixture.project();
    let record = original
        .record(
            MemoryId::new(12).expect("memory"),
            MemoryRevision::FIRST,
            at(fixture.time),
            MemoryRetention::new(retention_time(1), retention_time(1_000_000_001))
                .expect("retention"),
        )
        .expect("independently projected original");
    assert!(matches!(
        original.corrected_world_record(
            &original,
            &record,
            MemoryRevision::new(2).expect("stale revision")
        ),
        Err(kinetra_runtime::MemoryEpisodeError::CorrectionRevision)
    ));
    assert!(matches!(
        original.corrected_world_record(&original, &record, MemoryRevision::FIRST),
        Err(kinetra_runtime::MemoryEpisodeError::NewEvidenceRequired)
    ));
    let fabricated = kinetra_core::MemoryRecord::new(
        record.id(),
        record.revision(),
        record.scope(),
        record.kind(),
        record.created_at(),
        record.retention(),
        record.evidence(),
        record.conditions(),
        "model-supplied old fact",
        &["episode", "world", "experience"],
        record.sources(),
    )
    .expect("valid shape, false historical facts");
    assert!(matches!(
        original.corrected_world_record(&original, &fabricated, MemoryRevision::FIRST),
        Err(kinetra_runtime::MemoryEpisodeError::Binding)
    ));
    fixture.time += 20_000_000;
    fixture.success();
    let captured = fixture
        .recording
        .capture
        .context_receipts(&fixture.owner, fixture.queries.scope())
        .expect("both complete original sources");
    let reference = captured.references()[1].source();
    let bytes = std::fs::read(fixture.recording.directory.join("step-1.pb"))
        .expect("complete new physical source");
    let unchanged = fixture
        .reader(
            &reference,
            fixture.owner.device.id(),
            fixture.conditions(),
            fixture.owner.profile,
        )
        .decode::<4096, 256, 1>(&bytes)
        .expect("independent new replay");
    assert_ne!(unchanged.source(), original.source());
    assert!(matches!(
        unchanged.corrected_world_record(&original, &record, MemoryRevision::FIRST),
        Err(kinetra_runtime::MemoryEpisodeError::NewEvidenceRequired)
    ));
    println!(
        "memory_world_correction_factory actual_sim=true complete_original_replay=true stale_revision=refused reused_source=refused fabricated_record=refused unchanged_geometry=refused provider=none"
    );
}
