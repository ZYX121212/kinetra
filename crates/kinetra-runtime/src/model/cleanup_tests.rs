use super::*;
use std::{cell::Cell, rc::Rc};

#[derive(Default)]
struct Calls {
    load: Cell<u32>,
    unload: Cell<u32>,
    drops: Cell<u32>,
}
struct Backend {
    inner: FakeBackend,
    validation_fails: bool,
    cleanup_failures: u32,
    calls: Rc<Calls>,
}
impl Backend {
    fn new(
        model: &ModelDescriptor,
        validation_fails: bool,
        cleanup_failures: u32,
        calls: &Rc<Calls>,
    ) -> Self {
        Self {
            inner: FakeBackend::with_descriptor(model, FakeOutcome::OnTime),
            validation_fails,
            cleanup_failures,
            calls: Rc::clone(calls),
        }
    }
}
impl Drop for Backend {
    fn drop(&mut self) {
        self.calls.drops.set(self.calls.drops.get() + 1);
    }
}
impl ModelInferenceBackend for Backend {
    fn load(&mut self, model: ModelDescriptor) -> Result<(), ModelBackendFailure> {
        self.calls.load.set(self.calls.load.get() + 1);
        self.inner.load(model)
    }
    fn validate(
        &mut self,
        model: ModelDescriptor,
        at: Timestamp,
        until: Timestamp,
    ) -> Result<ModelValidationEvidence, ModelBackendFailure> {
        if self.validation_fails {
            return Err(ModelBackendFailure::new(
                ModelBackendFailureCode::KnownAnswerMismatch,
            ));
        }
        self.inner.validate(model, at, until)
    }
    fn infer(&mut self, input: &MotionModelInput) -> Result<MotionAction, ModelBackendFailure> {
        self.inner.infer(input)
    }
    fn cancel(&mut self, id: InferenceId) -> Result<(), ModelBackendFailure> {
        self.inner.cancel(id)
    }
    fn unload(&mut self) -> Result<(), ModelBackendFailure> {
        self.calls.unload.set(self.calls.unload.get() + 1);
        if self.cleanup_failures > 0 {
            self.cleanup_failures -= 1;
            return Err(ModelBackendFailure::new(
                ModelBackendFailureCode::Cancellation,
            ));
        }
        self.inner.unload()
    }
    fn health(&self) -> ModelHealth {
        self.inner.health()
    }
}
type Manager = ModelDeploymentManager<Backend, 1, 1>;
fn manager() -> Manager {
    Manager::new(ModelId::from_u128(1), deployment_requirement()).expect("bounded manager")
}
fn unload_timing(start: u64) -> ModelUnloadTiming {
    ModelUnloadTiming::new(time(start), time(start + 1)).expect("positive cleanup interval")
}
fn failed_initial(
    manager: &mut Manager,
    registry: &mut crate::ResourceRegistry<1>,
    failures: u32,
    calls: &Rc<Calls>,
) -> kinetra_core::ModelDeploymentReceipt {
    let model = descriptor_revision(1);
    manager
        .load_initial(
            registry,
            correlation(1),
            ExecutionId::from_u128(1),
            4,
            model,
            Backend::new(&model, true, failures, calls),
            deployment_timing(1),
        )
        .expect("failed candidate receipt")
}

#[test]
fn failed_candidate_stays_owned_until_explicit_successful_cleanup() {
    let calls = Rc::new(Calls::default());
    let mut manager = manager();
    let mut registry = deployment_registry();
    let first = failed_initial(&mut manager, &mut registry, 2, &calls);
    assert_eq!(
        first.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateCleanupFailed(
            ModelBackendFailureCode::Cancellation
        ))
    );
    assert_eq!(
        manager.pending_candidate_descriptor(),
        Some(descriptor_revision(1))
    );
    assert_eq!(
        manager.pending_candidate_lifecycle(),
        Some(ModelLifecycleState::Failed)
    );
    assert!(manager.active_descriptor().is_none());
    assert!(manager.rollback_descriptor().is_none());
    assert_eq!(calls.drops.get(), 0);
    assert_eq!(
        manager.finish_recording(),
        Err(ModelDeploymentManagerError::RecordingModelsPresent)
    );
    let blocked_calls = Rc::new(Calls::default());
    let model = descriptor_revision(2);
    assert_eq!(
        manager.load_initial(
            &mut registry,
            correlation(2),
            ExecutionId::from_u128(2),
            4,
            model,
            Backend::new(&model, false, 0, &blocked_calls),
            deployment_timing(5)
        ),
        Err(ModelDeploymentManagerError::PendingCandidateCleanup)
    );
    assert_eq!(blocked_calls.load.get(), 0);
    let second = manager
        .retry_candidate_cleanup(
            &mut registry,
            correlation(3),
            ExecutionId::from_u128(3),
            4,
            unload_timing(10),
        )
        .expect("retry receipt");
    assert!(matches!(
        second.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateCleanupFailed(_))
    ));
    assert_eq!(calls.drops.get(), 0);
    let third = manager
        .retry_candidate_cleanup(
            &mut registry,
            correlation(4),
            ExecutionId::from_u128(4),
            4,
            unload_timing(12),
        )
        .expect("successful cleanup");
    assert_eq!(
        third.action(),
        ModelDeploymentAction::CleanupCandidate {
            target: ModelRevision::new(1).expect("revision")
        }
    );
    assert_eq!(third.outcome(), ModelDeploymentOutcome::Committed);
    assert_eq!(third.before(), third.after());
    assert!(manager.pending_candidate_descriptor().is_none());
    assert_eq!(calls.unload.get(), 3);
    assert_eq!(calls.drops.get(), 1);
    assert_eq!(manager.receipt_count(), 1);
    assert_eq!(manager.emitted_receipt_count(), 3);
    assert_cleanup_history(&[first, second, third]);
    assert_eq!(
        manager.retry_candidate_cleanup(
            &mut registry,
            correlation(5),
            ExecutionId::from_u128(5),
            4,
            unload_timing(14)
        ),
        Err(ModelDeploymentManagerError::NoPendingCandidateCleanup)
    );
    manager
        .load_initial(
            &mut registry,
            correlation(6),
            ExecutionId::from_u128(6),
            4,
            model,
            Backend::new(&model, false, 0, &blocked_calls),
            deployment_timing(15),
        )
        .expect("admission reopened after cleanup");
    assert_eq!(blocked_calls.load.get(), 1);
}

fn assert_cleanup_history(receipts: &[kinetra_core::ModelDeploymentReceipt; 3]) {
    let mut history = kinetra_core::ModelDeploymentHistory::<3>::new(
        ModelId::from_u128(1),
        deployment_requirement(),
    )
    .expect("history");
    for receipt in receipts {
        history.push(*receipt).expect("causal cleanup history");
    }
    assert!(history.pending_candidate_revision().is_none());
    assert_eq!(
        history.snapshot(),
        kinetra_core::ModelDeploymentSnapshot::default()
    );
}

#[test]
fn failed_upgrade_preserves_active_model_and_does_not_block_its_unload() {
    let active_calls = Rc::new(Calls::default());
    let pending_calls = Rc::new(Calls::default());
    let mut manager = manager();
    let mut registry = deployment_registry();
    let first = descriptor_revision(1);
    manager
        .load_initial(
            &mut registry,
            correlation(1),
            ExecutionId::from_u128(1),
            4,
            first,
            Backend::new(&first, false, 0, &active_calls),
            deployment_timing(1),
        )
        .expect("active revision");
    let second = descriptor_revision(2);
    let rejected = manager
        .upgrade(
            &mut registry,
            correlation(2),
            ExecutionId::from_u128(2),
            4,
            second,
            Backend::new(&second, true, 1, &pending_calls),
            deployment_timing(5),
        )
        .expect("failed upgrade");
    assert_eq!(rejected.before(), rejected.after());
    assert_eq!(manager.active_descriptor(), Some(first));
    assert!(manager.rollback_descriptor().is_none());
    assert_eq!(manager.pending_candidate_descriptor(), Some(second));
    let receipt = manager
        .run_observed(&input(9, 20), &ModelResourceLeaseSet::default(), || {
            time(11)
        })
        .expect("active model remains usable");
    assert!(matches!(
        receipt.outcome(),
        ModelInferenceOutcome::Completed(_)
    ));
    manager
        .unload_active(
            &mut registry,
            correlation(3),
            ExecutionId::from_u128(3),
            4,
            unload_timing(12),
        )
        .expect("shutdown may unload active model");
    assert_eq!(active_calls.drops.get(), 1);
    assert_eq!(pending_calls.drops.get(), 0);
    assert!(manager.active_descriptor().is_none());
    manager
        .retry_candidate_cleanup(
            &mut registry,
            correlation(4),
            ExecutionId::from_u128(4),
            4,
            unload_timing(14),
        )
        .expect("retained candidate cleanup");
    assert_eq!(pending_calls.drops.get(), 1);
}

#[test]
fn cleanup_retry_respects_resource_conflicts_and_time_before_backend() {
    let calls = Rc::new(Calls::default());
    let mut manager = manager();
    let mut registry = deployment_registry();
    failed_initial(&mut manager, &mut registry, 1, &calls);
    let owner = ExecutionId::from_u128(99);
    let external = registry
        .acquire_model_deployment_resource(
            deployment_requirement(),
            owner,
            5,
            time(5),
            time(30),
            time(5),
        )
        .expect("external coordinator owner");
    let rejected = manager
        .retry_candidate_cleanup(
            &mut registry,
            correlation(2),
            ExecutionId::from_u128(2),
            4,
            unload_timing(10),
        )
        .expect("resource rejection");
    assert_eq!(
        rejected.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::ResourceUnavailable)
    );
    assert!(rejected.lease().is_none());
    assert_eq!(calls.unload.get(), 1);
    registry
        .release(external, owner)
        .expect("only owner releases resource");
    assert!(
        manager
            .retry_candidate_cleanup(
                &mut registry,
                correlation(3),
                ExecutionId::from_u128(3),
                4,
                unload_timing(9)
            )
            .is_err()
    );
    assert!(
        manager
            .retry_candidate_cleanup(
                &mut registry,
                correlation(4),
                ExecutionId::from_u128(4),
                4,
                ModelUnloadTiming::new(time(12), time(12))
                    .expect("runner permits instantaneous cleanup")
            )
            .is_err()
    );
    assert_eq!(calls.unload.get(), 1);
    manager
        .retry_candidate_cleanup(
            &mut registry,
            correlation(5),
            ExecutionId::from_u128(5),
            4,
            unload_timing(13),
        )
        .expect("cleanup after conflict");
    assert_eq!(calls.drops.get(), 1);
}

#[test]
fn ordinary_failed_validation_with_successful_cleanup_retains_nothing() {
    let calls = Rc::new(Calls::default());
    let mut manager = manager();
    let mut registry = deployment_registry();
    let result = failed_initial(&mut manager, &mut registry, 0, &calls);
    assert_eq!(
        result.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateBackend(
            ModelBackendFailureCode::KnownAnswerMismatch
        ))
    );
    assert!(manager.pending_candidate_descriptor().is_none());
    assert_eq!(calls.drops.get(), 1);
}

#[test]
fn observed_cleanup_overrun_retains_unloaded_owner_until_fresh_admission() {
    let calls = Rc::new(Calls::default());
    let mut manager = manager();
    let mut registry = deployment_registry();
    let first = failed_initial(&mut manager, &mut registry, 1, &calls);
    let mut clock = [time(10), time(20)].into_iter();
    let second = manager
        .retry_candidate_cleanup_observed(
            &mut registry,
            correlation(2),
            ExecutionId::from_u128(2),
            4,
            time(15),
            || clock.next().expect("entry and actual end"),
        )
        .expect("overrun receipt");
    assert_eq!(second.started_at(), time(10));
    assert_eq!(second.completed_at(), time(20));
    assert_eq!(
        second.lease().expect("admitted").lease().valid_until(),
        time(15)
    );
    assert_eq!(
        second.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::OperationDeadlineExceeded)
    );
    assert_eq!(
        manager.pending_candidate_lifecycle(),
        Some(ModelLifecycleState::Unloaded)
    );
    assert_eq!(calls.drops.get(), 0);
    assert_eq!(calls.unload.get(), 2);
    let third = manager
        .retry_candidate_cleanup_observed(
            &mut registry,
            correlation(3),
            ExecutionId::from_u128(3),
            4,
            time(30),
            || time(21),
        )
        .expect("new admission finalizes owner");
    assert_eq!(third.outcome(), ModelDeploymentOutcome::Committed);
    assert_eq!(third.started_at(), third.completed_at());
    assert_eq!(calls.unload.get(), 2);
    assert_eq!(calls.drops.get(), 1);
    assert_cleanup_history(&[first, second, third]);
}

#[test]
fn interrupted_cleanup_recovers_same_result_identity_and_time_fence() {
    let calls = Rc::new(Calls::default());
    let mut manager = manager();
    let mut registry = deployment_registry();
    let first = failed_initial(&mut manager, &mut registry, 1, &calls);
    let mut clock = [time(10), time(9)].into_iter();
    assert!(matches!(
        manager.retry_candidate_cleanup_observed(
            &mut registry,
            correlation(2),
            ExecutionId::from_u128(2),
            4,
            time(30),
            || clock.next().expect("clock fault")
        ),
        Err(ModelDeploymentManagerError::Runner(
            ModelRunnerError::InvalidTime(_)
        ))
    ));
    assert_eq!(
        manager.pending_candidate_lifecycle(),
        Some(ModelLifecycleState::Unloading)
    );
    assert_eq!(manager.emitted_receipt_count(), 1);
    assert_eq!(calls.unload.get(), 2);
    assert_eq!(
        manager.retry_candidate_cleanup(
            &mut registry,
            correlation(3),
            ExecutionId::from_u128(3),
            4,
            unload_timing(11)
        ),
        Err(ModelDeploymentManagerError::PendingCleanupObservation)
    );
    assert!(matches!(
        manager.complete_candidate_cleanup_observed(&mut registry, || time(9)),
        Err(ModelDeploymentManagerError::Runner(
            ModelRunnerError::InvalidTime(_)
        ))
    ));
    let mut clock = [time(12), time(11)].into_iter();
    assert!(
        manager
            .complete_candidate_cleanup_observed(&mut registry, || clock
                .next()
                .expect("repeated fault"))
            .is_err()
    );
    assert!(
        manager
            .complete_candidate_cleanup_observed(&mut registry, || time(11))
            .is_err()
    );
    let recovered = manager
        .complete_candidate_cleanup_observed(&mut registry, || time(14))
        .expect("coherent recovery");
    assert_eq!(recovered.correlation_id(), correlation(2));
    assert_eq!(recovered.execution_id(), ExecutionId::from_u128(2));
    assert_eq!(recovered.started_at(), time(10));
    assert_eq!(recovered.completed_at(), time(14));
    assert_eq!(recovered.outcome(), ModelDeploymentOutcome::Committed);
    assert_eq!(calls.unload.get(), 2);
    assert_eq!(calls.drops.get(), 1);
    assert_eq!(
        manager.complete_candidate_cleanup_observed(&mut registry, || time(15)),
        Err(ModelDeploymentManagerError::NoPendingCleanupObservation)
    );
    let mut history = kinetra_core::ModelDeploymentHistory::<2>::new(
        ModelId::from_u128(1),
        deployment_requirement(),
    )
    .expect("history");
    history.push(first).expect("failure");
    history.push(recovered).expect("one causal cleanup");
    assert!(history.pending_candidate_revision().is_none());
}

#[test]
fn clock_recovery_preserves_original_backend_failure_before_a_new_attempt() {
    let calls = Rc::new(Calls::default());
    let mut manager = manager();
    let mut registry = deployment_registry();
    let first = failed_initial(&mut manager, &mut registry, 2, &calls);
    let mut clock = [time(10), other_time(11)].into_iter();
    assert!(
        manager
            .retry_candidate_cleanup_observed(
                &mut registry,
                correlation(2),
                ExecutionId::from_u128(2),
                4,
                time(30),
                || clock.next().expect("foreign clock")
            )
            .is_err()
    );
    let second = manager
        .complete_candidate_cleanup_observed(&mut registry, || time(12))
        .expect("record saved failure");
    assert_eq!(
        second.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateCleanupFailed(
            ModelBackendFailureCode::Cancellation
        ))
    );
    assert_eq!(calls.unload.get(), 2);
    assert_eq!(
        manager.pending_candidate_lifecycle(),
        Some(ModelLifecycleState::Failed)
    );
    let third = manager
        .retry_candidate_cleanup_observed(
            &mut registry,
            correlation(3),
            ExecutionId::from_u128(3),
            4,
            time(30),
            || time(14),
        )
        .expect("new backend attempt");
    assert_eq!(third.outcome(), ModelDeploymentOutcome::Committed);
    assert_eq!(calls.unload.get(), 3);
    assert_cleanup_history(&[first, second, third]);
}

#[test]
fn recovery_after_lease_expiry_records_rejection_without_repeating_backend() {
    let calls = Rc::new(Calls::default());
    let mut manager = manager();
    let mut registry = deployment_registry();
    failed_initial(&mut manager, &mut registry, 1, &calls);
    let mut clock = [time(10), time(9)].into_iter();
    assert!(
        manager
            .retry_candidate_cleanup_observed(
                &mut registry,
                correlation(2),
                ExecutionId::from_u128(2),
                4,
                time(15),
                || clock.next().expect("clock fault")
            )
            .is_err()
    );
    let recovered = manager
        .complete_candidate_cleanup_observed(&mut registry, || time(15))
        .expect("expired recovery");
    assert_eq!(
        recovered.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::OperationDeadlineExceeded)
    );
    assert_eq!(calls.unload.get(), 2);
    assert_eq!(calls.drops.get(), 0);
    assert_eq!(
        manager.pending_candidate_lifecycle(),
        Some(ModelLifecycleState::Unloaded)
    );
}

#[test]
fn observed_cleanup_admission_and_recovery_cannot_release_another_owner() {
    let calls = Rc::new(Calls::default());
    let mut manager = manager();
    let mut registry = deployment_registry();
    failed_initial(&mut manager, &mut registry, 1, &calls);
    assert!(
        manager
            .retry_candidate_cleanup_observed(
                &mut registry,
                correlation(2),
                ExecutionId::from_u128(2),
                4,
                time(10),
                || time(10)
            )
            .is_err()
    );
    assert_eq!(calls.unload.get(), 1);
    let mut clock = [time(10), time(9)].into_iter();
    assert!(
        manager
            .retry_candidate_cleanup_observed(
                &mut registry,
                correlation(2),
                ExecutionId::from_u128(2),
                4,
                time(15),
                || clock.next().expect("fault")
            )
            .is_err()
    );
    // Deliberate loss injection after the synchronous stand-in has returned.
    // Expiry alone must never make its retained coordinator reusable.
    let original = registry
        .active_lease(deployment_requirement().resource_id())
        .expect("retained operation");
    assert!(
        !registry
            .expire(original.resource_id(), time(16))
            .expect("deadline is not retirement")
    );
    registry
        .release(original, original.execution_id())
        .expect("explicit exact-owner fault injection");
    let owner = ExecutionId::from_u128(99);
    let lease = registry
        .acquire_model_deployment_resource(
            deployment_requirement(),
            owner,
            5,
            time(16),
            time(40),
            time(16),
        )
        .expect("explicitly retired slot reassigned");
    let receipt = manager
        .complete_candidate_cleanup_observed(&mut registry, || time(20))
        .expect("recovery rejection");
    assert_eq!(
        receipt.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::ResourceReleaseFailed)
    );
    assert_eq!(
        registry.active_lease(deployment_requirement().resource_id()),
        Some(lease)
    );
    let conflict = manager
        .retry_candidate_cleanup_observed(
            &mut registry,
            correlation(3),
            ExecutionId::from_u128(3),
            4,
            time(30),
            || time(21),
        )
        .expect("resource conflict");
    assert_eq!(conflict.started_at(), conflict.completed_at());
    assert_eq!(
        conflict.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::ResourceUnavailable)
    );
    assert!(conflict.lease().is_none());
    assert_eq!(calls.unload.get(), 2);
    registry.release(lease, owner).expect("exact other owner");
    let receipt = manager
        .retry_candidate_cleanup_observed(
            &mut registry,
            correlation(4),
            ExecutionId::from_u128(4),
            4,
            time(30),
            || time(22),
        )
        .expect("fresh admission");
    assert_eq!(receipt.outcome(), ModelDeploymentOutcome::Committed);
    assert_eq!(calls.unload.get(), 2);
}

#[test]
fn clock_interrupted_cleanup_still_allows_active_health_failure_to_close_inference() {
    let calls = Rc::new(Calls::default());
    let mut manager = manager();
    let mut registry = deployment_registry();
    let first = descriptor_revision(1);
    manager
        .load_initial(
            &mut registry,
            correlation(1),
            ExecutionId::from_u128(1),
            4,
            first,
            Backend::new(&first, false, 0, &calls),
            deployment_timing(1),
        )
        .expect("active");
    let second = descriptor_revision(2);
    manager
        .upgrade(
            &mut registry,
            correlation(2),
            ExecutionId::from_u128(2),
            4,
            second,
            Backend::new(&second, true, 1, &calls),
            deployment_timing(5),
        )
        .expect("failed upgrade");
    let mut clock = [time(10), time(9)].into_iter();
    assert!(
        manager
            .retry_candidate_cleanup_observed(
                &mut registry,
                correlation(3),
                ExecutionId::from_u128(3),
                4,
                time(30),
                || clock.next().expect("clock fault")
            )
            .is_err()
    );
    manager
        .mark_active_failed(time(12))
        .expect("health failure must not wait for cleanup");
    assert_eq!(
        manager.active_lifecycle(),
        Some(ModelLifecycleState::Failed)
    );
    assert!(manager.active_runner().is_none());
    assert!(
        manager
            .complete_candidate_cleanup_observed(&mut registry, || time(11))
            .is_err()
    );
    manager
        .complete_candidate_cleanup_observed(&mut registry, || time(13))
        .expect("later recovery");
    assert_eq!(
        manager.active_lifecycle(),
        Some(ModelLifecycleState::Failed)
    );
}
