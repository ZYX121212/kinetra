use kinetra_core::{
    BoundMotionChildEvidence, BoundMotionPlanStepEvidence, CancellationSupport,
    CapabilityDescriptor, CapabilityEvidence, CapabilityId, ChildIdentityReservation, ChildRole,
    ClockDomain, ConfigurationRevision, DeviceId, EpisodeId, EventId, ExecutionId, FrameId, Health,
    HealthStatus, IntentId, IntentProposal, InvocationId, LifecycleState, MotionIntent,
    OperatingMode, PlanStep, PlanStepIndex, PlanarPose, PrincipalId, RecoveryDirective, SessionId,
    SkillContext, SkillDescriptor, SkillId, SkillPlanBuilder, SkillPlanLimit, SkillProgressVersion,
    SkillRequirementLimit, SkillRevision, SkillRunProgress, Timestamp,
};

use crate::BoundSkillPlan;

use super::*;

const ROOT: ExecutionId = ExecutionId::from_u128(1);
const CHILD_0: ExecutionId = ExecutionId::from_u128(2);
const CHILD_1: ExecutionId = ExecutionId::from_u128(3);
const INTENT_0: IntentId = IntentId::from_u128(4);
const INTENT_1: IntentId = IntentId::from_u128(5);
const INVOCATION: InvocationId = InvocationId::from_u128(6);
const PRINCIPAL: PrincipalId = PrincipalId::from_u128(7);
const SESSION: SessionId = SessionId::from_u128(8);
const CAPABILITY: CapabilityId = CapabilityId::from_u128(9);
const SKILL: SkillId = SkillId::from_u128(10);
const FRAME: FrameId = FrameId::from_u128(11);

fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::monotonic(1).expect("clock identity is non-zero"),
        nanos,
    )
}

fn revision() -> SkillRevision {
    SkillRevision::new(1).expect("non-zero revision")
}

fn descriptor() -> SkillDescriptor {
    SkillDescriptor::new(
        SKILL,
        revision(),
        &[CAPABILITY],
        SkillRequirementLimit::new(1).expect("non-zero limit"),
        CancellationSupport::Supported,
    )
    .expect("valid descriptor")
}

fn pose(x: f64) -> PlanarPose {
    PlanarPose::new(FRAME, x, 0.0, 0.0).expect("finite pose")
}

fn bound() -> BoundSkillPlan<MotionIntent> {
    let descriptor = descriptor();
    let mut builder =
        SkillPlanBuilder::new(SkillPlanLimit::new(2).expect("non-zero limit"), &descriptor);
    builder
        .push(PlanStep::new(
            CAPABILITY,
            MotionIntent::MoveTo { target: pose(1.0) },
            RecoveryDirective::Abort,
        ))
        .expect("first fits");
    builder
        .push(PlanStep::new(
            CAPABILITY,
            MotionIntent::MoveTo { target: pose(2.0) },
            RecoveryDirective::Abort,
        ))
        .expect("second fits");
    let identity = kinetra_core::SkillRunIdentity::new(
        INVOCATION,
        ROOT,
        SKILL,
        revision(),
        PRINCIPAL,
        SESSION,
        time(1),
        time(100),
    );
    let plan = builder.finish().expect("two primaries");
    BoundSkillPlan::bind(
        identity,
        descriptor,
        plan,
        &[
            ChildIdentityReservation::new(
                PlanStepIndex::new(0),
                ChildRole::Primary,
                CHILD_0,
                INTENT_0,
            ),
            ChildIdentityReservation::new(
                PlanStepIndex::new(1),
                ChildRole::Primary,
                CHILD_1,
                INTENT_1,
            ),
        ],
    )
    .expect("valid binding")
}

fn availability() -> kinetra_core::CapabilityAvailability {
    let capability = CapabilityDescriptor::new(
        CAPABILITY,
        DeviceId::from_u128(12),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        true,
    );
    let evidence = CapabilityEvidence::new(
        Health::new(HealthStatus::Healthy, time(3)),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        Some(ConfigurationRevision::new(1)),
        time(90),
    )
    .expect("coherent evidence");
    capability
        .evaluate(evidence, time(3))
        .expect("coherent availability")
}

fn proposal(target: PlanarPose) -> IntentProposal<MotionIntent> {
    SkillContext::new(
        INVOCATION,
        CHILD_0,
        INTENT_0,
        SKILL,
        revision(),
        PRINCIPAL,
        SESSION,
        CAPABILITY,
        time(1),
        time(100),
        availability(),
    )
    .expect("valid child context")
    .propose(&descriptor(), MotionIntent::MoveTo { target }, time(3))
    .expect("fresh proposal")
}

fn event(
    sequence: u64,
    execution_id: ExecutionId,
    at: u64,
    payload: &ExecutionEventPayload,
) -> ExecutionEvent {
    ExecutionEvent::new(
        EventId::from_u128(u128::from(sequence) + 100),
        EpisodeId::from_u128(99),
        execution_id,
        EventSequence::new(sequence),
        time(at),
        *payload,
    )
    .expect("coherent event")
}

fn active_prefix(child_proposal: &IntentProposal<MotionIntent>) -> Vec<ExecutionEvent> {
    let bound = bound();
    let progress = SkillRunProgress::new(
        ROOT,
        INVOCATION,
        SkillProgressVersion::INITIAL
            .checked_next()
            .expect("version advances"),
        time(3),
        PlanStepCount::new(2),
        PlanStepCount::new(0),
        Some(PlanStepIndex::new(0)),
        None,
        SkillRunPhase::Executing {
            step: PlanStepIndex::new(0),
            child: CHILD_0,
        },
    );
    vec![
        event(0, ROOT, 2, &bound.proposed_event(time(2))),
        event(
            1,
            ROOT,
            2,
            &bound
                .motion_step_bound_event(PlanStepIndex::new(0), time(2))
                .expect("first mapping"),
        ),
        event(
            2,
            ROOT,
            2,
            &bound
                .motion_step_bound_event(PlanStepIndex::new(1), time(2))
                .expect("second mapping"),
        ),
        event(3, ROOT, 2, &bound.sealed_event(time(2))),
        event(
            4,
            ROOT,
            2,
            &ExecutionEventPayload::SkillRunLeaseIssued {
                invocation_id: INVOCATION,
                principal_id: PRINCIPAL,
                session_id: SESSION,
                valid_until: time(90),
                issued_at: time(2),
            },
        ),
        event(
            5,
            ROOT,
            3,
            &ExecutionEventPayload::SkillChildActivated {
                invocation_id: INVOCATION,
                step: PlanStepIndex::new(0),
                role: ChildRole::Primary,
                child_execution_id: CHILD_0,
                child_intent_id: INTENT_0,
                activated_at: time(3),
            },
        ),
        event(
            6,
            ROOT,
            3,
            &ExecutionEventPayload::SkillProgressed { progress },
        ),
        event(
            7,
            CHILD_0,
            3,
            &ExecutionEventPayload::IntentProposed {
                proposal: *child_proposal,
            },
        ),
    ]
}

#[test]
fn replay_accepts_exact_typed_active_child_prefix() {
    let events = active_prefix(&proposal(pose(1.0)));
    let summary = SkillCausalReplay::replay(ROOT, &events, None).expect("exact prefix replays");
    assert_eq!(
        summary.phase(),
        SkillRunPhase::Executing {
            step: PlanStepIndex::new(0),
            child: CHILD_0
        }
    );
    assert_eq!(summary.completed_primary_steps().get(), 0);
}

#[test]
fn replay_rejects_typed_intent_substitution_with_unchanged_ids() {
    let events = active_prefix(&proposal(pose(9.0)));
    let error = SkillCausalReplay::replay(ROOT, &events, None)
        .expect_err("changed target must not inherit bound IDs");
    assert!(matches!(
        error,
        SkillReplayError::EvidenceMismatch(SkillReplayField::TypedIntent)
    ));
}

#[test]
fn replay_rejects_progress_inflation() {
    let mut events = active_prefix(&proposal(pose(1.0)));
    let inflated = SkillRunProgress::new(
        ROOT,
        INVOCATION,
        SkillProgressVersion::INITIAL
            .checked_next()
            .expect("version advances"),
        time(3),
        PlanStepCount::new(2),
        PlanStepCount::new(1),
        Some(PlanStepIndex::new(0)),
        None,
        SkillRunPhase::Executing {
            step: PlanStepIndex::new(0),
            child: CHILD_0,
        },
    );
    events[6] = event(
        6,
        ROOT,
        3,
        &ExecutionEventPayload::SkillProgressed { progress: inflated },
    );
    let error = SkillCausalReplay::replay(ROOT, &events, None)
        .expect_err("activation cannot count as completion");
    assert!(matches!(
        error,
        SkillReplayError::EvidenceMismatch(SkillReplayField::Progress)
    ));
}

#[test]
fn replay_rejects_duplicate_child_identity_across_steps() {
    let primary = BoundMotionChildEvidence::new(
        ChildIdentityReservation::new(PlanStepIndex::new(1), ChildRole::Primary, CHILD_0, INTENT_1),
        CAPABILITY,
        MotionIntent::MoveTo { target: pose(2.0) },
    );
    let duplicate = BoundMotionPlanStepEvidence::new(ROOT, PlanStepIndex::new(1), primary, None);
    let mut events = active_prefix(&proposal(pose(1.0)));
    events[2] = event(
        2,
        ROOT,
        2,
        &ExecutionEventPayload::SkillPlanStepBound {
            evidence: duplicate,
            bound_at: time(2),
        },
    );
    let error = SkillCausalReplay::replay(ROOT, &events, None)
        .expect_err("child execution cannot be reused");
    assert!(matches!(
        error,
        SkillReplayError::EvidenceMismatch(SkillReplayField::ChildExecution)
    ));
}

#[test]
fn replay_single_plan_preserves_exact_mapping_and_rejects_zero_primaries() {
    let descriptor = descriptor();
    let identity = bound().identity();
    let single = BoundSkillPlan::bind(
        identity,
        descriptor.clone(),
        kinetra_core::SkillPlan::single(
            &descriptor,
            CAPABILITY,
            MotionIntent::MoveTo { target: pose(1.0) },
        )
        .expect("single"),
        &[ChildIdentityReservation::new(
            PlanStepIndex::new(0),
            ChildRole::Primary,
            CHILD_0,
            INTENT_0,
        )],
    )
    .expect("bound");
    let prefix = active_prefix(&proposal(pose(1.0)));
    let progress = SkillRunProgress::new(
        ROOT,
        INVOCATION,
        SkillProgressVersion::INITIAL
            .checked_next()
            .expect("version"),
        time(3),
        PlanStepCount::new(1),
        PlanStepCount::new(0),
        Some(PlanStepIndex::new(0)),
        None,
        SkillRunPhase::Executing {
            step: PlanStepIndex::new(0),
            child: CHILD_0,
        },
    );
    let mut events = Vec::new();
    for (old_index, old) in prefix.iter().enumerate() {
        if old_index == 2 {
            continue;
        }
        let payload = match old_index {
            0 => single.proposed_event(time(2)),
            6 => ExecutionEventPayload::SkillProgressed { progress },
            _ => old.payload(),
        };
        events.push(event(
            events.len() as u64,
            old.execution_id(),
            old.evidence_at().as_nanos(),
            &payload,
        ));
    }
    let summary = SkillCausalReplay::replay(ROOT, &events, None).expect("one exact active primary");
    assert_eq!(summary.phase(), progress.phase());
    assert_eq!(summary.completed_primary_steps().get(), 0);
    let mut header = single.proposed_event(time(2));
    if let ExecutionEventPayload::SkillPlanProposed { primary_count, .. } = &mut header {
        *primary_count = PlanStepCount::new(0);
    }
    events[0] = event(0, ROOT, 2, &header);
    assert!(SkillCausalReplay::replay(ROOT, &events, None).is_err());
}
