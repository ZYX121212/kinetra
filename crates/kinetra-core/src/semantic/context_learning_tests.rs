use super::*;
use crate::{
    ClockDomain, CorrelationId, PlanarPose, PlanarVelocity, PrincipalId, SessionId, StateSourceId,
    StateVersion, TaskId, TaskLimits,
};
use std::time::Duration;
fn at(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), nanos)
}
fn original() -> DanceTaskDeclaration {
    let task = TaskIdentity::new(
        TaskId::from_u128(1),
        SessionId::from_u128(2),
        PrincipalId::from_u128(3),
        at(0),
        at(180_000_000_000),
    )
    .expect("task");
    let limits = TaskLimits::new(32, 2, 24, 48)
        .expect("limits")
        .with_learning(3, 4, 3)
        .expect("learning");
    DanceTaskDeclaration::new(task, limits, Duration::from_secs(8), 3).expect("original")
}
fn source(
    kind: LearningContextSourceKind,
    cause: u128,
    revision: Option<u64>,
) -> LearningContextSource {
    LearningContextSource::new(
        kind,
        original().identity(),
        ContextRecordReference::new(CorrelationId::new(cause).expect("cause"), 1, [1; 32])
            .expect("source identity"),
        at(0),
        100,
        revision.map(|n| SkillRevision::new(n).expect("revision")),
    )
    .expect("source")
}
fn input(sources: &[LearningContextSource]) -> LearningContextInput<'_> {
    let map = FrameId::from_u128(4);
    let body = FrameId::from_u128(5);
    let device = DeviceId::from_u128(6);
    let observed = MotionObservation::new(
        device,
        at(100),
        PlanarPose::new(map, 0.0, 0.0, 0.0).expect("pose"),
        PlanarVelocity::stationary(body),
    );
    LearningContextInput {
        id: ContextId::new(1).expect("context"),
        original: original(),
        phase: LearningContextPhase::Reference,
        usage: ContextTaskUsage {
            motions: 0,
            recoveries: 0,
            model_calls: 1,
            queries: 1,
            memory_queries: 0,
            searches: 0,
            candidates: 0,
            trials: 0,
        },
        device,
        map_frame: map,
        body_frame: body,
        observation: StateSnapshot::with_ttl(
            observed,
            StateVersion::new(1),
            StateSourceId::from_u128(7),
            at(100),
            Duration::from_nanos(100),
        )
        .expect("snapshot"),
        assembled_at: at(150),
        current_candidate: None,
        memory: LearningContextMemory::NotConfigured,
        sources,
    }
}
#[test]
fn learning_context_preserves_original_dance_goal_usage_and_lineage_without_navigation() {
    let sources = [source(LearningContextSourceKind::TaskOrigin, 1, None)];
    let data = input(&sources);
    let observation = data.observation.clone();
    let packet = LearningContextPacket::new(data).expect("bound original packet");
    assert_eq!(packet.original(), &original());
    assert_eq!(packet.observation(), &observation);
    assert_eq!(packet.usage().queries, 1);
    assert_eq!(packet.temporal(), ContextTemporalStatus::Current);
    assert_eq!(packet.sources(), sources);
    assert_eq!(packet.memory(), LearningContextMemory::NotConfigured);
    println!(
        "learning_context_domain original_dance=true full_limits=true original_usage=true original_observation_lineage=true source_metadata_only=true no_authority=true provider=none"
    );
}
#[test]
fn learning_context_never_renews_expired_future_or_foreign_epoch_observations() {
    let sources = [source(LearningContextSourceKind::TaskOrigin, 1, None)];
    for (assembled, expected) in [
        (100, ContextTemporalStatus::Current),
        (200, ContextTemporalStatus::Expired),
        (50, ContextTemporalStatus::Future),
    ] {
        let mut data = input(&sources);
        data.assembled_at = at(assembled);
        let original_until = data.observation.valid_until();
        let packet = LearningContextPacket::new(data).expect("explicit assessment");
        assert_eq!(packet.temporal(), expected);
        assert_eq!(packet.observation().valid_until(), original_until);
    }
    let mut data = input(&sources);
    let foreign = Timestamp::from_nanos(ClockDomain::simulation(2).expect("other epoch"), 100);
    let obs = MotionObservation::new(
        data.device,
        foreign,
        data.observation.state().pose(),
        data.observation.state().velocity(),
    );
    data.observation = StateSnapshot::with_ttl(
        obs,
        StateVersion::new(1),
        StateSourceId::from_u128(7),
        foreign,
        Duration::from_nanos(100),
    )
    .expect("foreign record");
    assert_eq!(
        LearningContextPacket::new(data)
            .expect("explicit unknown clock")
            .temporal(),
        ContextTemporalStatus::UnknownClock
    );
}
#[test]
fn learning_context_refuses_foreign_device_frame_inner_time_and_reset_usage() {
    let sources = [source(LearningContextSourceKind::TaskOrigin, 1, None)];
    for fault in 0..6 {
        let mut data = input(&sources);
        match fault {
            0 => data.device = DeviceId::from_u128(99),
            1 => data.map_frame = FrameId::from_u128(99),
            2 => data.body_frame = FrameId::from_u128(99),
            3 => data.usage.queries = 0,
            4 => data.usage.model_calls = 25,
            _ => data.usage.memory_queries = 2,
        }
        assert!(LearningContextPacket::new(data).is_err());
    }
    let mut data = input(&sources);
    let original = data.observation.state();
    data.observation = StateSnapshot::with_ttl(
        *original,
        StateVersion::new(1),
        StateSourceId::from_u128(7),
        at(99),
        Duration::from_nanos(100),
    )
    .expect("incoherent inner stamp");
    assert!(LearningContextPacket::new(data).is_err());
    let mut data = input(&sources);
    data.assembled_at = at(180_000_000_000);
    assert!(LearningContextPacket::new(data).is_err());
}
#[test]
fn learning_context_execute_requires_same_revision_passed_trial_and_cannot_promote_failure() {
    use LearningContextSourceKind as K;
    let sources = [
        source(K::TaskOrigin, 1, None),
        source(K::Reference, 2, None),
        source(K::Candidate, 3, Some(2)),
        source(K::TrialPassed, 4, Some(2)),
    ];
    let mut data = input(&sources);
    data.phase = LearningContextPhase::Execute;
    data.usage.candidates = 2;
    data.usage.trials = 1;
    data.current_candidate = SkillRevision::new(2).ok();
    let packet = LearningContextPacket::new(data).expect("same-revision original assertions");
    assert_eq!(packet.phase(), LearningContextPhase::Execute);
    for last in [
        source(K::TrialFailed, 4, Some(2)),
        source(K::TrialCancelled, 4, Some(2)),
        source(K::TrialUnknown, 4, Some(2)),
        source(K::TrialPassed, 4, Some(1)),
    ] {
        let changed = [sources[0], sources[1], sources[2], last];
        let mut data = input(&changed);
        data.phase = LearningContextPhase::Execute;
        data.usage.candidates = 2;
        data.usage.trials = 1;
        data.current_candidate = SkillRevision::new(2).ok();
        assert!(LearningContextPacket::new(data).is_err());
    }
    let mut data = input(&sources);
    data.phase = LearningContextPhase::Completed;
    data.usage.candidates = 2;
    data.usage.trials = 1;
    data.current_candidate = SkillRevision::new(2).ok();
    assert!(LearningContextPacket::new(data).is_err());
}
#[test]
fn learning_context_source_scope_capacity_and_contradictory_outcomes_are_refused() {
    use LearningContextSourceKind as K;
    let original = source(K::TaskOrigin, 1, None);
    assert!(LearningContextPacket::new(input(&[])).is_err());
    assert!(LearningContextPacket::new(input(&[original, original])).is_err());
    assert!(
        LearningContextSource::new(
            K::TaskOrigin,
            original.task,
            original.record,
            at(0),
            0,
            None
        )
        .is_err()
    );
    assert!(
        LearningContextSource::new(
            K::TaskOrigin,
            original.task,
            original.record,
            at(0),
            MAX_LEARNING_CONTEXT_SOURCE_BYTES + 1,
            None
        )
        .is_err()
    );
    assert!(
        LearningContextSource::new(
            K::Candidate,
            original.task,
            original.record,
            at(0),
            100,
            None
        )
        .is_err()
    );
    let contradictory = [
        original,
        source(K::TrialPassed, 2, Some(1)),
        source(K::TrialFailed, 3, Some(1)),
    ];
    let mut data = input(&contradictory);
    data.phase = LearningContextPhase::Stopped;
    data.usage.candidates = 1;
    data.usage.trials = 1;
    assert!(LearningContextPacket::new(data).is_err());
    let mut foreign = original;
    foreign.task = TaskIdentity::new(
        TaskId::from_u128(99),
        SessionId::from_u128(2),
        PrincipalId::from_u128(3),
        at(0),
        at(180_000_000_000),
    )
    .expect("foreign task");
    assert!(LearningContextPacket::new(input(&[foreign])).is_err());
    let sources = [original];
    let mut data = input(&sources);
    data.phase = LearningContextPhase::Stopped;
    assert!(LearningContextPacket::new(data).is_ok());
}
#[test]
fn learning_context_prepared_memory_is_not_healthy_empty_or_delivery_proof() {
    use LearningContextSourceKind as K;
    let sources = [
        source(K::TaskOrigin, 1, None),
        source(K::MemoryReply, 2, None),
    ];
    let mut data = input(&sources);
    data.memory = LearningContextMemory::PreparedHistory;
    data.usage.memory_queries = 1;
    assert_eq!(
        LearningContextPacket::new(data)
            .expect("historical prepared receipt")
            .memory(),
        LearningContextMemory::PreparedHistory
    );
    assert!(LearningContextPacket::new(input(&sources)).is_err());
    let missing = [sources[0]];
    let mut data = input(&missing);
    data.memory = LearningContextMemory::PreparedHistory;
    data.usage.memory_queries = 1;
    assert!(LearningContextPacket::new(data).is_err());
    let mut data = input(&missing);
    data.usage.memory_queries = 1;
    assert!(LearningContextPacket::new(data).is_err());
}
