//! Actual Sim facts plus ordinary repository/captured-view tests; no provider or model calls.
use super::*;
use kinetra_core::*;
use kinetra_platform::process::MemoryArchiveStore;
use kinetra_runtime::{
    ContextAssembler, ContextAssemblyInput, ContextMemoryInput, ContextMemoryReadView, MemoryIndex,
    MemoryTaskError, MemoryTaskProjection,
};
use std::{cell::Cell, fs, os::unix::fs::DirBuilderExt};

fn projection(
    fixture: &Fixture,
    records: &[TaskReplayRecord],
    physical: &[WorldChildOutcome],
) -> MemoryTaskProjection {
    let original = fixture.progress_source(records);
    let source = MemorySourceReference::new(
        original.scope(),
        original.task(),
        original.kind(),
        [u8::try_from(records.len() + 1).expect("bounded test digest"); 32],
        original.version(),
        original.recorded_at(),
    )
    .expect("independent test assertion, not byte authentication");
    fixture
        .progress(&source, records, physical)
        .expect("original independent replay")
}
fn retention() -> MemoryRetention {
    let now = Timestamp::from_nanos(ClockDomain::realtime(1).expect("clock"), 1);
    MemoryRetention::new(
        now,
        now.checked_add(Duration::from_secs(86400)).expect("end"),
    )
    .expect("retention")
}
fn fixture() -> Fixture {
    let mut owner = owner();
    let home = owner.goal.home_anchor().clone();
    let mut time = 0;
    let physical = [5, 4]
        .map(|id| move_to(&mut owner, WorldEntityId::from_u128(id), &mut time))
        .to_vec();
    let records = owner
        .task
        .journal()
        .records()
        .map(TaskReplayRecord::from)
        .collect();
    Fixture {
        owner,
        home,
        physical,
        records,
    }
}
struct Checks<'a> {
    facts: &'a MemoryTaskProjection,
    calls: Cell<usize>,
}
impl MemorySource for Checks<'_> {
    fn inspect(
        &self,
        reference: &MemorySourceReference,
        record: &MemoryRecord,
    ) -> MemorySourceStatus {
        self.calls.set(self.calls.get() + 1);
        self.facts.inspect(reference, record)
    }
}
impl ContextReceiptSource for Checks<'_> {
    fn inspect(&self, _: &ContextReceiptReference) -> MemorySourceStatus {
        MemorySourceStatus::Unchecked
    }
}
fn old_context(
    fixture: &mut Fixture,
    original: &MemoryRecord,
    loaded: MemoryRevision,
    current: &MemoryIndex,
    facts: &MemoryTaskProjection,
    at: Timestamp,
) -> ContextPacket {
    let query = MemoryQuery::new(
        original.scope(),
        original.sources()[0].task(),
        "task-progress-v1",
        None,
        Some(retention().anchor()),
    )
    .expect("old query");
    let checks = Checks {
        facts,
        calls: Cell::new(0),
    };
    let input = ContextAssemblyInput {
        id: ContextId::new(123).expect("context"),
        conditions: None,
        retention_now: Some(retention().anchor()),
        control_frame: fixture.home.state().pose().frame(),
        minimum_confidence: WorldEntityConfidence::new(1.0).expect("threshold"),
        scene_revision: WorldSceneRevision::new(1),
        robot: None,
        world: &[],
        capabilities: &[],
        receipts: &[],
        receipt_sources: &checks,
        bulk: &[],
        conflicts: &[],
        memory: ContextMemoryInput::Read(ContextMemoryReadView {
            charge: ContextMemoryCharge::new(1, 3).expect("original query charge"),
            query: &query,
            reference: ContextRecordReference::new(
                CorrelationId::new(12).expect("cause"),
                1,
                [12; 32],
            )
            .expect("original query assertion"),
            queried_at: at,
            loaded_generation: loaded,
            hits: std::slice::from_ref(original),
            omitted: 0,
            exclusions: MemoryExclusions::default(),
            current,
            sources: &checks,
        }),
    };
    let assembler =
        ContextAssembler::new(fixture.owner.task.declaration().clone(), original.scope())
            .expect("same live owner");
    let packet = assembler
        .assemble(&mut fixture.owner.task, input, at)
        .expect("current snapshot recheck");
    assert_eq!(
        checks.calls.get(),
        0,
        "old revision is excluded before source inspection"
    );
    packet
}
#[test]
fn task_progress_update_keeps_initial_identity_time_retention_and_withdraws_old_context_after_cold_reopen()
 {
    let mut fixture = fixture();
    let first = projection(&fixture, &fixture.records[..5], &fixture.physical[..1]);
    let original = first
        .record(MemoryId::new(90).expect("id"), retention())
        .expect("initial prefix");
    let mut index = MemoryIndex::new(original.scope());
    index.insert(original.clone()).expect("first insertion");
    let loaded = index.generation();
    let now = fixture
        .records
        .last()
        .expect("original time")
        .recorded_at()
        .checked_add(Duration::from_nanos(1))
        .expect("next original work");
    drop(
        fixture
            .owner
            .task
            .reserve_memory_read(now)
            .expect("one original charged query"),
    );
    let second = projection(&fixture, &fixture.records, &fixture.physical)
        .extend_world_history(&first)
        .expect("strict extension");
    let replacement = second
        .corrected_progress_record(&first, &original, MemoryRevision::FIRST)
        .expect("revision two");
    index
        .correct(original.revision(), replacement.clone())
        .expect("same ID update");
    let current_records = fixture
        .owner
        .task
        .journal()
        .records()
        .map(TaskReplayRecord::from)
        .collect::<Vec<_>>();
    let third = projection(&fixture, &current_records, &fixture.physical)
        .extend_world_history(&second)
        .expect("charged query extends original history");
    let latest = third
        .corrected_progress_record(&second, &replacement, replacement.revision())
        .expect("revision three");
    index
        .correct(replacement.revision(), latest.clone())
        .expect("current update");
    assert_eq!(latest.id(), original.id());
    assert_eq!(latest.created_at(), original.created_at());
    assert_eq!(latest.retention(), original.retention());
    assert_eq!(latest.kind(), original.kind());
    assert_eq!(latest.revision().get(), 3);
    assert_eq!(latest.sources().len(), 2);
    assert_eq!(latest.sources()[0], original.sources()[0]);
    for reference in latest.sources() {
        assert_eq!(
            third.inspect(reference, &latest),
            MemorySourceStatus::Verified
        );
    }
    assert_eq!(
        first.inspect(&original.sources()[0], &latest),
        MemorySourceStatus::Corrupt
    );
    assert_eq!(original.revision(), MemoryRevision::FIRST);
    assert!(
        original
            .body()
            .contains("00000000000000000000000000000004,]; final_return_confirmed=false")
    );
    let cold = cold_publish(&original, loaded, &index);
    let query = MemoryQuery::new(
        original.scope(),
        original.sources()[0].task(),
        "task-progress-v1",
        None,
        Some(retention().anchor()),
    )
    .expect("query");
    let result = cold
        .query(&query, &third)
        .expect("current verified sources");
    assert_eq!(result.hits(), &[&latest]);
    let packet = old_context(&mut fixture, &original, loaded, &cold, &third, now);
    assert!(matches!(
        packet.memory().entries(),
        [ContextMemoryEntry::Excluded {
            reason: ContextMemoryExclusion::WithdrawnOrChanged,
            ..
        }]
    ));
    assert_eq!(
        packet.memory().checked_generation(),
        Some(cold.generation())
    );
    assert_eq!(fixture.owner.task.used(TaskWorkKind::MotionAttempt), 2);
    assert_eq!(fixture.owner.task.used(TaskWorkKind::StateQuery), 4);
    println!(
        "task_progress_update actual_sim=true revisions=3 initial_source_retained=true creation_retention_unchanged=true current_query_exact=true cold_reopened=true old_context_withdrawn=true original_charge=true no_new_motion=true provider=none"
    );
}

fn cold_publish(
    original: &MemoryRecord,
    loaded: MemoryRevision,
    index: &MemoryIndex,
) -> MemoryIndex {
    let directory = std::env::temp_dir().join(format!(
        "kinetra-task-progress-update-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("civil clock")
            .as_nanos()
    ));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&directory)
        .expect("private test repository");
    let directory = directory.canonicalize().expect("canonical private fixture");
    let mut initial = MemoryIndex::new(original.scope());
    initial.insert(original.clone()).expect("initial");
    let mut store = MemoryArchiveStore::create(&directory, &initial.snapshot().expect("snapshot"))
        .expect("sole writer");
    store
        .publish(loaded, &index.snapshot().expect("current snapshot"))
        .expect("atomic version publication");
    assert!(
        store
            .publish(loaded, &index.snapshot().expect("same current snapshot"))
            .is_err(),
        "stale generation refused"
    );
    drop(store);
    let store =
        MemoryArchiveStore::open(&directory, original.scope()).expect("independent cold writer");
    let snapshot = store.load().expect("cold revision three");
    assert_eq!(snapshot, index.snapshot().expect("expected"));
    let cold = MemoryIndex::from_snapshot(&snapshot);
    drop(store);
    fs::remove_dir_all(directory).expect("remove only owned fixture");
    cold
}

#[test]
fn task_progress_update_refuses_reused_evidence_changed_prefix_and_forged_previous_record() {
    let fixture = fixture();
    let first = projection(&fixture, &fixture.records[..5], &fixture.physical[..1]);
    let raw = projection(&fixture, &fixture.records, &fixture.physical);
    let current = raw
        .extend_world_history(&first)
        .expect("anchored extension");
    let record = first
        .record(MemoryId::new(91).expect("id"), retention())
        .expect("original");
    assert!(matches!(
        raw.corrected_progress_record(&first, &record, record.revision()),
        Err(MemoryTaskError::Binding)
    ));
    assert!(matches!(
        current.corrected_progress_record(&first, &record, record.revision().next().expect("next")),
        Err(MemoryTaskError::RevisionConflict)
    ));
    assert!(matches!(
        forged_record(&record, record.body(), MemoryEvidence::VerifiedSuccess),
        Err(MemoryContractError::InvalidEvidence)
    ));
    let forged = forged_record(
        &record,
        &(record.body().to_owned() + " forged goal success"),
        MemoryEvidence::RecordedFact,
    )
    .expect("syntactically valid changed body");
    assert!(matches!(
        current.corrected_progress_record(&first, &forged, record.revision()),
        Err(MemoryTaskError::Binding)
    ));
    assert!(matches!(
        first.extend_world_history(&first),
        Err(MemoryTaskError::NewEvidenceRequired)
    ));
    let original_source = fixture.progress_source(&fixture.records[..5]);
    let reused = MemorySourceReference::new(
        record.scope(),
        original_source.task(),
        MemorySourceKind::Task,
        record.sources()[0].digest(),
        StateVersion::new(1),
        fixture.records.last().expect("time").recorded_at(),
    )
    .expect("untrusted reused digest");
    let reused = fixture
        .progress(&reused, &fixture.records, &fixture.physical)
        .expect("causal replay alone cannot authenticate digest");
    assert!(matches!(
        reused.extend_world_history(&first),
        Err(MemoryTaskError::NewEvidenceRequired)
    ));
    let mut changed = fixture.records.clone();
    let mut seen = false;
    for record in &mut changed {
        if let TaskTransition::WorkReserved {
            kind: TaskWorkKind::StateQuery,
            ordinal,
        } = record.transition()
        {
            let transition = if seen {
                TaskTransition::WorkReserved {
                    kind: TaskWorkKind::StateQuery,
                    ordinal: ordinal - 1,
                }
            } else {
                seen = true;
                TaskTransition::WorkReserved {
                    kind: TaskWorkKind::ModelCall,
                    ordinal: 1,
                }
            };
            *record = TaskReplayRecord::new(record.sequence(), record.recorded_at(), transition);
        }
    }
    let changed = projection(&fixture, &changed, &fixture.physical);
    assert!(
        matches!(
            changed.extend_world_history(&first),
            Err(MemoryTaskError::PrefixChanged)
        ),
        "new history is internally valid but rewrites the original charged prefix"
    );
    assert!(first.extend_world_history(&current).is_err());
    println!(
        "task_progress_update_fault actual_sim=true unanchored=refused stale_revision=refused forged_success=refused reused_digest=refused internally_valid_rewritten_prefix=refused rollback=refused provider=none"
    );
}

#[test]
fn task_progress_update_refuses_changed_original_declaration_home_configuration_and_scope() {
    let fixture = fixture();
    let first = projection(&fixture, &fixture.records[..5], &fixture.physical[..1]);
    let original = fixture.owner.task.declaration();
    let changed = TaskDeclaration::new(
        original.identity(),
        VisitAndReturnGoal::new(
            &[WorldEntityId::from_u128(5), WorldEntityId::from_u128(4)],
            original.goal().home(),
        )
        .expect("changed source order"),
        original.limits(),
    )
    .expect("same identity, different complete declaration");
    let mut home = fixture.home.clone();
    home = StateSnapshot::new(
        *home.state(),
        StateVersion::new(home.version().get() + 1),
        home.source(),
        home.observed_at(),
        home.valid_until(),
    )
    .expect("changed original measured metadata");
    let config = VisitGoalConfig::new(
        MotionVerificationConfig::new(0.02, 0.02, 0.02, 0.02).expect("different tolerances"),
        Duration::from_millis(100),
    )
    .expect("original age");
    let normal = VisitGoalConfig::new(
        MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01).expect("original tolerances"),
        Duration::from_millis(100),
    )
    .expect("original age");
    for (declaration, anchor, limits) in [
        (&changed, &fixture.home, normal),
        (original, &home, normal),
        (original, &fixture.home, config),
    ] {
        let context = kinetra_runtime::TaskReplayWorldContext::new(
            declaration,
            anchor,
            &fixture.owner.capabilities,
            &fixture.owner.profile,
            limits,
        );
        let input =
            TaskReplayInput::new(declaration, &fixture.records, fixture.records.len(), false)
                .expect("complete input");
        let raw = MemoryTaskProjection::from_world_history(
            fixture.progress_source(&fixture.records),
            context,
            input,
            &fixture.physical,
        )
        .expect("individually valid alternate reconstruction");
        assert!(matches!(
            raw.extend_world_history(&first),
            Err(MemoryTaskError::PrefixChanged)
        ));
    }
    println!(
        "task_progress_update_binding actual_sim=true complete_declaration=retained home_metadata=retained verification_config=retained provider=none"
    );
}
#[test]
fn task_progress_update_refuses_foreign_robot_schema_and_declaration_only_sources() {
    let fixture = fixture();
    let first = projection(&fixture, &fixture.records[..5], &fixture.physical[..1]);
    let original = fixture.owner.task.declaration();
    for (scope, version) in [
        (
            MemoryScope::new(
                original.identity().principal(),
                RobotId::new(88).expect("foreign robot"),
            )
            .expect("scope"),
            1,
        ),
        (
            first
                .record(MemoryId::new(92).expect("id"), retention())
                .expect("record")
                .scope(),
            2,
        ),
    ] {
        let s = fixture.progress_source(&fixture.records);
        let source = MemorySourceReference::new(
            scope,
            s.task(),
            s.kind(),
            s.digest(),
            StateVersion::new(version),
            s.recorded_at(),
        )
        .expect("alternate assertion");
        let raw = fixture
            .progress(&source, &fixture.records, &fixture.physical)
            .expect("valid own-context projection");
        assert!(matches!(
            raw.extend_world_history(&first),
            Err(MemoryTaskError::Binding)
        ));
    }
    let source = MemorySourceReference::new(
        first
            .record(MemoryId::new(93).expect("id"), retention())
            .expect("record")
            .scope(),
        original.identity(),
        MemorySourceKind::Task,
        [91; 32],
        StateVersion::new(1),
        original.identity().declared_at(),
    )
    .expect("declaration source");
    let declaration =
        MemoryTaskProjection::from_declaration(source, original).expect("declaration only");
    assert!(matches!(
        first.extend_world_history(&declaration),
        Err(MemoryTaskError::ProgressRequired)
    ));
    println!(
        "task_progress_update_scope actual_sim=true robot_scope=retained schema=retained declaration_not_progress=true provider=none"
    );
}

fn forged_record(
    record: &MemoryRecord,
    body: &str,
    evidence: MemoryEvidence,
) -> Result<MemoryRecord, MemoryContractError> {
    MemoryRecord::new(
        record.id(),
        record.revision(),
        record.scope(),
        record.kind(),
        record.created_at(),
        record.retention(),
        evidence,
        None,
        body,
        &["task-progress-v1"],
        record.sources(),
    )
}

struct MissingAnchor<'a> {
    facts: &'a MemoryTaskProjection,
    anchor: &'a MemorySourceReference,
}
impl MemorySource for MissingAnchor<'_> {
    fn inspect(&self, source: &MemorySourceReference, record: &MemoryRecord) -> MemorySourceStatus {
        if source == self.anchor {
            MemorySourceStatus::Missing
        } else {
            self.facts.inspect(source, record)
        }
    }
}
#[test]
fn task_progress_update_reconstruction_keeps_first_source_required_with_equal_time_new_work() {
    let mut fixture = fixture();
    let first = projection(&fixture, &fixture.records[..5], &fixture.physical[..1]);
    let second = projection(&fixture, &fixture.records, &fixture.physical);
    let last_at = fixture
        .records
        .last()
        .expect("original latest time")
        .recorded_at();
    drop(
        fixture
            .owner
            .task
            .reserve_memory_read(last_at)
            .expect("new accepted work at same clock instant"),
    );
    let records = fixture
        .owner
        .task
        .journal()
        .records()
        .map(TaskReplayRecord::from)
        .collect::<Vec<_>>();
    let third = projection(&fixture, &records, &fixture.physical)
        .extend_world_history(&second)
        .expect("new work does not require invented elapsed time");
    let original = second
        .record(MemoryId::new(94).expect("id"), retention())
        .expect("first published prefix");
    let replacement = third
        .corrected_progress_record(&second, &original, original.revision())
        .expect("equal-time update");
    assert_eq!(
        replacement.sources()[0].recorded_at(),
        replacement.sources()[1].recorded_at()
    );
    let cold_first = projection(&fixture, &fixture.records, &fixture.physical);
    let cold_latest = projection(&fixture, &records, &fixture.physical)
        .extend_world_history(&cold_first)
        .expect("independent original prefixes reconstructed");
    let mut index = MemoryIndex::new(original.scope());
    index.insert(original.clone()).expect("first");
    index
        .correct(original.revision(), replacement.clone())
        .expect("latest");
    let query = MemoryQuery::new(
        original.scope(),
        original.sources()[0].task(),
        "task-progress-v1",
        None,
        Some(retention().anchor()),
    )
    .expect("query");
    assert_eq!(
        index
            .query(&query, &cold_latest)
            .expect("both proofs")
            .hits(),
        &[&replacement]
    );
    let missing = MissingAnchor {
        facts: &cold_latest,
        anchor: &replacement.sources()[0],
    };
    let result = index
        .query(&query, &missing)
        .expect("explicit unavailable source");
    assert!(result.hits().is_empty());
    assert_eq!(result.exclusions().source_missing, 1);
    assert!(first.extend_world_history(&cold_latest).is_err());
    println!(
        "task_progress_update_sources actual_sim=true cold_prefix_reconstruction=true equal_time_new_work=true first_source_required=true missing_anchor=excluded no_refund=true provider=none"
    );
}
