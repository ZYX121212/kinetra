//! Controlled contract fixtures; these references were not retrieved online.
use super::*;
use crate::{ClockDomain, FrameId, PrincipalId, SessionId, TaskId};
fn time(seconds: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::simulation(1).expect("clock"),
        seconds * 1_000_000_000,
    )
}
fn task() -> TaskIdentity {
    TaskIdentity::new(
        TaskId::from_u128(1),
        SessionId::from_u128(2),
        PrincipalId::from_u128(3),
        time(0),
        time(120),
    )
    .expect("task")
}
fn scope() -> DanceCandidateScope {
    DanceCandidateScope::new(
        task(),
        DeviceId::from_u128(4),
        StateVersion::new(1),
        SkillRevision::new(1).expect("revision"),
        time(2),
    )
    .expect("scope")
}
fn reference() -> LearningReference {
    LearningReference::new(task(), "https://example.org/dance", [1; 32], 100, time(1))
        .expect("fixture reference")
}
fn cue(at: u64, hold: u64) -> DanceCue {
    DanceCue::new(
        PlanarPose::new(FrameId::from_u128(5), 0.1, 0.0, 0.0).expect("pose"),
        Duration::from_secs(at),
        Duration::from_secs(hold),
    )
    .expect("cue")
}

#[test]
fn candidate_keeps_reference_owner_revision_and_final_hold() {
    let candidate =
        DanceCandidate::new(scope(), reference(), &[cue(2, 1), cue(5, 2)]).expect("candidate");
    assert_eq!(candidate.duration(), Duration::from_secs(7));
    assert_eq!(candidate.reference().retrieved_at(), time(1));
    assert_eq!(
        candidate.reference().source_url(),
        "https://example.org/dance"
    );
    assert_eq!(candidate.reference().content_digest(), [1; 32]);
    assert_eq!(candidate.reference().content_bytes(), 100);
    assert_eq!(candidate.scope(), scope());
}
#[test]
fn rejects_foreign_principal_future_retrieval_and_deadline_reuse() {
    let foreign = TaskIdentity::new(
        task().id(),
        task().session(),
        PrincipalId::from_u128(99),
        time(0),
        time(120),
    )
    .expect("foreign");
    let reference_foreign =
        LearningReference::new(foreign, "https://example.org/dance", [1; 32], 100, time(1))
            .expect("reference");
    assert_eq!(
        DanceCandidate::new(scope(), reference_foreign, &[cue(2, 0)]),
        Err(LearningContractError::ScopeMismatch)
    );
    let future = LearningReference::new(task(), "https://example.org/dance", [1; 32], 100, time(3))
        .expect("future reference");
    assert!(matches!(
        DanceCandidate::new(scope(), future, &[cue(2, 0)]),
        Err(LearningContractError::Time(_))
    ));
    let late = DanceCandidateScope::new(
        task(),
        DeviceId::from_u128(4),
        StateVersion::new(1),
        SkillRevision::new(2).expect("revision"),
        time(115),
    )
    .expect("scope");
    assert_eq!(
        DanceCandidate::new(late, reference(), &[cue(5, 0)]),
        Err(LearningContractError::Task(TaskContractError::Expired))
    );
}
#[test]
fn rejects_overlapping_holds_and_excessive_or_mixed_frame_targets() {
    assert_eq!(
        DanceCandidate::new(scope(), reference(), &[]),
        Err(LearningContractError::CueCapacity)
    );
    assert_eq!(
        DanceCandidate::new(scope(), reference(), &[cue(2, 3), cue(5, 0)]),
        Err(LearningContractError::InvalidTiming)
    );
    let cues: Vec<_> = (1..=MAX_DANCE_CUES).map(|n| cue(n as u64, 0)).collect();
    assert!(DanceCandidate::new(scope(), reference(), &cues).is_ok());
    let mut excessive = cues.clone();
    excessive.push(cue(33, 0));
    assert_eq!(
        DanceCandidate::new(scope(), reference(), &excessive),
        Err(LearningContractError::CueCapacity)
    );
    let foreign = DanceCue::new(
        PlanarPose::new(FrameId::from_u128(99), 0.0, 0.0, 0.0).expect("pose"),
        Duration::from_secs(3),
        Duration::ZERO,
    )
    .expect("cue");
    assert_eq!(
        DanceCandidate::new(scope(), reference(), &[cue(1, 0), foreign]),
        Err(LearningContractError::ScopeMismatch)
    );
    assert!(DanceCue::new(cue(1, 0).offset(), Duration::ZERO, Duration::ZERO).is_err());
    assert!(
        DanceCue::new(
            cue(1, 0).offset(),
            Duration::from_secs(60),
            Duration::from_secs(1)
        )
        .is_err()
    );
}
#[test]
fn invalid_reference_is_never_used_as_a_candidate_source() {
    for url in [
        "http://example.org/dance",
        "https://",
        "https://example.org/a b",
        "https://example.org/\n",
    ] {
        assert_eq!(
            LearningReference::new(task(), url, [1; 32], 100, time(1)),
            Err(LearningContractError::InvalidReference)
        );
    }
    assert!(LearningReference::new(task(), "https://example.org", [0; 32], 100, time(1)).is_err());
    assert!(
        LearningReference::new(task(), "https://example.org", [1; 32], 262_145, time(1)).is_err()
    );
    assert!(LearningReference::new(task(), "https://example.org", [1; 32], 0, time(1)).is_err());
    assert!(LearningReference::new(task(), "https://example.org", [1; 32], 1, time(120)).is_err());
}

#[test]
fn dance_goal_preserves_original_budget_and_requires_trial_plus_execution() {
    let limits = crate::TaskLimits::new(6, 1, 8, 8)
        .expect("limits")
        .with_learning(1, 2, 1)
        .expect("learning");
    let declaration =
        DanceTaskDeclaration::new(task(), limits, Duration::from_secs(8), 3).expect("goal");
    assert_eq!(declaration.identity(), task());
    assert_eq!(declaration.limits(), limits);
    assert_eq!(declaration.duration(), Duration::from_secs(8));
    assert_eq!(declaration.minimum_cues(), 3);
    for (duration, cues) in [
        (Duration::from_secs(1), 3),
        (Duration::from_secs(61), 3),
        (Duration::from_secs(8), 4),
    ] {
        assert!(DanceTaskDeclaration::new(task(), limits, duration, cues).is_err());
    }
    assert!(
        DanceTaskDeclaration::new(
            task(),
            crate::TaskLimits::SIMULATION,
            Duration::from_secs(8),
            3
        )
        .is_err()
    );
}
