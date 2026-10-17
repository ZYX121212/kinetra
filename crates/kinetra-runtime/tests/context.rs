//! Captured-view fault fixtures; not a real model, physical learning or IO commissioning.
use kinetra_core::*;
use kinetra_runtime::*;
use std::{cell::Cell, time::Duration};
fn at(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(1).expect("epoch"), n)
}
fn wall(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::realtime(2).expect("civil epoch"), n)
}
fn scope() -> MemoryScope {
    MemoryScope::new(PrincipalId::from_u128(3), RobotId::new(1).expect("robot")).expect("scope")
}
fn declaration(queries: u16) -> TaskDeclaration {
    TaskDeclaration::new(
        TaskIdentity::new(
            TaskId::from_u128(20),
            SessionId::from_u128(21),
            scope().principal(),
            at(0),
            at(1_000_000_000),
        )
        .expect("identity"),
        VisitAndReturnGoal::new(&[WorldEntityId::from_u128(4)], WorldEntityId::from_u128(5))
            .expect("goal"),
        TaskLimits::new(6, 2, 24, queries).expect("limits"),
    )
    .expect("task")
}
fn owner() -> TaskPlanCoordinator<WorldMotionIntent> {
    TaskPlanCoordinator::new(declaration(128))
}
fn assembler() -> ContextAssembler {
    ContextAssembler::new(declaration(128), scope()).expect("trusted binding")
}
fn conditions(version: u64) -> MemoryConditions {
    MemoryConditions::new(
        StateVersion::new(version),
        SkillRevision::new(1).expect("skill"),
    )
    .expect("body")
}
struct Sources {
    status: MemorySourceStatus,
    calls: Cell<usize>,
    delay: Duration,
}
impl Sources {
    fn checked() -> Self {
        Self {
            status: MemorySourceStatus::Verified,
            calls: Cell::new(0),
            delay: Duration::ZERO,
        }
    }
}
impl MemorySource for Sources {
    fn inspect(&self, _: &MemorySourceReference, _: &MemoryRecord) -> MemorySourceStatus {
        self.calls.set(self.calls.get() + 1);
        if !self.delay.is_zero() {
            std::thread::sleep(self.delay);
        }
        self.status
    }
}
impl ContextReceiptSource for Sources {
    fn inspect(&self, _: &ContextReceiptReference) -> MemorySourceStatus {
        self.calls.set(self.calls.get() + 1);
        self.status
    }
}
fn input(id: u128, sources: &Sources) -> ContextAssemblyInput<'_> {
    ContextAssemblyInput {
        id: ContextId::new(id).expect("cause"),
        conditions: Some(conditions(1)),
        retention_now: Some(wall(50)),
        control_frame: FrameId::from_u128(1),
        minimum_confidence: WorldEntityConfidence::new(0.8).expect("threshold"),
        scene_revision: WorldSceneRevision::new(2),
        robot: None,
        world: &[],
        capabilities: &[],
        receipts: &[],
        receipt_sources: sources,
        bulk: &[],
        memory: ContextMemoryInput::NotRequested,
        conflicts: &[],
    }
}
fn selection(id: u128, until: u64) -> WorldEntitySelection {
    WorldEntitySelection::new(
        WorldEntityRecord::new(
            WorldEntityId::from_u128(id),
            WorldEntityClass::Landmark,
            WorldEntityGeometry::point(
                PlanarPose::new(FrameId::from_u128(1), 0.0, 0.0, 0.0).expect("geometry"),
            ),
            WorldEntityConfidence::new(1.0).expect("confidence"),
            StateVersion::new(2),
            StateSourceId::from_u128(9),
            at(0),
            at(until),
        )
        .expect("record"),
        WorldSceneRevision::new(2),
    )
}
fn record(revision: u64, digest: u8, body: &str) -> MemoryRecord {
    let origin = TaskIdentity::new(
        TaskId::from_u128(10),
        SessionId::from_u128(11),
        scope().principal(),
        at(0),
        at(1_000_000_000),
    )
    .expect("task A");
    let source = MemorySourceReference::new(
        scope(),
        origin,
        MemorySourceKind::Task,
        [digest; 32],
        StateVersion::new(revision),
        at(1),
    )
    .expect("controlled original source");
    MemoryRecord::new(
        MemoryId::new(1).expect("id"),
        MemoryRevision::new(revision).expect("revision"),
        scope(),
        MemoryKind::Knowledge,
        at(2),
        MemoryRetention::new(wall(0), wall(100)).expect("retention"),
        MemoryEvidence::RecordedFact,
        Some(conditions(1)),
        body,
        &["cup"],
        &[source],
    )
    .expect("record")
}
fn index(historical_record: &MemoryRecord) -> MemoryIndex {
    let mut assembly_input = MemoryIndex::new(scope());
    assembly_input
        .insert(historical_record.clone())
        .expect("insert");
    assembly_input
}
fn query() -> MemoryQuery {
    MemoryQuery::new(
        scope(),
        declaration(128).identity(),
        "cup",
        Some(conditions(1)),
        Some(wall(50)),
    )
    .expect("query")
}
fn reference() -> ContextRecordReference {
    ContextRecordReference::new(CorrelationId::new(8).expect("cause"), 1, [8; 32])
        .expect("asserted query reference")
}
fn read<'a>(
    original_query: &'a MemoryQuery,
    hits: &'a [MemoryRecord],
    current: &'a MemoryIndex,
    sources: &'a dyn MemorySource,
    loaded_generation: MemoryRevision,
) -> ContextMemoryInput<'a> {
    ContextMemoryInput::Read(ContextMemoryReadView {
        charge: ContextMemoryCharge::new(1, 1).expect("old charge"),
        query: original_query,
        reference: reference(),
        queried_at: at(6),
        loaded_generation,
        hits,
        omitted: 0,
        exclusions: MemoryExclusions::default(),
        current,
        sources,
    })
}
fn charged_owner() -> TaskPlanCoordinator<WorldMotionIntent> {
    let mut task_owner = owner();
    drop(
        task_owner
            .reserve_memory_read(at(5))
            .expect("original paid read"),
    );
    task_owner
}
#[test]
fn context_projects_original_shared_usage_and_preserves_explicit_missing_observations() {
    let sources = Sources::checked();
    let mut task_owner = owner();
    task_owner
        .reserve_work(TaskWorkKind::ModelCall, at(5))
        .expect("attempt");
    let packet = assembler()
        .assemble(&mut task_owner, input(1, &sources), at(10))
        .expect("context");
    assert_eq!(packet.original(), &declaration(128));
    assert_eq!(packet.progress().usage().queries, 1);
    assert_eq!(packet.progress().usage().model_calls, 1);
    assert!(packet.progress().visited().is_empty());
    assert_eq!(packet.robot_temporal(), None);
    assert_eq!(packet.missing_goal_observations(), 2);
    assert_eq!(packet.memory().health(), ContextMemoryHealth::NotRequested);
    assert_eq!(sources.calls.get(), 0);
}
#[test]
fn world_selection_is_deterministic_goal_first_and_omits_capacity_without_fabricating_freshness() {
    let sources = Sources::checked();
    let mut task_owner = owner();
    let mut world: Vec<_> = (1..=16).rev().map(|id| selection(id, 10)).collect();
    let mut assembly_input = input(1, &sources);
    assembly_input.world = &world;
    let packet = assembler()
        .assemble(&mut task_owner, assembly_input, at(10))
        .expect("uncertain selections");
    assert_eq!(packet.world().len(), 8);
    assert_eq!(
        packet.world()[0].selection().record().entity_id(),
        WorldEntityId::from_u128(4)
    );
    assert_eq!(
        packet.world()[1].selection().record().entity_id(),
        WorldEntityId::from_u128(5)
    );
    assert_eq!(packet.omissions().world, 8);
    assert!(
        packet
            .world()
            .iter()
            .all(|w| w.temporal() == ContextTemporalStatus::Expired)
    );
    assert_eq!(packet.missing_goal_observations(), 2);
    world.reverse();
    let mut assembly_input = input(2, &sources);
    assembly_input.world = &world;
    let p2 = assembler()
        .assemble(&mut task_owner, assembly_input, at(10))
        .expect("same source set");
    assert_eq!(packet.world(), p2.world());
}
#[test]
fn original_context_id_and_failed_charges_survive_facade_recreation_and_stop_needs_no_queries() {
    let sources = Sources::checked();
    let mut task_owner = owner();
    let oversized: Vec<_> = (1..=257).map(|id| selection(id, 100)).collect();
    for id in 1..=128 {
        let mut assembly_input = input(id, &sources);
        assembly_input.world = &oversized;
        assert!(matches!(
            assembler().assemble(
                &mut task_owner,
                assembly_input,
                at(u64::try_from(id).expect("bounded test identity"))
            ),
            Err(TaskContextAssemblyError::Capacity)
        ));
    }
    assert_eq!(task_owner.used(TaskWorkKind::StateQuery), 128);
    assert_eq!(task_owner.memory_queries_used(), 0);
    assert!(matches!(
        assembler().assemble(&mut task_owner, input(1, &sources), at(129)),
        Err(TaskContextAssemblyError::Task(
            TaskPlanError::ReplayedIdentity
        ))
    ));
    assert!(
        assembler()
            .assemble(&mut task_owner, input(129, &sources), at(129))
            .is_err()
    );
    assert_eq!(task_owner.used(TaskWorkKind::StateQuery), 128);
    task_owner
        .stop(CancellationReason::CallerRequested, at(130))
        .expect("independent stop");
    assert_eq!(task_owner.phase(), TaskPlanPhase::Stopped);
}
#[test]
fn foreign_full_declaration_and_original_task_expiry_refuse_before_charge() {
    let sources = Sources::checked();
    let mut task_owner = owner();
    let foreign = ContextAssembler::new(declaration(1), scope())
        .expect("same identities smaller original contract");
    assert!(matches!(
        foreign.assemble(&mut task_owner, input(1, &sources), at(10)),
        Err(TaskContextAssemblyError::Binding)
    ));
    assert_eq!(task_owner.used(TaskWorkKind::StateQuery), 0);
    assert!(
        assembler()
            .assemble(
                &mut task_owner,
                input(1, &sources),
                declaration(128).identity().deadline()
            )
            .is_err()
    );
    assert_eq!(task_owner.used(TaskWorkKind::StateQuery), 0);
    assembler()
        .assemble(&mut task_owner, input(1, &sources), at(10))
        .expect("original still live");
    assert!(matches!(
        assembler().assemble(&mut task_owner, input(1, &sources), at(10)),
        Err(TaskContextAssemblyError::Task(
            TaskPlanError::ReplayedIdentity
        ))
    ));
}
#[test]
fn deleted_and_corrected_revisions_are_withheld_from_new_contexts_before_source_calls() {
    let sources = Sources::checked();
    let historical_record = record(1, 1, "cup old location");
    let hits = [historical_record.clone()];
    let original_query = query();
    for corrected in [false, true] {
        let mut current = index(&historical_record);
        let generation = current.generation();
        if corrected {
            current
                .correct(
                    MemoryRevision::FIRST,
                    record(2, 2, "cup corrected location"),
                )
                .expect("new evidence correction");
        } else {
            current
                .remove(historical_record.id(), historical_record.revision(), at(7))
                .expect("delete tombstone");
        }
        let mut task_owner = charged_owner();
        let mut assembly_input = input(1, &sources);
        assembly_input.memory = read(&original_query, &hits, &current, &sources, generation);
        let packet = assembler()
            .assemble(&mut task_owner, assembly_input, at(10))
            .expect("explicit exclusion");
        assert!(matches!(
            packet.memory().entries(),
            [ContextMemoryEntry::Excluded {
                reason: ContextMemoryExclusion::WithdrawnOrChanged,
                ..
            }]
        ));
        assert_eq!(packet.memory().health(), ContextMemoryHealth::Degraded);
        assert_eq!(packet.memory().loaded_generation(), Some(generation));
        assert_eq!(
            packet.memory().checked_generation(),
            Some(current.generation())
        );
        assert_eq!(sources.calls.get(), 0);
    }
}
#[test]
fn retention_expiry_clock_rollback_and_body_changes_withhold_old_bodies() {
    let sources = Sources::checked();
    let historical_record = record(1, 1, "cup old location");
    let current = index(&historical_record);
    let hits = [historical_record];
    let original_query = query();
    for (retention, body, reason) in [
        (wall(100), 1, ContextMemoryExclusion::Expired),
        (wall(49), 1, ContextMemoryExclusion::ClockUncertain),
        (wall(50), 2, ContextMemoryExclusion::ConditionsChanged),
    ] {
        let mut task_owner = charged_owner();
        let mut assembly_input = input(1, &sources);
        assembly_input.retention_now = Some(retention);
        assembly_input.conditions = Some(conditions(body));
        assembly_input.memory = read(
            &original_query,
            &hits,
            &current,
            &sources,
            current.generation(),
        );
        let packet = assembler()
            .assemble(&mut task_owner, assembly_input, at(10))
            .expect("excluded data");
        assert!(
            matches!(packet.memory().entries(),[ContextMemoryEntry::Excluded {reason:historical_record,..}] if *historical_record==reason)
        );
    }
    assert_eq!(sources.calls.get(), 0);
}
#[test]
fn missing_corrupt_and_unchecked_source_views_cannot_publish_healthy_historical_bodies() {
    let historical_record = record(1, 1, "cup old location");
    let current = index(&historical_record);
    let hits = [historical_record];
    let original_query = query();
    for (status, reason) in [
        (
            MemorySourceStatus::Missing,
            ContextMemoryExclusion::SourceMissing,
        ),
        (
            MemorySourceStatus::Corrupt,
            ContextMemoryExclusion::SourceCorrupt,
        ),
        (
            MemorySourceStatus::Unchecked,
            ContextMemoryExclusion::SourceUnchecked,
        ),
    ] {
        let sources = Sources {
            status,
            ..Sources::checked()
        };
        let mut task_owner = charged_owner();
        let mut assembly_input = input(1, &sources);
        assembly_input.memory = read(
            &original_query,
            &hits,
            &current,
            &sources,
            current.generation(),
        );
        let packet = assembler()
            .assemble(&mut task_owner, assembly_input, at(10))
            .expect("typed source uncertainty");
        assert_eq!(packet.memory().health(), ContextMemoryHealth::Degraded);
        assert!(
            matches!(packet.memory().entries(),[ContextMemoryEntry::Excluded {reason:historical_record,..}] if *historical_record==reason)
        );
        assert_eq!(sources.calls.get(), 1);
    }
}
#[test]
fn explicit_conflict_uses_current_world_without_changing_history_or_goal_progress() {
    let sources = Sources::checked();
    let historical_record = record(1, 1, "cup old location");
    let current = index(&historical_record);
    let hits = [historical_record.clone()];
    let original_query = query();
    let world = [selection(4, 100)];
    let conflicts = [ContextMemoryConflict {
        memory: historical_record.id(),
        revision: historical_record.revision(),
        entity: WorldEntityId::from_u128(4),
    }];
    let mut task_owner = charged_owner();
    let mut assembly_input = input(1, &sources);
    assembly_input.world = &world;
    assembly_input.conflicts = &conflicts;
    assembly_input.memory = read(
        &original_query,
        &hits,
        &current,
        &sources,
        current.generation(),
    );
    let packet = assembler()
        .assemble(&mut task_owner, assembly_input, at(10))
        .expect("current contradiction");
    assert_eq!(packet.memory().health(), ContextMemoryHealth::Degraded);
    assert!(
        matches!(packet.memory().entries(),[ContextMemoryEntry::Historical {record,usage:ContextMemoryUse::Contradicted(id)}] if **record==historical_record && *id==WorldEntityId::from_u128(4))
    );
    assert!(packet.progress().visited().is_empty());
    assert_eq!(packet.progress().usage().motions, 0);
    assert_eq!(packet.world()[0].selection(), world[0]);
    let stale = [selection(4, 10)];
    let mut assembly_input = input(2, &sources);
    assembly_input.world = &stale;
    assembly_input.conflicts = &conflicts;
    assembly_input.memory = read(
        &original_query,
        &hits,
        &current,
        &sources,
        current.generation(),
    );
    assert!(matches!(
        assembler().assemble(&mut task_owner, assembly_input, at(10)),
        Err(TaskContextAssemblyError::Binding)
    ));
}
#[test]
fn paused_simulation_cannot_extend_actual_wall_assembly_deadline_or_refund_charge() {
    // Deliberately violates the bounded callback contract to check the final withholding guard.
    let sources = Sources {
        delay: Duration::from_millis(120),
        ..Sources::checked()
    };
    let historical_record = record(1, 1, "cup old location");
    let current = index(&historical_record);
    let hits = [historical_record];
    let original_query = query();
    let mut task_owner = charged_owner();
    let mut assembly_input = input(1, &sources);
    assembly_input.memory = read(
        &original_query,
        &hits,
        &current,
        &sources,
        current.generation(),
    );
    assert!(matches!(
        assembler().assemble(&mut task_owner, assembly_input, at(10)),
        Err(TaskContextAssemblyError::Expired)
    ));
    assert_eq!(task_owner.used(TaskWorkKind::StateQuery), 2);
    assert_eq!(task_owner.memory_queries_used(), 1);
    assert!(matches!(
        assembler().assemble(&mut task_owner, input(1, &sources), at(10)),
        Err(TaskContextAssemblyError::Task(
            TaskPlanError::ReplayedIdentity
        ))
    ));
    task_owner
        .stop(CancellationReason::CallerRequested, at(11))
        .expect("original stop");
}
#[test]
fn unpaid_memory_read_and_foreign_receipt_are_refused_without_source_inspection() {
    let sources = Sources::checked();
    let historical_record = record(1, 1, "cup old location");
    let current = index(&historical_record);
    let hits = [historical_record];
    let original_query = query();
    let mut task_owner = owner();
    let mut assembly_input = input(1, &sources);
    assembly_input.memory = read(
        &original_query,
        &hits,
        &current,
        &sources,
        current.generation(),
    );
    assert!(matches!(
        assembler().assemble(&mut task_owner, assembly_input, at(10)),
        Err(TaskContextAssemblyError::Binding)
    ));
    let source_reference = MemorySourceReference::new(
        scope(),
        declaration(128).identity(),
        MemorySourceKind::Episode {
            episode: EpisodeId::from_u128(10),
            execution: ExecutionId::from_u128(11),
        },
        [1; 32],
        StateVersion::new(1),
        at(1),
    )
    .expect("unsupported child source assertion");
    let receipts = [ContextReceiptReference::new(
        source_reference,
        ContextReceiptOutcome::Success,
        at(1),
        at(1),
    )
    .expect("shape only")];
    let mut assembly_input = input(2, &sources);
    assembly_input.receipts = &receipts;
    assert!(matches!(
        assembler().assemble(&mut task_owner, assembly_input, at(10)),
        Err(TaskContextAssemblyError::Binding)
    ));
    assert_eq!(sources.calls.get(), 0);
}

struct StructuredHistory {
    checked: Sources,
    record: MemoryRecord,
    selection: WorldEntitySelection,
}
impl MemorySource for StructuredHistory {
    fn inspect(&self, source: &MemorySourceReference, record: &MemoryRecord) -> MemorySourceStatus {
        if record != &self.record || !record.sources().contains(source) {
            MemorySourceStatus::Corrupt
        } else {
            MemorySource::inspect(&self.checked, source, record)
        }
    }
    fn world_selection(
        &self,
        source: &MemorySourceReference,
        record: &MemoryRecord,
    ) -> Option<WorldEntitySelection> {
        (self.checked.status == MemorySourceStatus::Verified
            && record == &self.record
            && record.sources().contains(source))
        .then_some(self.selection)
    }
}
fn compared_selection(
    frame: u128,
    confidence: f64,
    observed: Timestamp,
    until: Timestamp,
    scene: u64,
    x: f64,
) -> WorldEntitySelection {
    WorldEntitySelection::new(
        WorldEntityRecord::new(
            WorldEntityId::from_u128(4),
            WorldEntityClass::Landmark,
            WorldEntityGeometry::point(
                PlanarPose::new(FrameId::from_u128(frame), x, 0.0, 0.0).expect("captured geometry"),
            ),
            WorldEntityConfidence::new(confidence).expect("confidence"),
            StateVersion::new(2),
            StateSourceId::from_u128(9),
            observed,
            until,
        )
        .expect("original observation"),
        WorldSceneRevision::new(scene),
    )
}
fn assemble_compared(sources: &StructuredHistory, selected: WorldEntitySelection) -> ContextPacket {
    let current = index(&sources.record);
    let hits = [sources.record.clone()];
    let query = query();
    let world = [selected];
    let mut input = input(1, &sources.checked);
    input.world = &world;
    input.memory = read(&query, &hits, &current, sources, current.generation());
    assembler()
        .assemble(&mut charged_owner(), input, at(10))
        .expect("bounded comparison")
}
#[test]
fn independently_structured_history_marks_changed_current_geometry_without_rewriting_original() {
    let sources = StructuredHistory {
        checked: Sources::checked(),
        record: record(1, 1, "cup old location"),
        selection: compared_selection(1, 1.0, at(0), at(100), 1, 0.0),
    };
    let current = compared_selection(1, 1.0, at(7), at(100), 2, 1.0);
    let packet = assemble_compared(&sources, current);
    assert_eq!(packet.memory().health(), ContextMemoryHealth::Degraded);
    assert!(
        matches!(packet.memory().entries(), [ContextMemoryEntry::Historical {
        record, usage: ContextMemoryUse::Contradicted(entity)
    }] if **record == sources.record && *entity == WorldEntityId::from_u128(4))
    );
    assert_eq!(packet.world()[0].selection(), current);
    assert_eq!(packet.progress().usage().motions, 0);
    assert_eq!(packet.progress().usage().memory_queries, 1);
    assert!(packet.progress().visited().is_empty());
    assert_eq!(sources.checked.calls.get(), 1);
    // A source with no structured facts never derives contradiction from body prose.
    assert!(
        sources
            .checked
            .world_selection(&sources.record.sources()[0], &sources.record)
            .is_none()
    );
}
#[test]
fn uncertain_current_observation_or_observation_before_original_query_never_claims_a_contradiction()
{
    let mut sources = StructuredHistory {
        checked: Sources::checked(),
        record: record(1, 1, "cup old location"),
        selection: compared_selection(1, 1.0, at(0), at(100), 1, 0.0),
    };
    let unknown = Timestamp::from_nanos(ClockDomain::simulation(9).expect("foreign epoch"), 0);
    for current in [
        compared_selection(1, 1.0, at(7), at(100), 2, 0.0),
        compared_selection(2, 1.0, at(7), at(100), 2, 1.0),
        compared_selection(1, 0.1, at(7), at(100), 2, 1.0),
        compared_selection(1, 1.0, at(7), at(10), 2, 1.0),
        compared_selection(1, 1.0, at(11), at(100), 2, 1.0),
        compared_selection(1, 1.0, at(7), at(100), 3, 1.0),
        compared_selection(
            1,
            1.0,
            unknown,
            Timestamp::from_nanos(unknown.domain(), 100),
            2,
            1.0,
        ),
    ] {
        let packet = assemble_compared(&sources, current);
        assert!(matches!(
            packet.memory().entries(),
            [ContextMemoryEntry::Historical {
                usage: ContextMemoryUse::Historical,
                ..
            }]
        ));
    }
    sources.selection = compared_selection(1, 1.0, at(8), at(100), 1, 0.0);
    assert!(matches!(
        assemble_compared(&sources, compared_selection(1, 1.0, at(7), at(100), 2, 1.0))
            .memory()
            .entries(),
        [ContextMemoryEntry::Historical {
            usage: ContextMemoryUse::Historical,
            ..
        }]
    ));
    sources.checked.status = MemorySourceStatus::Missing;
    assert!(matches!(
        assemble_compared(&sources, compared_selection(1, 1.0, at(7), at(100), 2, 1.0))
            .memory()
            .entries(),
        [ContextMemoryEntry::Excluded {
            reason: ContextMemoryExclusion::SourceMissing,
            ..
        }]
    ));
}

#[test]
fn different_historical_epoch_uses_original_reader_query_order_without_translating_source_time() {
    let source_at = Timestamp::from_nanos(ClockDomain::simulation(9).expect("historical epoch"), 0);
    let sources = StructuredHistory {
        checked: Sources::checked(),
        record: record(1, 1, "cup"),
        selection: compared_selection(
            1,
            1.0,
            source_at,
            Timestamp::from_nanos(source_at.domain(), 100),
            1,
            0.0,
        ),
    };
    let after = assemble_compared(&sources, compared_selection(1, 1.0, at(7), at(100), 2, 1.0));
    assert!(matches!(
        after.memory().entries(),
        [ContextMemoryEntry::Historical {
            usage: ContextMemoryUse::Contradicted(_),
            ..
        }]
    ));
    let before = assemble_compared(&sources, compared_selection(1, 1.0, at(5), at(100), 2, 1.0));
    assert!(matches!(
        before.memory().entries(),
        [ContextMemoryEntry::Historical {
            usage: ContextMemoryUse::Historical,
            ..
        }]
    ));
    assert_eq!(sources.selection.record().observed_at(), source_at);
}
