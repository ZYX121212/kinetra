//! Pure finite data assertions; no source authentication, model or physical execution.
use kinetra_core::*;
fn at(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(1).expect("epoch"), n)
}
fn wall(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::realtime(2).expect("civil epoch"), n)
}
fn scope() -> MemoryScope {
    MemoryScope::new(PrincipalId::from_u128(3), RobotId::new(1).expect("robot")).expect("scope")
}
fn task() -> TaskDeclaration {
    TaskDeclaration::new(
        TaskIdentity::new(
            TaskId::from_u128(1),
            SessionId::from_u128(2),
            scope().principal(),
            at(0),
            at(1_000_000_000),
        )
        .expect("task"),
        VisitAndReturnGoal::new(&[WorldEntityId::from_u128(4)], WorldEntityId::from_u128(5))
            .expect("goal"),
        TaskLimits::SIMULATION,
    )
    .expect("declaration")
}
fn usage() -> ContextTaskUsage {
    ContextTaskUsage {
        motions: 0,
        recoveries: 0,
        model_calls: 0,
        queries: 1,
        memory_queries: 0,
        searches: 0,
        candidates: 0,
        trials: 0,
    }
}
fn input(d: &TaskDeclaration) -> ContextPacketInput<'_> {
    ContextPacketInput {
        id: ContextId::new(1).expect("cause"),
        original: d,
        scope: scope(),
        at: at(20),
        conditions: None,
        retention_now: Some(wall(50)),
        control_frame: FrameId::from_u128(1),
        minimum_confidence: WorldEntityConfidence::new(0.8).expect("threshold"),
        scene_revision: WorldSceneRevision::new(2),
        progress: ContextTaskProgress::new(d, ContextTaskPhase::Ready, usage(), &[], 1, None)
            .expect("progress"),
        robot: None,
        world: &[],
        capabilities: &[],
        receipts: &[],
        bulk: &[],
        memory: ContextMemory::not_requested(),
        omissions: ContextOmissions::default(),
    }
}
fn selection(
    id: u128,
    frame: u128,
    confidence: f64,
    observed: Timestamp,
    until: Timestamp,
    scene: u64,
) -> WorldEntitySelection {
    WorldEntitySelection::new(
        WorldEntityRecord::new(
            WorldEntityId::from_u128(id),
            WorldEntityClass::Landmark,
            WorldEntityGeometry::point(
                PlanarPose::new(FrameId::from_u128(frame), 1.0, 2.0, 0.0).expect("geometry"),
            ),
            WorldEntityConfidence::new(confidence).expect("confidence"),
            StateVersion::new(2),
            StateSourceId::from_u128(10),
            observed,
            until,
        )
        .expect("record"),
        WorldSceneRevision::new(scene),
    )
}
fn motion() -> ContextRobotState {
    ContextRobotState::Motion(
        StateSnapshot::new(
            MotionObservation::new(
                DeviceId::from_u128(8),
                at(10),
                PlanarPose::new(FrameId::from_u128(1), 0.0, 0.0, 0.0).expect("pose"),
                PlanarVelocity::stationary(FrameId::from_u128(2)),
            ),
            StateVersion::new(4),
            StateSourceId::from_u128(9),
            at(10),
            at(30),
        )
        .expect("snapshot"),
    )
}
fn query() -> MemoryQuery {
    MemoryQuery::new(scope(), task().identity(), "cup", None, Some(wall(50))).expect("query")
}
fn reference() -> ContextRecordReference {
    ContextRecordReference::new(CorrelationId::new(8).expect("causal identity"), 1, [1; 32])
        .expect("reference")
}
fn record() -> MemoryRecord {
    let s = MemorySourceReference::new(
        scope(),
        task().identity(),
        MemorySourceKind::Task,
        [2; 32],
        StateVersion::new(1),
        at(1),
    )
    .expect("asserted source");
    MemoryRecord::new(
        MemoryId::new(1).expect("id"),
        MemoryRevision::FIRST,
        scope(),
        MemoryKind::Knowledge,
        at(2),
        MemoryRetention::new(wall(0), wall(100)).expect("retention"),
        MemoryEvidence::RecordedFact,
        None,
        "cup old location",
        &["cup"],
        &[s],
    )
    .expect("record")
}
fn memory(q: &MemoryQuery, entries: &[ContextMemoryEntry]) -> ContextMemory {
    ContextMemory::new(ContextMemoryData {
        charge: ContextMemoryCharge::new(1, 1).expect("charge"),
        query: q,
        reference: reference(),
        queried_at: at(10),
        loaded_generation: MemoryRevision::FIRST,
        checked_generation: MemoryRevision::FIRST,
        entries,
        omitted: 0,
        exclusions: MemoryExclusions::default(),
    })
    .expect("bounded history")
}
#[test]
fn packet_preserves_original_goal_scope_robot_and_explicit_no_memory() {
    let d = task();
    let world = [
        selection(4, 1, 1.0, at(10), at(30), 2),
        selection(5, 1, 1.0, at(10), at(30), 2),
    ];
    let mut i = input(&d);
    i.robot = Some(motion());
    i.world = &world;
    let p = ContextPacket::new(i).expect("context");
    assert_eq!(p.original(), &d);
    assert_eq!(p.scope(), scope());
    assert_eq!(p.assembled_at(), at(20));
    assert_eq!(p.robot(), Some(&motion()));
    assert_eq!(p.robot_temporal(), Some(ContextTemporalStatus::Current));
    assert_eq!(p.robot_frame(), Some(ContextFrameStatus::SameFrame));
    assert_eq!(p.missing_goal_observations(), 0);
    assert_eq!(p.world()[0].selection(), world[0]);
    assert_eq!(p.memory().health(), ContextMemoryHealth::NotRequested);
    assert_eq!(p.progress().plan_version(), StateVersion::new(0));
}
#[test]
fn world_preserves_all_uncertainty_dimensions_and_never_refreshes_or_transforms() {
    let d = task();
    let original = selection(4, 99, 0.2, at(10), at(20), 1);
    let world = [original];
    let mut i = input(&d);
    i.world = &world;
    let p = ContextPacket::new(i).expect("uncertain data");
    let w = p.world()[0];
    assert_eq!(w.selection(), original);
    assert_eq!(w.temporal(), ContextTemporalStatus::Expired);
    assert_eq!(w.frame(), ContextFrameStatus::UnknownTransform);
    assert_eq!(w.confidence(), ContextConfidenceStatus::Low);
    assert_eq!(w.scene(), ContextSceneStatus::Changed);
    assert!(!w.is_current());
    assert_eq!(p.missing_goal_observations(), 2);
    let foreign = Timestamp::from_nanos(ClockDomain::simulation(3).expect("different epoch"), 10);
    assert_eq!(
        ContextTemporalStatus::assess(foreign, foreign, at(20)),
        ContextTemporalStatus::UnknownClock
    );
    assert_eq!(
        ContextTemporalStatus::assess(at(21), at(30), at(20)),
        ContextTemporalStatus::Future
    );
}
#[test]
fn scalar_variants_check_provenance_and_allow_distinct_pose_velocity_frames() {
    let states = [
        motion(),
        ContextRobotState::Joint(
            StateSnapshot::new(
                JointObservation::new(
                    DeviceId::from_u128(8),
                    at(10),
                    JointAngle::new(0.0).expect("angle"),
                    JointVelocity::new(0.0).expect("speed"),
                    JointCurrent::new(0.0).expect("current"),
                ),
                StateVersion::new(1),
                StateSourceId::from_u128(9),
                at(10),
                at(30),
            )
            .expect("joint"),
        ),
        ContextRobotState::Gripper(
            StateSnapshot::new(
                GripperObservation::new(
                    DeviceId::from_u128(8),
                    at(10),
                    GripperWidth::new(1.0).expect("width"),
                    GripperForce::new(0.0).expect("force"),
                    GripperVelocity::new(0.0).expect("speed"),
                    false,
                ),
                StateVersion::new(1),
                StateSourceId::from_u128(9),
                at(10),
                at(30),
            )
            .expect("gripper"),
        ),
    ];
    for s in states {
        assert_eq!(s.assess(at(20)), Ok(ContextTemporalStatus::Current));
        assert_eq!(s.assess(at(30)), Ok(ContextTemporalStatus::Expired));
    }
    let ContextRobotState::Motion(s) = motion() else {
        panic!("motion fixture");
    };
    let invalid = ContextRobotState::Motion(
        StateSnapshot::new(
            *s.state(),
            StateVersion::new(0),
            s.source(),
            s.observed_at(),
            s.valid_until(),
        )
        .expect("raw snapshot"),
    );
    assert_eq!(
        invalid.assess(at(20)),
        Err(ContextContractError::InvalidIdentity)
    );
}
#[test]
fn capabilities_keep_original_restrictions_clocks_and_expiry_without_permission() {
    let a = CapabilityDescriptor::new(
        CapabilityId::from_u128(1),
        DeviceId::from_u128(8),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        true,
    )
    .evaluate(
        CapabilityEvidence::new(
            Health::new(HealthStatus::Healthy, at(10)),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            Some(ConfigurationRevision::new(1)),
            at(30),
        )
        .expect("evidence"),
        at(10),
    )
    .expect("evaluation");
    let c = ContextCapability::new(
        a,
        LifecycleState::Running,
        OperatingMode::Autonomous,
        ContextConfigurationRequirement::Required,
    )
    .expect("discovery");
    assert_eq!(c.status_at(at(20)), ContextCapabilityStatus::Available);
    assert_eq!(c.status_at(at(30)), ContextCapabilityStatus::Expired);
    assert_eq!(c.status_at(at(9)), ContextCapabilityStatus::Future);
    assert_eq!(c.status_at(wall(20)), ContextCapabilityStatus::UnknownClock);
    let restricted = ContextCapability::new(
        a,
        LifecycleState::Running,
        OperatingMode::Maintenance,
        ContextConfigurationRequirement::Required,
    )
    .expect("other mode");
    assert_eq!(
        restricted.status_at(at(20)),
        ContextCapabilityStatus::Unavailable(CapabilityUnavailableReason::OperatingModeRestriction)
    );
    let unknown = ContextCapability::new(
        CapabilityAvailability::unknown(CapabilityId::from_u128(2), at(10)),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        ContextConfigurationRequirement::Required,
    )
    .expect("unknown");
    assert_eq!(
        unknown.status_at(at(20)),
        ContextCapabilityStatus::Unavailable(CapabilityUnavailableReason::UnknownCapability)
    );
}
#[test]
fn capacities_duplicates_and_omission_overflow_fail_closed() {
    let d = task();
    let many: Vec<_> = (1..=9)
        .map(|id| selection(id, 1, 1.0, at(10), at(30), 2))
        .collect();
    let mut i = input(&d);
    i.world = &many;
    assert!(matches!(
        ContextPacket::new(i),
        Err(ContextContractError::Capacity)
    ));
    let duplicates = [many[0], many[0]];
    let mut i = input(&d);
    i.world = &duplicates;
    assert!(matches!(
        ContextPacket::new(i),
        Err(ContextContractError::Binding)
    ));
    let mut i = input(&d);
    i.world = &many[..8];
    i.omissions.world = usize::MAX;
    assert!(matches!(
        ContextPacket::new(i),
        Err(ContextContractError::Capacity)
    ));
    assert!(ContextId::new(0).is_err());
    assert!(ContextMemoryCharge::new(1, 0).is_err());
}
#[test]
fn unavailable_queries_keep_original_cause_time_charge_without_fake_generations() {
    let declaration = task();
    let original_query = query();
    let mut packet_input = input(&declaration);
    let mut original_usage = usage();
    original_usage.memory_queries = 1;
    original_usage.queries = 2;
    packet_input.progress = ContextTaskProgress::new(
        &declaration,
        ContextTaskPhase::Ready,
        original_usage,
        &[],
        2,
        None,
    )
    .expect("charged");
    packet_input.memory = ContextMemory::unavailable_from_query(
        ContextMemoryUnavailable::Storage,
        &original_query,
        reference(),
        at(10),
        ContextMemoryCharge::new(1, 1).expect("charge"),
    );
    let packet = ContextPacket::new(packet_input).expect("fault");
    assert_eq!(
        packet.memory().health(),
        ContextMemoryHealth::Unavailable(ContextMemoryUnavailable::Storage)
    );
    assert_eq!(packet.memory().reference(), Some(reference()));
    assert_eq!(packet.memory().queried_at(), Some(at(10)));
    assert_eq!(packet.memory().loaded_generation(), None);
    assert_eq!(packet.memory().checked_generation(), None);
    assert!(packet.memory().entries().is_empty());
}
#[test]
fn conflicts_require_current_observations_and_keep_original_history_times() {
    let declaration = task();
    let original_query = query();
    let historical_record = record();
    let entries = [ContextMemoryEntry::Historical {
        record: Box::new(historical_record.clone()),
        usage: ContextMemoryUse::Contradicted(WorldEntityId::from_u128(4)),
    }];
    let world = [selection(4, 1, 1.0, at(10), at(30), 2)];
    let mut packet_input = input(&declaration);
    let mut original_usage = usage();
    original_usage.memory_queries = 1;
    packet_input.progress = ContextTaskProgress::new(
        &declaration,
        ContextTaskPhase::Ready,
        original_usage,
        &[],
        1,
        None,
    )
    .expect("usage");
    packet_input.memory = memory(&original_query, &entries);
    packet_input.world = &world;
    let packet = ContextPacket::new(packet_input).expect("contradiction");
    assert_eq!(packet.memory().health(), ContextMemoryHealth::Degraded);
    assert_eq!(packet.memory().entries(), &entries);
    assert_eq!(historical_record.created_at(), at(2));
    assert_eq!(historical_record.sources()[0].recorded_at(), at(1));
    let mut packet_input = input(&declaration);
    packet_input.progress = packet.progress().clone();
    packet_input.memory = memory(&original_query, &entries);
    assert!(matches!(
        ContextPacket::new(packet_input),
        Err(ContextContractError::Binding)
    ));
}
#[test]
fn foreign_scopes_original_expiry_and_future_query_references_fail_closed() {
    let d = task();
    let mut i = input(&d);
    i.at = d.identity().deadline();
    assert!(matches!(
        ContextPacket::new(i),
        Err(ContextContractError::Binding)
    ));
    let mut i = input(&d);
    i.scope = MemoryScope::new(PrincipalId::from_u128(99), RobotId::new(1).expect("robot"))
        .expect("scope");
    assert!(matches!(
        ContextPacket::new(i),
        Err(ContextContractError::Binding)
    ));
    let q = query();
    let mut i = input(&d);
    let mut u = usage();
    u.memory_queries = 1;
    i.progress =
        ContextTaskProgress::new(&d, ContextTaskPhase::Ready, u, &[], 1, None).expect("charge");
    i.memory = ContextMemory::unavailable_from_query(
        ContextMemoryUnavailable::Source,
        &q,
        reference(),
        at(21),
        ContextMemoryCharge::new(1, 1).expect("charge"),
    );
    assert!(matches!(
        ContextPacket::new(i),
        Err(ContextContractError::Binding)
    ));
}
#[test]
fn bulk_descriptors_keep_large_payloads_behind_original_handles() {
    let b = BulkDataDescriptor::new(
        BulkDataHandle::new(1, 2).expect("slot"),
        BulkDataKind::Tensor,
        BulkDataSchemaRevision::new(1).expect("schema"),
        4_000_000_000,
        BulkDataShape::scalar(),
        StateSourceId::from_u128(10),
        at(10),
        at(30),
        StateVersion::new(2),
        BulkDataDigest::from_bytes([1; 32]),
        Some(FrameId::from_u128(1)),
    )
    .expect("metadata");
    let d = task();
    let descriptors = [b];
    let mut i = input(&d);
    i.bulk = &descriptors;
    let p = ContextPacket::new(i).expect("metadata only");
    assert_eq!(p.bulk()[0].descriptor(), b);
    assert_eq!(p.bulk()[0].temporal(), ContextTemporalStatus::Current);
    assert!(std::mem::size_of_val(&p.bulk()[0]) < 1024);
    assert_eq!(b.byte_length(), 4_000_000_000);
}
#[test]
fn active_plan_references_reject_empty_windows_and_reserved_world_provenance() {
    let declaration = task();
    let identity = |deadline| {
        SkillRunIdentity::new(
            InvocationId::from_u128(10),
            ExecutionId::from_u128(11),
            SkillId::from_u128(12),
            SkillRevision::new(1).expect("revision"),
            scope().principal(),
            declaration.identity().session(),
            at(2),
            deadline,
        )
    };
    let make = |window, target| {
        ContextActivePlan::new(
            &declaration,
            identity(window),
            ExecutionId::from_u128(13),
            IntentId::from_u128(14),
            CapabilityId::from_u128(7),
            target,
        )
    };
    assert!(make(at(2), None).is_err());
    assert!(make(at(1), None).is_err());
    let valid = selection(4, 1, 1.0, at(10), at(30), 2);
    assert!(make(at(60), Some(valid)).is_ok());
    for field in 0..4 {
        let record = valid.record();
        let selection = WorldEntitySelection::new(
            WorldEntityRecord::new(
                if field == 0 {
                    WorldEntityId::from_u128(0)
                } else {
                    record.entity_id()
                },
                record.class(),
                WorldEntityGeometry::point(
                    PlanarPose::new(
                        if field == 1 {
                            FrameId::from_u128(0)
                        } else {
                            FrameId::from_u128(1)
                        },
                        1.0,
                        2.0,
                        0.0,
                    )
                    .expect("geometry"),
                ),
                record.confidence(),
                if field == 2 {
                    StateVersion::new(0)
                } else {
                    record.version()
                },
                if field == 3 {
                    StateSourceId::from_u128(0)
                } else {
                    record.source()
                },
                record.observed_at(),
                record.valid_until(),
            )
            .expect("general record shape"),
            valid.scene_revision(),
        );
        assert!(make(at(60), Some(selection)).is_err());
    }
}
