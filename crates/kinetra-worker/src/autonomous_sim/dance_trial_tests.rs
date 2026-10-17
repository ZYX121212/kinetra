//! Actual trusted isolated trials and hostile evidence substitutions.
use super::*;
#[test]
fn execution_profile_reports_actual_proportional_deceleration_and_stricter_stop_conditions() {
    use kinetra_core::{MotionAction, PlanarPose};
    let (compiled, _) = fixture().expect("scope");
    let at = compiled.compiled_at();
    let map = compiled.origin().state().pose().frame();
    let body = compiled.origin().state().velocity().frame();
    let pose = PlanarPose::new(map, 0.0, 0.0, 0.0).expect("origin");
    let snapshot = StateSnapshot::with_ttl(
        pose,
        StateVersion::new(1),
        StateSourceId::from_u128(1),
        at,
        STEP,
    )
    .expect("actual input window");
    let policy =
        ExecutionProfile::policy(PolicyId::from_u128(1), body).expect("actual configured policy");
    let description = ExecutionProfile::description();
    assert_eq!(description["position_tolerance_mm"], 5);
    assert_eq!(description["heading_tolerance_milliradians"], 5);
    assert_eq!(
        description["step_nanos"],
        u64::try_from(STEP.as_nanos()).expect("bounded step")
    );
    for (distance, speed) in [(0.1, 0.25), (0.06, 0.24), (0.02, 0.08), (0.006, 0.024)] {
        let target = PlanarPose::new(map, distance, 0.0, 0.0).expect("target");
        let output = policy
            .evaluate(
                ActionId::from_u128(1),
                &snapshot,
                at,
                MotionIntent::MoveTo { target },
            )
            .expect("configured response");
        let MotionAction::ApplyVelocity { velocity } = output.action() else {
            panic!("not yet within policy tolerance");
        };
        assert!((velocity.x_meters_per_second() - speed).abs() < 1e-12);
    }
    for (distance, heading, stationary) in [
        (0.004, 0.004, true),
        (0.004, 0.006, false),
        (0.006, 0.004, false),
    ] {
        let target = PlanarPose::new(map, distance, 0.0, heading).expect("target");
        let output = policy
            .evaluate(
                ActionId::from_u128(2),
                &snapshot,
                at,
                MotionIntent::MoveTo { target },
            )
            .expect("boundary");
        assert_eq!(matches!(output.action(), MotionAction::Stop), stationary);
    }
    println!(
        "learning_execution_profile actual_policy=true proportional_deceleration=true stop_requires_both_policy_tolerances=true verifier_tolerance_not_stop=true configuration_unchanged=true provider=none"
    );
}
#[test]
fn isolated_trial_replays_cues_preserves_formal_origin_and_original_budget() {
    let (compiled, mut budget) = fixture().expect("fixture");
    let original = compiled.origin().clone();
    let trial = run(&compiled, &mut budget, &mut |_| false).expect("actual isolated trial");
    let report = &trial.report;
    for (episode, identity) in trial.episodes.iter().zip(report.identities()) {
        assert_eq!(episode.episode_id(), identity.episode());
        assert_eq!(
            CausalReplay::replay(identity.execution(), episode.events(), episode.event_loss())
                .expect("retained original episode")
                .phase(),
            ReplayPhase::Completed
        );
    }
    assert_ne!(report.device(), compiled.candidate().scope().device());
    assert_eq!(report.compiled().origin(), &original);
    assert_eq!(report.compiled().candidate(), compiled.candidate());
    assert_eq!(report.receipts().len(), 2);
    assert!(
        report
            .final_feedback()
            .observed_at()
            .checked_duration_since(compiled.cues()[1].release_at())
            .is_ok()
    );
    assert_eq!(budget.used(TaskWorkKind::SimulationTrial), 1);
    assert_eq!(budget.used(TaskWorkKind::MotionAttempt), 2);
    assert!(report.final_feedback().state().velocity().is_stationary());
}
#[test]
fn cancellation_does_not_produce_a_success_or_refund_original_trial() {
    let (compiled, mut budget) = fixture().expect("fixture");
    let error = run(&compiled, &mut budget, &mut |at| {
        at.as_nanos() >= 100_000_000
    })
    .expect_err("cancelled");
    let OwnerError::Setup { source, .. } = error else {
        panic!("retained stop evidence");
    };
    let stop = cause::<StoppedTrial>(source.as_ref())
        .expect("actual stop proof in preserved source chain");
    assert!(stop.observation.velocity().is_stationary());
    assert_eq!(budget.used(TaskWorkKind::SimulationTrial), 1);
    assert_eq!(budget.used(TaskWorkKind::MotionAttempt), 1);
}

fn actual_report() -> DanceTrialReport {
    let (compiled, mut budget) = fixture().expect("fixture");
    run(&compiled, &mut budget, &mut |_| false)
        .expect("actual trusted trial")
        .report
}
fn evaluator(report: &DanceTrialReport) -> DanceTrialEvaluator {
    DanceTrialEvaluator::new(
        report.compiled().clone(),
        report.device(),
        report.identities(),
        Duration::from_millis(100),
    )
    .expect("fresh evaluator for testing original evidence")
}
#[test]
fn rejects_formal_device_duplicate_identities_and_wrong_receipt_then_stays_closed() {
    use kinetra_runtime::DanceTrialError;
    let report = actual_report();
    assert!(matches!(
        DanceTrialEvaluator::new(
            report.compiled().clone(),
            report.compiled().candidate().scope().device(),
            report.identities(),
            STEP
        ),
        Err(DanceTrialError::Scope)
    ));
    assert!(matches!(
        DanceTrialEvaluator::new(
            report.compiled().clone(),
            report.device(),
            &[report.identities()[0]; 2],
            STEP
        ),
        Err(DanceTrialError::Scope)
    ));
    let mut trial = evaluator(&report);
    assert_eq!(
        trial.arrive(report.receipts()[1].clone()),
        Err(DanceTrialError::Scope)
    );
    assert_eq!(
        trial.arrive(report.receipts()[0].clone()),
        Err(DanceTrialError::Closed)
    );
    assert!(trial.finish().is_err());
}
#[test]
fn duplicate_receipt_and_missing_hold_cannot_become_a_completed_trial() {
    use kinetra_runtime::DanceTrialError;
    let report = actual_report();
    let mut trial = evaluator(&report);
    trial
        .arrive(report.receipts()[0].clone())
        .expect("original arrival");
    assert_eq!(
        trial.arrive(report.receipts()[0].clone()),
        Err(DanceTrialError::Order)
    );
    assert!(trial.finish().is_err());
    let mut trial = evaluator(&report);
    trial.arrive(report.receipts()[0].clone()).expect("arrival");
    let late = report
        .hold_samples()
        .iter()
        .find(|sample| {
            sample
                .observed_at()
                .checked_duration_since(report.compiled().cues()[0].release_at())
                .is_ok()
        })
        .expect("end hold");
    assert_eq!(
        trial.observe_hold(late, late.observed_at()),
        Err(DanceTrialError::SampleGap)
    );
    assert!(trial.finish().is_err());
}
#[test]
fn drift_stale_feedback_and_retimestamping_fail_even_after_verified_arrival() {
    use kinetra_core::{MotionObservation, PlanarPose};
    use kinetra_runtime::DanceTrialError;
    let report = actual_report();
    let first = &report.hold_samples()[0];
    let observation = first.state();
    let original = observation.pose();
    let drifted = StateSnapshot::with_ttl(
        MotionObservation::new(
            report.device(),
            first.observed_at(),
            PlanarPose::new(
                original.frame(),
                original.x_meters() + 0.1,
                original.y_meters(),
                original.heading_radians(),
            )
            .expect("drift pose"),
            observation.velocity(),
        ),
        first.version(),
        first.source(),
        first.observed_at(),
        STEP,
    )
    .expect("drift snapshot");
    let mut trial = evaluator(&report);
    trial.arrive(report.receipts()[0].clone()).expect("arrival");
    assert_eq!(
        trial.observe_hold(&drifted, drifted.observed_at()),
        Err(DanceTrialError::Outcome)
    );
    let mut trial = evaluator(&report);
    trial.arrive(report.receipts()[0].clone()).expect("arrival");
    assert_eq!(
        trial.observe_hold(
            first,
            first.observed_at().checked_add(STEP).expect("expiry")
        ),
        Err(DanceTrialError::Feedback)
    );
    let retimestamped = StateSnapshot::with_ttl(
        *first.state(),
        first.version(),
        first.source(),
        first
            .observed_at()
            .checked_add(Duration::from_millis(1))
            .expect("changed time"),
        STEP,
    )
    .expect("wrapper");
    let mut trial = evaluator(&report);
    trial.arrive(report.receipts()[0].clone()).expect("arrival");
    assert_eq!(
        trial.observe_hold(&retimestamped, retimestamped.observed_at()),
        Err(DanceTrialError::Scope)
    );
}
#[test]
fn successful_trials_retain_all_hold_lineage_and_cannot_reuse_formal_receipts() {
    use kinetra_runtime::DanceTrialError;
    let report = actual_report();
    assert!(report.hold_samples().len() > 100);
    let mut trial = DanceTrialEvaluator::new(
        report.compiled().clone(),
        DeviceId::from_u128(999),
        report.identities(),
        Duration::from_millis(100),
    )
    .expect("different trial");
    assert_eq!(
        trial.arrive(report.receipts()[0].clone()),
        Err(DanceTrialError::Scope)
    );
    assert!(trial.finish().is_err());
}

#[test]
fn static_speed_bound_does_not_prove_actual_arrival_timing() {
    use kinetra_core::{DanceCandidate, DanceCue};
    let (original, mut budget) = fixture().expect("fixture");
    let candidate = original.candidate();
    let first = candidate.cues()[0];
    let shortened = DanceCandidate::new(
        candidate.scope(),
        candidate.reference().clone(),
        &[
            DanceCue::new(first.offset(), Duration::from_millis(900), first.hold_for())
                .expect("kinematic deadline"),
            candidate.cues()[1],
        ],
    )
    .expect("new timed candidate");
    let compiled = kinetra_runtime::PlanarDanceBody::new(
        candidate.scope().device(),
        candidate.scope().body_version(),
        first.offset().frame(),
        0.5,
        0.25,
        0.25,
    )
    .expect("same body")
    .compile(
        &shortened,
        candidate.scope().task(),
        original.origin(),
        original.compiled_at(),
    )
    .expect("necessary speed bound passes");
    assert!(run(&compiled, &mut budget, &mut |_| false).is_err());
    assert_eq!(budget.used(TaskWorkKind::SimulationTrial), 1);
    assert_eq!(budget.used(TaskWorkKind::MotionAttempt), 1);
}

#[test]
fn original_trial_quota_is_exhausted_without_device_work_or_a_reset() {
    let (compiled, mut budget) = fixture().expect("fixture");
    for _ in 0..2 {
        budget
            .reserve(TaskWorkKind::SimulationTrial, compiled.compiled_at())
            .expect("original attempt");
    }
    assert!(run(&compiled, &mut budget, &mut |_| false).is_err());
    assert_eq!(budget.used(TaskWorkKind::SimulationTrial), 2);
    assert_eq!(budget.used(TaskWorkKind::MotionAttempt), 0);
}

#[test]
fn excess_hold_samples_fail_without_overwriting_original_evidence() {
    use kinetra_core::MotionObservation;
    use kinetra_runtime::DanceTrialError;
    let report = actual_report();
    let mut trial = evaluator(&report);
    trial.arrive(report.receipts()[0].clone()).expect("arrival");
    let first = &report.hold_samples()[0];
    let mut at = first.observed_at();
    for version in 1..=6_064 {
        let observed = MotionObservation::new(
            report.device(),
            at,
            first.state().pose(),
            first.state().velocity(),
        );
        let sample = StateSnapshot::with_ttl(
            observed,
            StateVersion::new(version),
            first.source(),
            at,
            STEP,
        )
        .expect("sample");
        assert_eq!(trial.observe_hold(&sample, at), Ok(false));
        at = at
            .checked_add(Duration::from_nanos(1))
            .expect("bounded time");
    }
    let observed = MotionObservation::new(
        report.device(),
        at,
        first.state().pose(),
        first.state().velocity(),
    );
    let sample =
        StateSnapshot::with_ttl(observed, StateVersion::new(6_065), first.source(), at, STEP)
            .expect("last sample");
    assert_eq!(
        trial.observe_hold(&sample, at),
        Err(DanceTrialError::SampleCapacity)
    );
    assert!(trial.finish().is_err());
}

#[test]
fn second_trial_has_independent_identities_and_consumes_the_same_task_budget() {
    use kinetra_core::MotionObservation;
    let (compiled, mut budget) = fixture().expect("fixture");
    let first = run(&compiled, &mut budget, &mut |_| false).expect("first trial");
    let at = first
        .report
        .final_feedback()
        .observed_at()
        .checked_add(STEP)
        .expect("later trial");
    let formal = compiled.origin();
    let origin = StateSnapshot::with_ttl(
        MotionObservation::new(
            compiled.candidate().scope().device(),
            at,
            formal.state().pose(),
            formal.state().velocity(),
        ),
        StateVersion::new(2),
        formal.source(),
        at,
        STEP,
    )
    .expect("new formal observation");
    let adapted = kinetra_runtime::PlanarDanceBody::new(
        compiled.candidate().scope().device(),
        compiled.candidate().scope().body_version(),
        formal.state().velocity().frame(),
        0.5,
        0.25,
        0.25,
    )
    .expect("same body")
    .compile(
        compiled.candidate(),
        compiled.candidate().scope().task(),
        &origin,
        at,
    )
    .expect("revalidate current origin");
    let second = run(&adapted, &mut budget, &mut |_| false).expect("second trial");
    assert_ne!(first.report.device(), second.report.device());
    for old in first.report.identities() {
        assert!(
            second
                .report
                .identities()
                .iter()
                .all(|new| old.execution() != new.execution() && old.episode() != new.episode())
        );
    }
    assert_eq!(
        second.report.compiled().candidate().scope().task(),
        first.report.compiled().candidate().scope().task()
    );
    assert_eq!(budget.used(TaskWorkKind::SimulationTrial), 2);
    assert_eq!(budget.used(TaskWorkKind::MotionAttempt), 4);
    assert!(run(&adapted, &mut budget, &mut |_| false).is_err());
    assert_eq!(budget.used(TaskWorkKind::SimulationTrial), 2);
}

#[test]
fn loose_or_substituted_verification_cannot_replace_original_arrival_feedback() {
    use kinetra_core::{ExecutionReceipt, MotionObservation, PlanarPose};
    use kinetra_runtime::{DanceTrialError, MotionVerificationConfig, MotionVerifier};
    let report = actual_report();
    let original = &report.receipts()[0];
    let observation = original.observation();
    let target = original.verification().target();
    let shifted = MotionObservation::new(
        report.device(),
        observation.observed_at(),
        PlanarPose::new(
            target.frame(),
            target.x_meters() + 0.03,
            target.y_meters(),
            target.heading_radians(),
        )
        .expect("shifted arrival"),
        observation.velocity(),
    );
    let loose = MotionVerifier::new(
        MotionVerificationConfig::new(0.1, 0.1, 0.1, 0.1).expect("loose verifier"),
    )
    .verify(
        target,
        original.acknowledgement(),
        shifted,
        original.recorded_at(),
    )
    .expect("loosely verified");
    let receipt = ExecutionReceipt::new(
        original.action_evidence(),
        original.acknowledgement(),
        shifted,
        loose,
        original.recorded_at(),
    )
    .expect("causally coherent receipt");
    let mut trial = evaluator(&report);
    assert_eq!(trial.arrive(receipt), Err(DanceTrialError::Outcome));
    let substituted = ExecutionReceipt::new(
        original.action_evidence(),
        original.acknowledgement(),
        shifted,
        *original.verification(),
        original.recorded_at(),
    )
    .expect("generic receipt preserves causal time only");
    let mut trial = evaluator(&report);
    assert_eq!(trial.arrive(substituted), Err(DanceTrialError::Outcome));
}

#[test]
fn formal_evaluation_rejects_trial_identity_reuse_and_substituted_revision() {
    use kinetra_core::{DanceCandidate, DanceCandidateScope, SkillRevision};
    let report = actual_report();
    assert!(
        DanceTrialEvaluator::for_execution(
            report.compiled().clone(),
            &report,
            report.identities(),
            Duration::from_millis(100)
        )
        .is_err()
    );
    let fresh_compiled = fresh_formal(report.compiled(), &report);
    let compiled = &fresh_compiled;
    assert!(
        DanceTrialEvaluator::for_execution(
            compiled.clone(),
            &report,
            report.identities(),
            Duration::from_millis(100)
        )
        .is_err()
    );
    let fresh: Vec<_> = report
        .identities()
        .iter()
        .map(|identity| {
            DanceTrialCueIdentity::new(
                ExecutionId::from_u128(identity.execution().as_u128() + 50_000_000),
                EpisodeId::from_u128(identity.episode().as_u128() + 50_000_000),
            )
        })
        .collect();
    assert!(
        DanceTrialEvaluator::for_execution(
            compiled.clone(),
            &report,
            &fresh,
            Duration::from_millis(100)
        )
        .is_ok()
    );
    let original = compiled.candidate();
    let scope = original.scope();
    let changed = DanceCandidate::new(
        DanceCandidateScope::new(
            scope.task(),
            scope.device(),
            scope.body_version(),
            SkillRevision::new(2).expect("revision"),
            scope.created_at(),
        )
        .expect("scope"),
        original.reference().clone(),
        original.cues(),
    )
    .expect("changed");
    let body = kinetra_runtime::PlanarDanceBody::new(
        scope.device(),
        scope.body_version(),
        original.cues()[0].offset().frame(),
        0.25,
        0.25,
        0.25,
    )
    .expect("body");
    let changed = body
        .compile(
            &changed,
            scope.task(),
            compiled.origin(),
            compiled.compiled_at(),
        )
        .expect("compiled");
    assert!(
        DanceTrialEvaluator::for_execution(changed, &report, &fresh, Duration::from_millis(100))
            .is_err()
    );
}
#[test]
fn independent_cancellation_stops_formal_owner_and_does_not_refund_motion() {
    let (compiled, mut budget) = fixture().expect("fixture");
    let trial = run(&compiled, &mut budget, &mut |_| false).expect("trial");
    let compiled = fresh_formal(&compiled, &trial.report);
    let cancel_at = compiled.compiled_at().as_nanos() + 100_000_000;
    let anchor = compiled.origin().state();
    let mut device = SimMobileBase::new(
        compiled.candidate().scope().device(),
        anchor.pose().frame(),
        anchor.velocity().frame(),
        anchor.pose(),
        compiled.compiled_at(),
    )
    .expect("formal device");
    let error = execute(
        &compiled,
        &trial.report,
        &mut budget,
        &mut device,
        &mut |at| at.as_nanos() >= cancel_at,
    )
    .expect_err("cancelled formal");
    let OwnerError::Setup { source, .. } = error else {
        panic!("stop receipt")
    };
    assert!(
        cause::<StoppedTrial>(source.as_ref())
            .expect("stop in preserved source chain")
            .observation
            .velocity()
            .is_stationary()
    );
    assert!(
        device
            .observe()
            .expect("formal actual state")
            .velocity()
            .is_stationary()
    );
    assert_eq!(budget.used(TaskWorkKind::SimulationTrial), 1);
    assert_eq!(budget.used(TaskWorkKind::MotionAttempt), 3);
}

fn fresh_formal(compiled: &CompiledDance, report: &DanceTrialReport) -> CompiledDance {
    let at = report.final_feedback().observed_at();
    let original = compiled.origin();
    let anchor = original.state();
    let observation = kinetra_core::MotionObservation::new(
        compiled.candidate().scope().device(),
        at,
        anchor.pose(),
        anchor.velocity(),
    );
    let origin = StateSnapshot::with_ttl(
        observation,
        StateVersion::new(2),
        original.source(),
        at,
        Duration::from_millis(100),
    )
    .expect("fresh original formal state");
    let scope = compiled.candidate().scope();
    kinetra_runtime::PlanarDanceBody::new(
        scope.device(),
        scope.body_version(),
        anchor.velocity().frame(),
        0.25,
        0.25,
        0.25,
    )
    .expect("body")
    .compile(compiled.candidate(), scope.task(), &origin, at)
    .expect("formal compilation")
}

fn cause<'a, T: std::error::Error + 'static>(
    mut error: &'a (dyn std::error::Error + 'static),
) -> Option<&'a T> {
    loop {
        if let Some(value) = error.downcast_ref::<T>() {
            return Some(value);
        }
        error = error.source()?;
    }
}
