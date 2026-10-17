//! Explicit deterministic qualification stimuli; no retrieval or model evidence.
use super::{OwnerError, setup::build};
use kinetra_core::{
    DeviceId, FrameId, SkillRevision, StateSnapshot, StateSourceId, StateVersion, Timestamp,
};
use kinetra_runtime::{CompiledDance, TaskWorkBudget};
use std::time::Duration;

pub(super) fn fixture() -> Result<(CompiledDance, TaskWorkBudget), OwnerError> {
    use kinetra_core::{
        ClockDomain, DanceCandidate, DanceCandidateScope, DanceCue, LearningReference,
        MotionObservation, PlanarPose, PlanarVelocity, PrincipalId, SessionId, TaskDeclaration,
        TaskId, TaskIdentity, TaskLimits, VisitAndReturnGoal, WorldEntityId,
    };
    let at = Timestamp::from_nanos(ClockDomain::simulation(900).ok_or(OwnerError::Scope)?, 0);
    let task = build(
        "qualification task",
        TaskIdentity::new(
            TaskId::from_u128(900),
            SessionId::from_u128(901),
            PrincipalId::from_u128(902),
            at,
            build("task deadline", at.checked_add(Duration::from_secs(120)))?,
        ),
    )?;
    let device = DeviceId::from_u128(903);
    let map = FrameId::from_u128(904);
    let body = FrameId::from_u128(905);
    let scope = build(
        "candidate scope",
        DanceCandidateScope::new(
            task,
            device,
            StateVersion::new(1),
            build("candidate revision", SkillRevision::new(1))?,
            at,
        ),
    )?;
    let reference = build(
        "fixture reference metadata",
        LearningReference::new(task, "https://example.org/fixture", [1; 32], 1, at),
    )?;
    let cue = |x, y, heading, seconds| {
        build(
            "fixture cue",
            DanceCue::new(
                build("relative pose", PlanarPose::new(body, x, y, heading))?,
                Duration::from_secs(seconds),
                Duration::from_millis(200),
            ),
        )
    };
    let candidate = build(
        "bounded candidate",
        DanceCandidate::new(
            scope,
            reference,
            &[cue(0.1, 0.0, 0.2, 4)?, cue(0.0, 0.0, 0.0, 8)?],
        ),
    )?;
    let origin = build(
        "formal origin",
        StateSnapshot::with_ttl(
            MotionObservation::new(
                device,
                at,
                build("formal pose", PlanarPose::new(map, 0.0, 0.0, 0.0))?,
                PlanarVelocity::stationary(body),
            ),
            StateVersion::new(1),
            StateSourceId::from_u128(906),
            at,
            Duration::from_millis(100),
        ),
    )?;
    let compiled = build(
        "body adaptation",
        build(
            "body limits",
            kinetra_runtime::PlanarDanceBody::new(
                device,
                StateVersion::new(1),
                body,
                0.5,
                0.25,
                0.25,
            ),
        )?
        .compile(&candidate, task, &origin, at),
    )?;
    let declaration = build(
        "qualification declaration",
        TaskDeclaration::new(
            task,
            build(
                "legacy goal placeholder",
                VisitAndReturnGoal::new(
                    &[WorldEntityId::from_u128(907), WorldEntityId::from_u128(908)],
                    WorldEntityId::from_u128(909),
                ),
            )?,
            build(
                "learning limits",
                TaskLimits::SIMULATION.with_learning(1, 2, 2),
            )?,
        ),
    )?;
    Ok((compiled, TaskWorkBudget::new(declaration)))
}
