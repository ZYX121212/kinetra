//! New owner samples and independent cold evidence; no provider or hardware claims.
use super::{
    tests::{at, owner},
    *,
};
use kinetra_core::{ClockId, MemoryScope, MemorySourceKind, MemorySourceReference, RobotId};
use kinetra_protocol::{
    TaskGoalEvidencePolicy, TaskOriginArchive, TaskProgressArchive, TaskTransitionArchive,
};
use kinetra_runtime::TaskWorkKind;
use std::fs;

fn delayed_move(owner: &mut AutonomousSim, entity: u128, time: &mut u64) -> WorldChildOutcome {
    owner
        .refresh_world(at(*time), Duration::from_secs(30))
        .expect("actual truth");
    owner
        .start_step(
            owner
                .selection(WorldEntityId::from_u128(entity), at(*time))
                .expect("selection"),
            at(*time),
        )
        .expect("original motion");
    for _ in 0..MAX_CYCLES * 3 + 6 {
        *time += 20_000_000;
        if owner.tick(at(*time)).expect("native tick") {
            *time += 200_000_000;
            return owner
                .settle_step(|| {
                    *time += 1;
                    at(*time)
                })
                .expect("genuinely new post-settlement sample");
        }
    }
    panic!("bounded native motion did not settle")
}
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one bounded end-to-end fixture retains physical, goal, portable Memory and corruption evidence together"
)]
fn fresh_owner_goal_observations_preserve_delayed_physics_and_cold_replay_complete_task_and_memory()
{
    let mut owner = owner();
    owner.goal_evidence = TaskGoalEvidencePolicy::IndependentObservation;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("epoch")
        .as_nanos();
    let retained =
        std::env::var_os("KINETRA_GOAL_OBSERVATION_EVIDENCE").map(std::path::PathBuf::from);
    let directory = retained.clone().unwrap_or_else(|| {
        std::env::temp_dir().join(format!(
            "kinetra-new-goal-observations-{}-{nonce}",
            std::process::id()
        ))
    });
    let mut capture = evidence::EvidenceCapture::new_session(
        &owner,
        ClockId::new(42).expect("clock"),
        directory.clone(),
    )
    .expect("capture");
    let root = TaskOriginArchive::read_from(
        &mut fs::File::open(directory.join("origin.pb")).expect("root open"),
    )
    .expect("root");
    assert_eq!(root.version(), 2);
    let mut time = 0;
    let mut physical = Vec::new();
    for entity in [4, 5, 6] {
        let old_queries = owner.task.used(TaskWorkKind::StateQuery);
        let outcome = delayed_move(&mut owner, entity, &mut time);
        assert_eq!(owner.task.used(TaskWorkKind::StateQuery), old_queries + 1);
        let slot = owner.retained_steps - 1;
        let observation = owner.goal_observations[slot]
            .as_ref()
            .expect("new native sample");
        assert!(
            observation
                .snapshot()
                .observed_at()
                .checked_duration_since(outcome.observation().expect("old receipt").observed_at())
                .expect("same clock")
                >= Duration::from_millis(200)
        );
        assert!(
            observation.snapshot().observed_at().as_nanos()
                > outcome.settlement().settled_at().as_nanos()
        );
        capture
            .step(&owner, &outcome)
            .expect("physical and goal source sync/reopen/replay");
        physical.push(outcome);
    }
    assert_eq!(owner.phase(), TaskPlanPhase::Completed);
    assert_eq!(owner.task.used(TaskWorkKind::MotionAttempt), 3);
    assert_eq!(owner.task.used(TaskWorkKind::ModelCall), 0);
    let prefix = TaskTransitionArchive::read_from(
        &mut fs::File::open(directory.join("task-prefix-2.pb")).expect("prefix"),
    )
    .expect("closed prefix");
    let sources = goal_sources::read(&root, &prefix, &directory).expect("independent sources");
    let observations = sources
        .iter()
        .map(|s| s.observation().clone())
        .collect::<Vec<_>>();
    let (_, profile, config) = setup::replay_context(root.declaration()).expect("replay config");
    let replay = |source: &[kinetra_core::TaskGoalObservation]| {
        transition_replay::replay_observed(
            &prefix,
            &root,
            &physical,
            &owner.capabilities,
            &profile,
            config,
            source,
        )
    };
    assert_eq!(
        replay(&observations).expect("cold goal join").completion(),
        owner.goal.completion()
    );
    assert!(replay(&observations[..2]).is_err());
    assert!(replay(&[]).is_err());
    // A new checksum on a semantically valid but changed source cannot change
    // the full original comparison claim pinned by the closed task journal.
    let old = &observations[0];
    let mut changed = observations.clone();
    let snapshot = old.snapshot();
    changed[0] = kinetra_core::TaskGoalObservation::new(
        old.id(),
        old.task(),
        old.execution_id(),
        old.intent_id(),
        StateSnapshot::new(
            *snapshot.state(),
            StateVersion::new(snapshot.version().get() + 1),
            snapshot.source(),
            snapshot.observed_at(),
            snapshot.valid_until(),
        )
        .expect("changed version snapshot"),
    )
    .expect("structurally valid alternate source");
    assert!(replay(&changed).is_err());

    let mut repeated = observations.clone();
    repeated.push(observations[0].clone());
    assert!(replay(&repeated).is_err());
    let children = (0..3)
        .map(|slot| {
            fs::read(directory.join(format!("step-{slot}.pb"))).expect("original child bytes")
        })
        .collect::<Vec<_>>();
    let progress = TaskProgressArchive::<4096, 256, 1>::new_with_goal_observations(
        prefix.clone(),
        children.clone(),
        sources.clone(),
    )
    .expect("portable complete sources");
    let bytes = progress.encode().expect("bundle");
    let (_, digest) =
        TaskProgressArchive::<4096, 256, 1>::decode_with_digest(&bytes).expect("canonical bundle");
    let reference = MemorySourceReference::new(
        MemoryScope::new(
            root.declaration().identity().principal(),
            RobotId::new(1).expect("robot"),
        )
        .expect("scope"),
        root.declaration().identity(),
        MemorySourceKind::Task,
        digest,
        StateVersion::new(2),
        owner.goal.completion().expect("completion").confirmed_at(),
    )
    .expect("reference");
    let projection = transition_replay::progress_source(&reference, &root, &bytes)
        .expect("cold portable progress and goal source replay");
    assert!(projection.body().contains("final_return_confirmed=true"));
    assert!(TaskProgressArchive::<4096, 256, 1>::new(prefix.clone(), children).is_err());
    let mut foreign = sources.clone();
    foreign[0] = kinetra_protocol::TaskGoalObservationArchive::new(
        root.runtime_id(),
        kinetra_core::RuntimeGenerationId::new(999).expect("foreign generation"),
        observations[0].clone(),
    );
    assert!(
        TaskProgressArchive::<4096, 256, 1>::new_with_goal_observations(
            prefix.clone(),
            Vec::new(),
            foreign
        )
        .is_err()
    );
    let file = directory.join(format!(
        "goal-observation-{:032x}.pb",
        observations[0].id().as_u128()
    ));
    let original = fs::read(&file).expect("original source");
    fs::write(&file, b"corrupt").expect("fixture corrupt");
    assert!(goal_sources::read(&root, &prefix, &directory).is_err());
    fs::write(&file, &original).expect("restore own fixture");
    for raw in prefix.records() {
        let op = transition_codec::decode(raw, &owner.capabilities).expect("canonical record");
        let mut changed = raw.to_vec();
        if matches!(
            op.operation(),
            kinetra_runtime::TaskReplayOperation::AcceptObservedGoal { .. }
        ) {
            assert!(raw.starts_with(b"KTR2"));
            changed[..4].copy_from_slice(b"KTR1");
        } else {
            assert!(raw.starts_with(b"KTR1"));
            changed[..4].copy_from_slice(b"KTR2");
        }
        assert!(transition_codec::decode(&changed, &owner.capabilities).is_err());
    }
    if retained.is_some() {
        fs::write(directory.join("complete-progress.pb"), &bytes)
            .expect("retained complete portable progress fixture");
        fs::write(
            directory.join("complete-progress.sha256"),
            digest
                .iter()
                .fold(String::with_capacity(64), |mut text, byte| {
                    use std::fmt::Write;
                    write!(&mut text, "{byte:02x}").expect("string formatting");
                    text
                }),
        )
        .expect("whole bundle digest");
    } else {
        fs::remove_dir_all(directory).expect("own fixture cleanup");
    }
}
#[test]
fn new_owner_measurement_that_also_expires_still_stops_and_retains_physical_outcome() {
    let mut owner = owner();
    owner.goal_evidence = TaskGoalEvidencePolicy::IndependentObservation;
    let mut time = 0;
    owner
        .refresh_world(at(0), Duration::from_secs(30))
        .expect("truth");
    owner
        .start_step(
            owner
                .selection(WorldEntityId::from_u128(4), at(0))
                .expect("selection"),
            at(0),
        )
        .expect("motion");
    loop {
        time += 20_000_000;
        if owner.tick(at(time)).expect("tick") {
            break;
        }
    }
    let mut count = 0;
    let error = owner
        .settle_step(|| {
            count += 1;
            at(time + if count < 3 { 200_000_000 } else { 250_000_000 })
        })
        .expect_err("new sample expires at own TTL");
    let OwnerError::Goal {
        source, outcome, ..
    } = error
    else {
        panic!("retained goal rejection")
    };
    assert!(matches!(
        *source,
        kinetra_runtime::VisitGoalError::Freshness(_)
    ));
    assert_eq!(
        outcome.settlement().kind(),
        kinetra_runtime::ChildSettlementKind::VerifiedSuccess
    );
    assert_eq!(owner.phase(), TaskPlanPhase::Stopped);
    assert!(!owner.goal.visited(WorldEntityId::from_u128(4)));
    assert!(owner.goal_observations[0].is_some());
}

#[test]
fn explicit_new_root_cannot_use_old_goal_operations_and_legacy_root_cannot_use_new_sources() {
    let mut owner = owner();
    let mut time = 0;
    let physical = tests::move_to(&mut owner, WorldEntityId::from_u128(4), &mut time);
    let runtime = kinetra_core::RuntimeId::new(1).expect("runtime");
    let generation = kinetra_core::RuntimeGenerationId::new(2).expect("generation");
    let newroot = TaskOriginArchive::new_with_goal_observations(
        runtime,
        generation,
        owner.task.declaration().clone(),
        owner.goal.home_anchor().clone(),
    )
    .expect("explicit new policy");
    let records = owner
        .task
        .journal()
        .records()
        .map(|r| transition_codec::encode(r).expect("old record"))
        .collect::<Vec<_>>();
    let archive = TaskTransitionArchive::new(
        newroot.clone(),
        records,
        owner.task.journal().produced_count(),
        false,
    )
    .expect("untrusted new root/old operation assertions");
    let (_, profile, config) = setup::replay_context(newroot.declaration()).expect("config");
    assert!(
        transition_replay::replay_observed(
            &archive,
            &newroot,
            &[physical],
            &owner.capabilities,
            &profile,
            config,
            &[]
        )
        .is_err()
    );
    let oldroot = TaskOriginArchive::new(
        runtime,
        generation,
        owner.task.declaration().clone(),
        owner.goal.home_anchor().clone(),
    )
    .expect("old policy");
    let measurement = owner
        .sample_goal(0, &physical, at(time + 1))
        .expect("actually new fixture measurement");
    assert!(
        transition_replay::replay_observed(
            &archive,
            &oldroot,
            &[physical],
            &owner.capabilities,
            &profile,
            config,
            &[measurement]
        )
        .is_err()
    );
}
