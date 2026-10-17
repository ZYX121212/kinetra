use super::*;

fn loaded(failures: u32) -> (Manager, crate::ResourceRegistry<1>, Rc<Calls>) {
    let mut manager = manager();
    let mut registry = deployment_registry();
    let calls = Rc::new(Calls::default());
    let mut backend = Backend::new(1, &calls);
    backend.cleanup_failures = failures;
    initial(
        &mut manager,
        &mut registry,
        backend,
        30,
        &[1, 2, 3, 4, 5, 6],
    )
    .expect("initial model");
    (manager, registry, calls)
}

fn upgraded(health_until: u64) -> (Manager, crate::ResourceRegistry<1>, Rc<Calls>) {
    let mut manager = manager();
    let mut registry = deployment_registry();
    let calls = Rc::new(Calls::default());
    manager
        .load_initial_observed(
            &mut registry,
            correlation(1),
            ExecutionId::from_u128(1),
            4,
            descriptor_revision(1),
            Backend::new(1, &calls),
            time(30),
            time(health_until),
            clock(&[1, 2, 3, 4, 5, 6]),
        )
        .expect("initial model");
    manager
        .upgrade_observed(
            &mut registry,
            correlation(2),
            ExecutionId::from_u128(2),
            4,
            descriptor_revision(2),
            Backend::new(2, &calls),
            time(30),
            time(1000),
            clock(&[7, 8, 9, 10, 11, 12]),
        )
        .expect("warm rollback");
    (manager, registry, calls)
}

fn unload(
    manager: &mut Manager,
    registry: &mut crate::ResourceRegistry<1>,
    deadline: u64,
    samples: &[u64],
) -> Result<kinetra_core::ModelDeploymentReceipt, ModelDeploymentManagerError> {
    manager.unload_active_observed(
        registry,
        correlation(3),
        ExecutionId::from_u128(3),
        4,
        time(deadline),
        clock(samples),
    )
}

fn rollback(
    manager: &mut Manager,
    registry: &mut crate::ResourceRegistry<1>,
    deadline: u64,
    samples: &[u64],
) -> Result<kinetra_core::ModelDeploymentReceipt, ModelDeploymentManagerError> {
    manager.rollback_observed(
        registry,
        correlation(3),
        ExecutionId::from_u128(3),
        4,
        time(deadline),
        clock(samples),
    )
}

#[test]
fn observed_unload_removes_only_the_admitted_slot_after_finalization() {
    for active in [false, true] {
        let (mut manager, mut registry, calls) = upgraded(1000);
        let receipt = if active {
            unload(&mut manager, &mut registry, 30, &[13, 14, 15])
        } else {
            manager.unload_rollback_observed(
                &mut registry,
                correlation(3),
                ExecutionId::from_u128(3),
                4,
                time(30),
                clock(&[13, 14, 15]),
            )
        }
        .expect("observed unload");
        assert_eq!(receipt.started_at(), time(13));
        assert_eq!(receipt.completed_at(), time(15));
        assert_eq!(receipt.outcome(), ModelDeploymentOutcome::Committed);
        assert_eq!(manager.active_descriptor().is_none(), active);
        assert_eq!(manager.rollback_descriptor().is_none(), !active);
        assert_eq!(calls.unload.get(), 1);
        assert_eq!(calls.drops.get(), 1);
        assert!(
            registry
                .active_lease(deployment_requirement().resource_id())
                .is_none()
        );
    }
}

#[test]
fn late_unload_retains_closed_selection_and_fresh_finalization_never_repeats_backend() {
    for (samples, deterministic) in [(&[7, 10, 11][..], false), (&[7, 8, 10][..], true)] {
        let (mut manager, mut registry, calls) = loaded(0);
        let receipt = unload(&mut manager, &mut registry, 10, samples).expect("late result");
        assert_eq!(
            receipt.outcome(),
            ModelDeploymentOutcome::Rejected(
                ModelDeploymentFailureReason::OperationDeadlineExceeded
            )
        );
        assert_eq!(receipt.before(), receipt.after());
        assert_eq!(
            manager.active_lifecycle(),
            Some(ModelLifecycleState::Unloaded)
        );
        assert_eq!(calls.drops.get(), 0);
        let finalization = if deterministic {
            manager.unload_active(
                &mut registry,
                correlation(4),
                ExecutionId::from_u128(4),
                4,
                ModelUnloadTiming::new(time(12), time(13)).expect("timing"),
            )
        } else {
            unload(&mut manager, &mut registry, 30, &[12, 13])
        }
        .expect("fresh admitted finalization");
        assert_eq!(finalization.outcome(), ModelDeploymentOutcome::Committed);
        assert!(manager.active_descriptor().is_none());
        assert_eq!(calls.unload.get(), 1);
        assert_eq!(calls.drops.get(), 1);
    }
}

#[test]
fn interrupted_unload_preserves_success_or_failure_at_each_clock_boundary() {
    for failures in [0, 1] {
        for samples in [&[7, 0][..], &[7, 8, 0][..]] {
            let (mut manager, mut registry, calls) = loaded(failures);
            assert!(unload(&mut manager, &mut registry, 30, samples).is_err());
            assert_eq!(calls.unload.get(), 1);
            assert_eq!(manager.emitted_receipt_count(), 1);
            assert!(matches!(
                unload(&mut manager, &mut registry, 30, &[9]),
                Err(ModelDeploymentManagerError::PendingSelectedObservation)
            ));
            assert!(
                manager
                    .complete_selected_operation_observed(&mut registry, || time(0))
                    .is_err()
            );
            let receipt = manager
                .complete_selected_operation_observed(&mut registry, || time(10))
                .expect("saved result finalization");
            assert_eq!(receipt.correlation_id(), correlation(3));
            assert_eq!(receipt.execution_id(), ExecutionId::from_u128(3));
            assert_eq!(receipt.started_at(), time(7));
            assert_eq!(receipt.completed_at(), time(10));
            assert_eq!(calls.unload.get(), 1);
            let expected = if failures == 0 {
                ModelDeploymentOutcome::Committed
            } else {
                ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::UnloadBackend(
                    ModelBackendFailureCode::Cancellation,
                ))
            };
            assert_eq!(receipt.outcome(), expected);
            if failures != 0 {
                let retry = unload(&mut manager, &mut registry, 30, &[11, 12, 13])
                    .expect("separate admitted backend retry");
                assert_eq!(retry.outcome(), ModelDeploymentOutcome::Committed);
                assert_eq!(calls.unload.get(), 2);
            }
            assert!(matches!(
                manager.complete_selected_operation_observed(&mut registry, || time(14)),
                Err(ModelDeploymentManagerError::NoPendingSelectedObservation)
            ));
        }
    }
}

#[test]
fn selected_clock_recovery_respects_reassigned_coordinator_and_retains_ownership() {
    let (mut manager, mut registry, calls) = loaded(0);
    assert!(unload(&mut manager, &mut registry, 10, &[7, 0]).is_err());
    manager
        .mark_active_failed(time(8))
        .expect("health failure is not blocked by pending evidence");
    // Deliberate loss injection after the synchronous stand-in has returned.
    // Expiry alone must never make its retained coordinator reusable.
    let original = registry
        .active_lease(deployment_requirement().resource_id())
        .expect("retained operation");
    assert!(
        !registry
            .expire(original.resource_id(), time(11))
            .expect("deadline is not retirement")
    );
    registry
        .release(original, original.execution_id())
        .expect("explicit exact-owner fault injection");
    let other = ExecutionId::from_u128(99);
    let lease = registry
        .acquire_model_deployment_resource(
            deployment_requirement(),
            other,
            4,
            time(11),
            time(30),
            time(11),
        )
        .expect("reassigned coordinator");
    let receipt = manager
        .complete_selected_operation_observed(&mut registry, || time(12))
        .expect("cached backend result");
    assert_eq!(
        receipt.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::ResourceReleaseFailed)
    );
    assert_eq!(
        manager.active_lifecycle(),
        Some(ModelLifecycleState::Unloaded)
    );
    assert_eq!(calls.unload.get(), 1);
    assert_eq!(calls.drops.get(), 0);
    assert_eq!(
        registry.active_lease(deployment_requirement().resource_id()),
        Some(lease)
    );
    let conflict = unload(&mut manager, &mut registry, 25, &[13]).expect("conflict receipt");
    assert_eq!(
        conflict.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::ResourceUnavailable)
    );
    assert_eq!(calls.unload.get(), 1);
    registry.release(lease, other).expect("exact owner");
    assert_eq!(
        unload(&mut manager, &mut registry, 30, &[14, 15])
            .expect("new lease")
            .outcome(),
        ModelDeploymentOutcome::Committed
    );
    assert_eq!(calls.unload.get(), 1);
}

#[test]
fn post_release_recovery_does_not_release_a_new_owner_or_forge_lease_coverage() {
    let (mut manager, mut registry, calls) = loaded(0);
    assert!(unload(&mut manager, &mut registry, 10, &[7, 8, 0]).is_err());
    let other = ExecutionId::from_u128(99);
    let lease = registry
        .acquire_model_deployment_resource(
            deployment_requirement(),
            other,
            4,
            time(9),
            time(30),
            time(9),
        )
        .expect("next owner after release");
    let receipt = manager
        .complete_selected_operation_observed(&mut registry, || time(11))
        .expect("late finalization");
    assert_eq!(
        receipt.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::OperationDeadlineExceeded)
    );
    assert_eq!(
        registry.active_lease(deployment_requirement().resource_id()),
        Some(lease)
    );
    assert_eq!(calls.unload.get(), 1);
    assert_eq!(calls.drops.get(), 0);
}

#[test]
fn observed_rollback_checks_health_before_admission_and_at_both_cutover_samples() {
    for (health_until, samples, reason, admitted) in [
        (
            13,
            &[13][..],
            ModelDeploymentFailureReason::RollbackUnavailable,
            false,
        ),
        (
            14,
            &[13, 14, 15][..],
            ModelDeploymentFailureReason::CandidateUnhealthy,
            true,
        ),
        (
            15,
            &[13, 14, 15][..],
            ModelDeploymentFailureReason::CandidateUnhealthy,
            true,
        ),
    ] {
        let (mut manager, mut registry, calls) = upgraded(health_until);
        let before = manager.snapshot().expect("selection");
        let receipt = rollback(&mut manager, &mut registry, 30, samples).expect("health rejection");
        assert_eq!(receipt.outcome(), ModelDeploymentOutcome::Rejected(reason));
        assert_eq!(receipt.lease().is_some(), admitted);
        assert_eq!(manager.snapshot().expect("unchanged"), before);
        assert_eq!(calls.unload.get(), 0);
    }
}

#[test]
fn observed_rollback_deadline_is_exclusive_before_and_after_release() {
    for samples in [&[13, 15, 16][..], &[13, 14, 15][..]] {
        let (mut manager, mut registry, _) = upgraded(1000);
        let receipt =
            rollback(&mut manager, &mut registry, 15, samples).expect("deadline rejection");
        assert_eq!(
            receipt.outcome(),
            ModelDeploymentOutcome::Rejected(
                ModelDeploymentFailureReason::OperationDeadlineExceeded
            )
        );
        assert_eq!(receipt.before(), receipt.after());
        assert_eq!(manager.active_descriptor(), Some(descriptor_revision(2)));
    }
}

#[test]
fn interrupted_rollback_never_resumes_promotion_and_new_attempt_can_swap_once() {
    for samples in [&[13, 0][..], &[13, 14, 0][..]] {
        let (mut manager, mut registry, calls) = upgraded(1000);
        assert!(rollback(&mut manager, &mut registry, 30, samples).is_err());
        manager
            .mark_active_failed(time(15))
            .expect("close failed active");
        assert!(
            manager
                .complete_selected_operation_observed(&mut registry, clock(&[16, 0]))
                .is_err()
        );
        let receipt = manager
            .complete_selected_operation_observed(&mut registry, clock(&[17, 18]))
            .expect("non-promoting recovery");
        assert_eq!(receipt.started_at(), time(13));
        assert_eq!(receipt.completed_at(), time(18));
        assert_eq!(
            receipt.outcome(),
            ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateTime)
        );
        assert_eq!(manager.active_descriptor(), Some(descriptor_revision(2)));
        let swapped =
            rollback(&mut manager, &mut registry, 30, &[19, 20, 21]).expect("fresh rollback");
        assert_eq!(swapped.outcome(), ModelDeploymentOutcome::Committed);
        assert_eq!(swapped.completed_at(), time(21));
        assert_eq!(manager.active_descriptor(), Some(descriptor_revision(1)));
        assert_eq!(manager.rollback_descriptor(), Some(descriptor_revision(2)));
        assert_eq!(calls.load.get(), 2);
        assert_eq!(calls.validate.get(), 2);
        assert_eq!(calls.unload.get(), 0);
        assert_eq!(calls.drops.get(), 0);
    }
}

#[test]
fn selected_operations_accept_coarse_clocks_but_require_positive_admission_and_slots() {
    let (mut manager, mut registry, calls) = loaded(0);
    assert!(unload(&mut manager, &mut registry, 7, &[7]).is_err());
    assert!(matches!(
        rollback(&mut manager, &mut registry, 30, &[7]),
        Err(ModelDeploymentManagerError::NoRollbackRevision)
    ));
    let receipt = manager
        .unload_active_observed(
            &mut registry,
            correlation(3),
            ExecutionId::from_u128(3),
            4,
            time(30),
            || time(7),
        )
        .expect("equal host samples");
    assert_eq!(receipt.started_at(), receipt.completed_at());
    assert_eq!(receipt.outcome(), ModelDeploymentOutcome::Committed);
    assert_eq!(calls.unload.get(), 1);
    assert!(matches!(
        unload(&mut manager, &mut registry, 30, &[8]),
        Err(ModelDeploymentManagerError::NoActiveRevision)
    ));
    let (mut manager, mut registry, _) = upgraded(1000);
    let receipt =
        rollback(&mut manager, &mut registry, 30, &[13, 13, 13]).expect("equal rollback samples");
    assert_eq!(receipt.outcome(), ModelDeploymentOutcome::Committed);
    assert_eq!(receipt.started_at(), receipt.completed_at());
}

#[test]
fn rollback_unload_recovery_cannot_remove_or_promote_the_active_slot() {
    let (mut manager, mut registry, calls) = upgraded(1000);
    assert!(
        manager
            .unload_rollback_observed(
                &mut registry,
                correlation(3),
                ExecutionId::from_u128(3),
                4,
                time(30),
                clock(&[13, 0]),
            )
            .is_err()
    );
    manager
        .mark_active_failed(time(14))
        .expect("active health report");
    let receipt = manager
        .complete_selected_operation_observed(&mut registry, || time(15))
        .expect("rollback unload recovery");
    assert_eq!(receipt.outcome(), ModelDeploymentOutcome::Committed);
    assert!(manager.rollback_descriptor().is_none());
    assert_eq!(manager.active_descriptor(), Some(descriptor_revision(2)));
    assert_eq!(
        manager.active_lifecycle(),
        Some(ModelLifecycleState::Failed)
    );
    assert_eq!(calls.unload.get(), 1);
}

#[test]
fn selected_recovery_rejects_foreign_clocks_and_preserves_latest_trusted_time() {
    let (mut manager, mut registry, calls) = loaded(0);
    let mut samples = [time(7), other_time(8)].into_iter();
    assert!(
        manager
            .unload_active_observed(
                &mut registry,
                correlation(3),
                ExecutionId::from_u128(3),
                4,
                time(30),
                || samples.next().expect("foreign completion"),
            )
            .is_err()
    );
    let mut samples = [time(10), other_time(11)].into_iter();
    assert!(
        manager
            .complete_selected_operation_observed(&mut registry, || samples
                .next()
                .expect("foreign recovery"),)
            .is_err()
    );
    assert!(
        manager
            .complete_selected_operation_observed(&mut registry, || time(9))
            .is_err()
    );
    let receipt = manager
        .complete_selected_operation_observed(&mut registry, || time(12))
        .expect("coherent recovery");
    assert_eq!(receipt.completed_at(), time(12));
    assert_eq!(receipt.outcome(), ModelDeploymentOutcome::Committed);
    assert_eq!(calls.unload.get(), 1);
}

#[test]
fn rollback_recovery_preserves_an_already_observed_health_rejection() {
    let (mut manager, mut registry, _) = upgraded(14);
    assert!(rollback(&mut manager, &mut registry, 30, &[13, 14, 0]).is_err());
    let receipt = manager
        .complete_selected_operation_observed(&mut registry, || time(16))
        .expect("original rejection");
    assert_eq!(
        receipt.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateUnhealthy)
    );
    assert_eq!(receipt.before(), receipt.after());
}

#[test]
fn rollback_resource_conflict_cannot_touch_selection_or_backend() {
    let (mut manager, mut registry, calls) = upgraded(1000);
    let lease = registry
        .acquire_model_deployment_resource(
            deployment_requirement(),
            ExecutionId::from_u128(99),
            4,
            time(13),
            time(30),
            time(13),
        )
        .expect("other owner");
    let receipt = rollback(&mut manager, &mut registry, 25, &[14]).expect("admission rejection");
    assert_eq!(
        receipt.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::ResourceUnavailable)
    );
    assert_eq!(receipt.before(), receipt.after());
    assert!(receipt.lease().is_none());
    assert_eq!(
        registry.active_lease(deployment_requirement().resource_id()),
        Some(lease)
    );
    assert_eq!(calls.load.get(), 2);
    assert_eq!(calls.validate.get(), 2);
    assert_eq!(calls.unload.get(), 0);
}
