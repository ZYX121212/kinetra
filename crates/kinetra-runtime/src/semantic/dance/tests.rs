//! Body adaptation fixtures; no website, model, simulator or physical execution.
use super::*;
use kinetra_core::{
    ClockDomain, DanceCandidateScope, DanceCue, LearningReference, PlanarVelocity, PrincipalId,
    SessionId, SkillRevision, StateSourceId, TaskId,
};
use std::time::Duration;
const DEVICE: DeviceId = DeviceId::from_u128(4);
const LOCAL: FrameId = FrameId::from_u128(5);
const MAP: FrameId = FrameId::from_u128(6);
fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::simulation(1).expect("clock"),
        n * 1_000_000_000,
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
fn body() -> PlanarDanceBody {
    PlanarDanceBody::new(DEVICE, StateVersion::new(1), LOCAL, 1.0, 0.5, 1.0).expect("body")
}
fn cue(x: f64, y: f64, heading: f64, at: u64, hold: u64) -> DanceCue {
    DanceCue::new(
        PlanarPose::new(LOCAL, x, y, heading).expect("pose"),
        Duration::from_secs(at),
        Duration::from_secs(hold),
    )
    .expect("cue")
}
fn candidate(cues: &[DanceCue]) -> DanceCandidate {
    DanceCandidate::new(
        DanceCandidateScope::new(
            task(),
            DEVICE,
            StateVersion::new(1),
            SkillRevision::new(1).expect("revision"),
            time(2),
        )
        .expect("scope"),
        LearningReference::new(task(), "https://example.org/dance", [1; 32], 100, time(1))
            .expect("fixture reference"),
        cues,
    )
    .expect("candidate")
}
fn origin() -> StateSnapshot<MotionObservation> {
    StateSnapshot::new(
        MotionObservation::new(
            DEVICE,
            time(3),
            PlanarPose::new(MAP, 10.0, 20.0, PI / 2.0).expect("pose"),
            PlanarVelocity::stationary(LOCAL),
        ),
        StateVersion::new(7),
        StateSourceId::from_u128(8),
        time(3),
        time(4),
    )
    .expect("origin")
}
#[test]
fn adapts_relative_motion_and_keeps_original_reference_origin_and_schedule() {
    let proposal = candidate(&[cue(0.5, 0.0, PI / 2.0, 3, 1), cue(0.0, 0.0, 0.0, 6, 2)]);
    let compiled = body()
        .compile(&proposal, task(), &origin(), time(3))
        .expect("compiled proposal");
    assert_eq!(compiled.origin(), &origin());
    assert_eq!(compiled.candidate(), &proposal);
    assert_eq!(compiled.compiled_at(), time(3));
    let MotionIntent::MoveTo { target } = compiled.cues()[0].intent() else {
        panic!("move proposal")
    };
    assert!((target.x_meters() - 10.0).abs() < 1e-12);
    assert!((target.y_meters() - 20.5).abs() < 1e-12);
    assert!((target.heading_radians().abs() - PI).abs() < 1e-12);
    assert_eq!(target.frame(), MAP);
    assert_eq!(compiled.cues()[0].arrive_by(), time(6));
    assert_eq!(compiled.cues()[0].release_at(), time(7));
    assert_eq!(compiled.cues()[1].release_at(), time(11));
}
#[test]
fn rejects_unreachable_bounds_and_counts_holds_before_next_motion() {
    assert_eq!(
        body().compile(
            &candidate(&[cue(1.01, 0.0, 0.0, 10, 0)]),
            task(),
            &origin(),
            time(3)
        ),
        Err(DanceCompileError::OutsideBodyRange(0))
    );
    assert_eq!(
        body().compile(
            &candidate(&[cue(0.75, 0.0, 0.0, 1, 0)]),
            task(),
            &origin(),
            time(3)
        ),
        Err(DanceCompileError::ImpossibleTiming(0))
    );
    assert_eq!(
        body().compile(
            &candidate(&[cue(0.0, 0.0, PI, 1, 0)]),
            task(),
            &origin(),
            time(3)
        ),
        Err(DanceCompileError::ImpossibleTiming(0))
    );
    // Only one second remains after the hold, not six seconds for the next move.
    assert_eq!(
        body().compile(
            &candidate(&[cue(0.0, 0.0, 0.0, 1, 4), cue(0.75, 0.0, 0.0, 6, 0)]),
            task(),
            &origin(),
            time(3)
        ),
        Err(DanceCompileError::ImpossibleTiming(1))
    );
}
#[test]
fn rejects_expired_feedback_delayed_task_deadline_and_owner_body_replacement() {
    let proposal = candidate(&[cue(0.1, 0.0, 0.0, 2, 0)]);
    assert!(matches!(
        body().compile(&proposal, task(), &origin(), time(4)),
        Err(DanceCompileError::Freshness(_))
    ));
    let foreign = TaskIdentity::new(
        task().id(),
        task().session(),
        PrincipalId::from_u128(99),
        time(0),
        time(120),
    )
    .expect("foreign");
    assert_eq!(
        body().compile(&proposal, foreign, &origin(), time(3)),
        Err(DanceCompileError::ScopeMismatch)
    );
    let changed = PlanarDanceBody::new(DEVICE, StateVersion::new(2), LOCAL, 1.0, 0.5, 1.0)
        .expect("changed body");
    assert_eq!(
        changed.compile(&proposal, task(), &origin(), time(3)),
        Err(DanceCompileError::ScopeMismatch)
    );
    let old = origin();
    let fresh = StateSnapshot::new(
        MotionObservation::new(
            DEVICE,
            time(119),
            old.state().pose(),
            old.state().velocity(),
        ),
        old.version(),
        old.source(),
        time(119),
        time(120),
    )
    .expect("fresh feedback");
    assert_eq!(
        body().compile(&proposal, task(), &fresh, time(119)),
        Err(DanceCompileError::Task(TaskContractError::Expired))
    );
}
#[test]
fn refuses_moving_future_and_retimestamped_feedback() {
    let proposal = candidate(&[cue(0.1, 0.0, 0.0, 2, 0)]);
    let old = origin();
    let moving = StateSnapshot::new(
        MotionObservation::new(
            DEVICE,
            time(3),
            old.state().pose(),
            PlanarVelocity::new(LOCAL, 0.1, 0.0, 0.0).expect("velocity"),
        ),
        old.version(),
        old.source(),
        time(3),
        time(4),
    )
    .expect("moving");
    assert_eq!(
        body().compile(&proposal, task(), &moving, time(3)),
        Err(DanceCompileError::MovingOrigin)
    );
    assert!(matches!(
        body().compile(&proposal, task(), &old, time(2)),
        Err(DanceCompileError::Freshness(_))
    ));
    let retimed = StateSnapshot::new(*old.state(), old.version(), old.source(), time(2), time(4))
        .expect("retimed");
    assert_eq!(
        body().compile(&proposal, task(), &retimed, time(3)),
        Err(DanceCompileError::ScopeMismatch)
    );
    assert!(PlanarDanceBody::new(DEVICE, StateVersion::new(1), LOCAL, 1.0, f64::NAN, 1.0).is_err());
    assert!(PlanarDanceBody::new(DEVICE, StateVersion::new(1), LOCAL, 0.0, 0.5, 1.0).is_err());
}
