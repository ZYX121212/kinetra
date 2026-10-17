//! Actual persistent Sim records, private-file reopen and full original byte checks.
use super::{
    tests::{at, finish, move_to, owner},
    *,
};
use kinetra_core::{CancellationReason, ClockId, RuntimeGenerationId, RuntimeId};
use kinetra_protocol::{TaskOriginArchive, TaskTransitionArchive};
use kinetra_runtime::{
    MotionVerificationConfig, TaskReplayRecord, TaskTransition, VisitGoalConfig,
};
use std::{
    fs,
    time::{SystemTime, UNIX_EPOCH},
};

fn root(owner: &AutonomousSim) -> TaskOriginArchive {
    TaskOriginArchive::new(
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(2).expect("generation"),
        owner.task.declaration().clone(),
        owner.goal.home_anchor().clone(),
    )
    .expect("origin")
}
fn archive(owner: &AutonomousSim, origin: &TaskOriginArchive) -> TaskTransitionArchive {
    TaskTransitionArchive::new(
        origin.clone(),
        owner
            .task
            .journal()
            .records()
            .map(|r| transition_codec::encode(r).expect("actual record encode"))
            .collect(),
        owner.task.journal().produced_count(),
        owner.task.journal().loss_detected(),
    )
    .expect("archive")
}
fn replay(
    owner: &AutonomousSim,
    a: &TaskTransitionArchive,
    expected: &TaskOriginArchive,
    physical: &[WorldChildOutcome],
) -> Result<kinetra_runtime::TaskReplaySummary, OwnerError> {
    transition_replay::replay(
        a,
        expected,
        physical,
        &owner.capabilities,
        &owner.profile,
        VisitGoalConfig::new(
            MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01).expect("limits"),
            Duration::from_millis(100),
        )
        .expect("age"),
    )
}
#[test]
fn actual_transition_prefixes_publish_reopen_and_recompute_original_goal_without_actuation() {
    let mut owner = owner();
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("epoch")
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "kinetra-original-task-codec-{}-{nonce}",
        std::process::id()
    ));
    let mut capture =
        evidence::EvidenceCapture::new(&owner, ClockId::new(nonce).expect("clock"), path.clone())
            .expect("capture");
    let origin = TaskOriginArchive::read_from(
        &mut fs::File::open(path.join("origin.pb")).expect("origin file"),
    )
    .expect("origin reopen");
    let mut physical = Vec::new();
    let mut time = 0;
    for (index, id) in [5, 4, 6].into_iter().enumerate() {
        let outcome = move_to(&mut owner, WorldEntityId::from_u128(id), &mut time);
        physical.push(outcome);
        capture
            .step(&owner, &outcome)
            .expect("actual original prefix capture");
        let reopened = TaskTransitionArchive::read_from(
            &mut fs::File::open(path.join(format!("task-prefix-{index}.pb"))).expect("prefix file"),
        )
        .expect("prefix reopen");
        assert_eq!(reopened.produced_count(), 5 * (index + 1));
        let version = (
            owner.state_version,
            owner.world_version,
            owner.task.journal().produced_count(),
        );
        let feedback = owner.feedback(at(time)).expect("before replay");
        let rebuilt =
            replay(&owner, &reopened, &origin, &physical).expect("original complete byte replay");
        assert_eq!(rebuilt.phase(), owner.phase());
        assert_eq!(rebuilt.completion(), owner.goal.completion());
        assert_eq!(rebuilt.physical_outcomes_replayed(), index + 1);
        assert_eq!(owner.feedback(at(time)).expect("after replay"), feedback);
        assert_eq!(
            (
                owner.state_version,
                owner.world_version,
                owner.task.journal().produced_count()
            ),
            version
        );
        assert!(
            reopened
                .publish_new(&path.join(format!("task-prefix-{index}.pb")))
                .is_err()
        );
    }
    capture.finish().expect("original three-step completion");
    fs::remove_dir_all(path).expect("owned fixture cleanup");
}
#[test]
fn rehashed_transition_result_claim_mutations_and_missing_original_receipt_are_rejected() {
    let mut owner = owner();
    let origin = root(&owner);
    let mut time = 0;
    let physical = [5, 4, 6].map(|id| move_to(&mut owner, WorldEntityId::from_u128(id), &mut time));
    let original = archive(&owner, &origin);
    let records = original.records().map(<[u8]>::to_vec).collect::<Vec<_>>();
    for (index, bytes) in records.iter().enumerate() {
        // Keep operations unchanged and mutate every result-claim byte. Fresh
        // checksums must not make altered original receipts/phases/ordinals valid.
        // An independently self-consistent alternate operation is not rejected
        // merely because its origin matches; byte checksums are not authentication.
        let mut reader = transition_values::Reader::new(&bytes[4..]);
        reader.size().expect("sequence");
        reader.time().expect("time");
        reader.bytes().expect("operation section");
        let claims = reader.bytes().expect("complete claims");
        reader.finish().expect("no trailing data");
        for offset in (bytes.len() - claims.len())..bytes.len() {
            let mut changed = records.clone();
            changed[index][offset] ^= 1;
            let changed = TaskTransitionArchive::new(origin.clone(), changed, records.len(), false)
                .expect("bounded untrusted payload");
            assert!(
                replay(&owner, &changed, &origin, &physical).is_err(),
                "record={index} byte={offset}"
            );
        }
        for end in 0..bytes.len() {
            assert!(
                transition_codec::decode(&bytes[..end], &owner.capabilities).is_err(),
                "record={index} truncation={end}"
            );
        }
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(transition_codec::decode(&trailing, &owner.capabilities).is_err());
    }
    let original_receipt = owner.task.journal().records().nth(3).expect("settlement");
    let TaskTransition::ChildSettled {
        settlement, phase, ..
    } = original_receipt.transition()
    else {
        panic!("expected settlement")
    };
    let removed = TaskReplayRecord::new(
        3,
        original_receipt.recorded_at(),
        TaskTransition::ChildSettled {
            settlement: *settlement,
            receipt: None,
            phase: *phase,
        },
    );
    let mut changed = records.clone();
    changed[3] = transition_codec::encode_parts(
        removed.sequence(),
        removed.recorded_at(),
        removed.transition(),
    )
    .expect("full forged claim encode");
    assert_eq!(
        transition_codec::decode(&changed[3], &owner.capabilities)
            .expect("decoded unchanged operation"),
        transition_codec::decode(&records[3], &owner.capabilities).expect("original operation")
    );
    let changed = TaskTransitionArchive::new(origin.clone(), changed, records.len(), false)
        .expect("rehashed archive");
    assert!(replay(&owner, &changed, &origin, &physical).is_err());
    assert!(replay(&owner, &original, &origin, &physical[1..]).is_err());
    assert!(
        replay(
            &owner,
            &original,
            &origin,
            &[physical[0], physical[0], physical[2]]
        )
        .is_err()
    );
    assert_eq!(owner.task.journal().produced_count(), 15);
}
#[test]
fn transition_codec_keeps_original_cancelled_physics_separate_from_task_completion() {
    let mut owner = owner();
    let origin = root(&owner);
    owner
        .refresh_world(at(0), Duration::from_secs(30))
        .expect("world");
    let selection = owner
        .selection(WorldEntityId::from_u128(4), at(0))
        .expect("selection");
    owner.start_step(selection, at(0)).expect("start");
    owner.tick(at(20_000_000)).expect("move");
    owner.cancel(at(20_000_000)).expect("cancel");
    let mut time = 20_000_000;
    let physical = [finish(&mut owner, &mut time)];
    let a = archive(&owner, &origin);
    let rebuilt = replay(
        &owner,
        &TaskTransitionArchive::decode(&a.encode().expect("encode")).expect("reopen bytes"),
        &origin,
        &physical,
    )
    .expect("original cancellation replay");
    assert_eq!(rebuilt.phase(), TaskPlanPhase::Stopped);
    assert!(rebuilt.completion().is_none());
    assert!(owner.task.journal().records().any(|r| matches!(
        r.transition(),
        TaskTransition::StopRequested {
            reason: CancellationReason::CallerRequested,
            ..
        }
    )));
}
#[test]
fn transition_codec_reopens_original_bridge_refusal_and_recovery_budget() {
    let mut owner = owner();
    let origin = root(&owner);
    owner
        .refresh_world(at(0), Duration::from_millis(1))
        .expect("short validity");
    let selection = owner
        .selection(WorldEntityId::from_u128(4), at(0))
        .expect("selection");
    owner
        .start_step(selection, at(2_000_000))
        .expect_err("stale original bridge");
    let mut time = 2_000_000;
    let physical = [4, 5, 6].map(|id| move_to(&mut owner, WorldEntityId::from_u128(id), &mut time));
    let a = archive(&owner, &origin);
    let rebuilt = replay(&owner, &a, &origin, &physical).expect("original refusal replay");
    assert_eq!(rebuilt.phase(), TaskPlanPhase::Completed);
    assert_eq!(rebuilt.used(kinetra_runtime::TaskWorkKind::Recovery), 1);
    assert_eq!(
        rebuilt.used(kinetra_runtime::TaskWorkKind::MotionAttempt),
        4
    );
    assert_eq!(rebuilt.physical_outcomes_replayed(), 3);
}

#[test]
fn transition_codec_preserves_signed_zero_and_rejects_self_consistent_physical_bit_substitution() {
    use kinetra_core::{SkillPlan, WorldEntityGeometry, WorldEntityRecord, WorldEntitySelection};
    use kinetra_runtime::{BoundSkillPlan, TaskPlanCoordinator, TaskReplayOperation};
    let mut owner = owner();
    let origin = root(&owner);
    let mut time = 0;
    let physical = [5, 4, 6].map(|id| move_to(&mut owner, WorldEntityId::from_u128(id), &mut time));
    let original = archive(&owner, &origin);
    let decoded = transition_codec::decode(
        original.records().nth(1).expect("plan record"),
        &owner.capabilities,
    )
    .expect("original plan");
    let TaskReplayOperation::BindPlan { mut plan } = decoded.operation().clone() else {
        panic!("plan")
    };
    let selection = plan.intent.selection();
    let r = selection.record();
    let p = r.geometry().pose();
    assert_eq!(p.x_meters().to_bits(), 0.0_f64.to_bits());
    let pose = PlanarPose::new(p.frame(), -0.0, p.y_meters(), p.heading_radians())
        .expect("negative zero pose");
    let record = WorldEntityRecord::new(
        r.entity_id(),
        r.class(),
        WorldEntityGeometry::point(pose),
        r.confidence(),
        r.version(),
        r.source(),
        r.observed_at(),
        r.valid_until(),
    )
    .expect("original metadata");
    plan.intent = WorldMotionIntent::new(WorldEntitySelection::new(
        record,
        selection.scene_revision(),
    ))
    .expect("intent");
    let mut alternate = TaskPlanCoordinator::new(owner.task.declaration().clone());
    alternate
        .reserve_work(kinetra_runtime::TaskWorkKind::StateQuery, at(0))
        .expect("original query");
    let bound = BoundSkillPlan::bind(
        plan.identity,
        plan.descriptor.clone(),
        SkillPlan::single(&plan.descriptor, plan.capability, plan.intent).expect("one step"),
        &[plan.reservation],
    )
    .expect("alternate plan");
    alternate
        .bind_plan(bound, plan.lease, at(0))
        .expect("alternate bind");
    let availability = physical[0].proposal().availability();
    let alternate_proposal = alternate
        .activate(availability, at(0))
        .expect("alternate activation");
    let mut payloads = original.records().map(<[u8]>::to_vec).collect::<Vec<_>>();
    for record in alternate.journal().records() {
        payloads[record.sequence()] =
            transition_codec::encode(record).expect("alternate original bytes");
    }
    let decoded = transition_codec::decode(&payloads[1], &owner.capabilities)
        .expect("negative zero retained");
    let TaskReplayOperation::BindPlan { plan } = decoded.operation() else {
        panic!("plan")
    };
    assert_eq!(
        plan.intent.target().x_meters().to_bits(),
        (-0.0_f64).to_bits()
    );
    let substituted = TaskTransitionArchive::new(origin.clone(), payloads, 15, false)
        .expect("new valid envelope checksum");
    // Rust float equality alone considers these proposals equal. Compare complete
    // physical proposal bytes to the separately sealed original physical source.
    assert_eq!(&alternate_proposal, physical[0].proposal());
    assert!(replay(&owner, &substituted, &origin, &physical).is_err());
    assert!(replay(&owner, &original, &origin, &physical).is_ok());
}

#[test]
fn transition_codec_reconstructs_original_activation_refusal_deadline_and_renewed_lease_metadata() {
    use kinetra_core::{CapabilityAvailability, SkillPlan};
    use kinetra_runtime::{BoundSkillPlan, TaskPlanCoordinator, TaskReplayOperation};
    let mut original_owner = owner();
    let mut time = 0;
    move_to(&mut original_owner, WorldEntityId::from_u128(5), &mut time);
    let record = original_owner
        .task
        .journal()
        .records()
        .nth(1)
        .expect("original plan");
    let decoded = transition_codec::decode(
        &transition_codec::encode(record).expect("encode"),
        &original_owner.capabilities,
    )
    .expect("decode");
    let TaskReplayOperation::BindPlan { plan } = decoded.operation() else {
        panic!("plan")
    };
    for deadline in [false, true] {
        let mut owner = owner();
        let origin = root(&owner);
        let mut task = TaskPlanCoordinator::new(owner.task.declaration().clone());
        task.reserve_work(kinetra_runtime::TaskWorkKind::StateQuery, at(0))
            .expect("query");
        let bound = BoundSkillPlan::bind(
            plan.identity,
            plan.descriptor.clone(),
            SkillPlan::single(&plan.descriptor, plan.capability, plan.intent).expect("one child"),
            &[plan.reservation],
        )
        .expect("binding");
        let mut lease =
            kinetra_runtime::SkillRunLease::new(plan.identity, at(0), at(10)).expect("seed");
        lease
            .renew(
                plan.identity.principal_id(),
                plan.identity.session_id(),
                at(1),
                plan.lease.valid_until(),
            )
            .expect("historical renewed metadata");
        task.bind_plan(bound, lease, at(2))
            .expect("bind renewed lease");
        if deadline {
            task.observe_time(lease.valid_until())
                .expect("original lease expiration");
        } else {
            task.activate(
                CapabilityAvailability::unknown(plan.capability, at(2)),
                at(2),
            )
            .expect_err("actual local refusal");
        }
        owner.task = task;
        let a = archive(&owner, &origin);
        let decoded =
            transition_codec::decode(a.records().nth(1).expect("plan bytes"), &owner.capabilities)
                .expect("renewed plan decode");
        let TaskReplayOperation::BindPlan { plan: decoded_plan } = decoded.operation() else {
            panic!("plan")
        };
        assert_eq!(decoded_plan.lease, lease);
        let summary =
            replay(&owner, &a, &origin, &[]).expect("original no-actuation prefix replay");
        assert_eq!(summary.phase(), owner.phase());
        assert!(summary.completion().is_none());
        assert!(owner.task.journal().records().any(|record| if deadline {
            matches!(record.transition(), TaskTransition::DeadlineObserved { .. })
        } else {
            matches!(
                record.transition(),
                TaskTransition::ActivationRefused { .. }
            )
        }));
    }
}
