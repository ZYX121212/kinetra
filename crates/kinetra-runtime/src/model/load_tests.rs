use super::*;
use std::{cell::Cell, rc::Rc};

#[path = "selected_tests.rs"]
mod selected_tests;

#[derive(Default)]
struct Calls {
    load: Cell<u32>,
    validate: Cell<u32>,
    unload: Cell<u32>,
    drops: Cell<u32>,
}
struct Backend {
    inner: FakeBackend,
    calls: Rc<Calls>,
    validation_fails: bool,
    cleanup_failures: u32,
}
impl Backend {
    fn new(revision: u64, calls: &Rc<Calls>) -> Self {
        Self {
            inner: FakeBackend::with_descriptor(
                &descriptor_revision(revision),
                FakeOutcome::OnTime,
            ),
            calls: Rc::clone(calls),
            validation_fails: false,
            cleanup_failures: 0,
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
        self.calls.validate.set(self.calls.validate.get() + 1);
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
    Manager::new(ModelId::from_u128(1), deployment_requirement()).expect("manager")
}
fn clock(samples: &[u64]) -> impl FnMut() -> Timestamp + '_ {
    let mut values = samples.iter();
    move || time(*values.next().expect("bounded clock samples"))
}
fn initial(
    manager: &mut Manager,
    registry: &mut crate::ResourceRegistry<1>,
    backend: Backend,
    deadline: u64,
    samples: &[u64],
) -> Result<kinetra_core::ModelDeploymentReceipt, ModelDeploymentManagerError> {
    manager.load_initial_observed(
        registry,
        correlation(1),
        ExecutionId::from_u128(1),
        4,
        descriptor_revision(1),
        backend,
        time(deadline),
        time(1000),
        clock(samples),
    )
}

#[test]
fn observed_initial_and_upgrade_commit_actual_cutover_and_keep_warm_rollback() {
    let mut manager = manager();
    let mut registry = deployment_registry();
    let calls = Rc::new(Calls::default());
    let first = initial(
        &mut manager,
        &mut registry,
        Backend::new(1, &calls),
        30,
        &[1, 2, 3, 4, 5, 6],
    )
    .expect("initial");
    assert_eq!(first.completed_at(), time(6));
    assert_eq!(
        first.lease().expect("lease").lease().valid_until(),
        time(30)
    );
    let second = manager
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
        .expect("upgrade");
    assert_eq!(second.outcome(), ModelDeploymentOutcome::Committed);
    assert_eq!(second.completed_at(), time(12));
    assert_eq!(manager.active_descriptor(), Some(descriptor_revision(2)));
    assert_eq!(manager.rollback_descriptor(), Some(descriptor_revision(1)));
    assert_eq!(manager.receipt_count(), 1);
    assert_eq!(calls.drops.get(), 0);
    let third = manager
        .upgrade_observed(
            &mut registry,
            correlation(3),
            ExecutionId::from_u128(3),
            4,
            descriptor_revision(3),
            Backend::new(3, &calls),
            time(30),
            time(1000),
            || time(13),
        )
        .expect("occupied rollback");
    assert_eq!(
        third.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::RollbackSlotOccupied)
    );
    assert_eq!(calls.load.get(), 2);
    let mut history = kinetra_core::ModelDeploymentHistory::<3>::new(
        ModelId::from_u128(1),
        deployment_requirement(),
    )
    .expect("history");
    for receipt in [first, second, third] {
        history.push(receipt).expect("causal selection");
    }
    assert_eq!(history.snapshot(), manager.snapshot().expect("snapshot"));
}

#[test]
fn observed_loading_deadline_stops_later_stages_and_records_compensation_time() {
    for (samples, validations) in [
        (&[1, 5, 6, 7][..], 0),
        (&[1, 2, 5, 6, 7][..], 0),
        (&[1, 2, 3, 5, 6, 7][..], 1),
    ] {
        let mut manager = manager();
        let mut registry = deployment_registry();
        let calls = Rc::new(Calls::default());
        let receipt = initial(
            &mut manager,
            &mut registry,
            Backend::new(1, &calls),
            5,
            samples,
        )
        .expect("late rejection");
        assert_eq!(
            receipt.outcome(),
            ModelDeploymentOutcome::Rejected(
                ModelDeploymentFailureReason::OperationDeadlineExceeded
            )
        );
        assert_eq!(receipt.completed_at(), time(7));
        assert_eq!(calls.validate.get(), validations);
        assert_eq!(calls.unload.get(), 1);
        assert_eq!(calls.drops.get(), 1);
        assert!(manager.active_descriptor().is_none());
        assert!(manager.pending_candidate_descriptor().is_none());
    }
}

#[test]
fn failed_validation_records_primary_cause_or_retains_failed_cleanup_owner() {
    for cleanup_failures in [0, 1] {
        let mut manager = manager();
        let mut registry = deployment_registry();
        let calls = Rc::new(Calls::default());
        let mut backend = Backend::new(1, &calls);
        backend.validation_fails = true;
        backend.cleanup_failures = cleanup_failures;
        let receipt = initial(
            &mut manager,
            &mut registry,
            backend,
            30,
            &[1, 2, 3, 4, 5, 6],
        )
        .expect("failure");
        let reason = if cleanup_failures == 0 {
            ModelDeploymentFailureReason::CandidateBackend(
                ModelBackendFailureCode::KnownAnswerMismatch,
            )
        } else {
            ModelDeploymentFailureReason::CandidateCleanupFailed(
                ModelBackendFailureCode::Cancellation,
            )
        };
        assert_eq!(receipt.outcome(), ModelDeploymentOutcome::Rejected(reason));
        assert_eq!(
            manager.pending_candidate_descriptor().is_some(),
            cleanup_failures != 0
        );
        assert!(manager.active_descriptor().is_none());
        let mut history = kinetra_core::ModelDeploymentHistory::<1>::new(
            ModelId::from_u128(1),
            deployment_requirement(),
        )
        .expect("history");
        history.push(receipt).expect("cleanup ownership");
        assert_eq!(
            history.pending_candidate_revision().is_some(),
            cleanup_failures != 0
        );
    }
}

#[test]
fn load_clock_faults_never_resume_promotion_and_retain_original_identity() {
    for bad_sample in [1, 2, 3, 4, 5] {
        let mut manager = manager();
        let mut registry = deployment_registry();
        let calls = Rc::new(Calls::default());
        let mut samples = [1, 2, 3, 4, 5, 6];
        samples[bad_sample] = 0;
        assert!(
            initial(
                &mut manager,
                &mut registry,
                Backend::new(1, &calls),
                30,
                &samples
            )
            .is_err()
        );
        assert_eq!(manager.emitted_receipt_count(), 0);
        assert_eq!(calls.drops.get(), 0);
        assert!(manager.active_descriptor().is_none());
        assert!(matches!(
            initial(
                &mut manager,
                &mut registry,
                Backend::new(1, &calls),
                30,
                &[10]
            ),
            Err(ModelDeploymentManagerError::PendingLoadObservation)
        ));
        let receipt = manager
            .complete_failed_load_observed(&mut registry, clock(&[10, 11]))
            .expect("clock recovery");
        assert_eq!(receipt.correlation_id(), correlation(1));
        assert_eq!(receipt.started_at(), time(1));
        assert!(manager.active_descriptor().is_none());
        if bad_sample == 5 {
            assert_eq!(
                receipt.outcome(),
                ModelDeploymentOutcome::Rejected(
                    ModelDeploymentFailureReason::CandidateCleanupIncomplete
                )
            );
            assert_eq!(calls.unload.get(), 0);
            manager
                .retry_candidate_cleanup_observed(
                    &mut registry,
                    correlation(2),
                    ExecutionId::from_u128(2),
                    4,
                    time(30),
                    || time(12),
                )
                .expect("new cleanup admission");
        } else {
            assert_eq!(
                receipt.outcome(),
                ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateTime)
            );
        }
        assert_eq!(calls.unload.get(), 1);
        assert!(manager.pending_candidate_descriptor().is_none());
    }
}

#[test]
fn interrupted_compensation_preserves_backend_result_and_primary_failure() {
    let mut manager = manager();
    let mut registry = deployment_registry();
    let calls = Rc::new(Calls::default());
    let mut backend = Backend::new(1, &calls);
    backend.validation_fails = true;
    assert!(
        initial(
            &mut manager,
            &mut registry,
            backend,
            30,
            &[1, 2, 3, 4, 5, 0]
        )
        .is_err()
    );
    assert_eq!(calls.unload.get(), 1);
    let receipt = manager
        .complete_failed_load_observed(&mut registry, || time(7))
        .expect("finalization only");
    assert_eq!(calls.unload.get(), 1);
    assert_eq!(receipt.completed_at(), time(7));
    assert_eq!(
        receipt.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateBackend(
            ModelBackendFailureCode::KnownAnswerMismatch
        ))
    );
}

#[test]
fn lease_or_health_expiry_at_cutover_never_selects_the_candidate() {
    for after_release in [false, true] {
        let mut manager = manager();
        let mut registry = deployment_registry();
        let calls = Rc::new(Calls::default());
        let samples = if after_release {
            vec![1, 2, 3, 4, 5, 6]
        } else {
            vec![1, 2, 3, 4, 6, 7, 8]
        };
        let receipt = initial(
            &mut manager,
            &mut registry,
            Backend::new(1, &calls),
            6,
            &samples,
        )
        .expect("deadline cutover rejection");
        assert!(manager.active_descriptor().is_none());
        let reason = if after_release {
            ModelDeploymentFailureReason::CandidateCleanupIncomplete
        } else {
            ModelDeploymentFailureReason::OperationDeadlineExceeded
        };
        assert_eq!(receipt.outcome(), ModelDeploymentOutcome::Rejected(reason));
        assert_eq!(
            manager.pending_candidate_descriptor().is_some(),
            after_release
        );
    }
    let mut manager = manager();
    let mut registry = deployment_registry();
    let calls = Rc::new(Calls::default());
    let receipt = manager
        .load_initial_observed(
            &mut registry,
            correlation(1),
            ExecutionId::from_u128(1),
            4,
            descriptor_revision(1),
            Backend::new(1, &calls),
            time(30),
            time(5),
            clock(&[1, 2, 3, 4, 5, 6, 7]),
        )
        .expect("expired health");
    assert_eq!(
        receipt.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateUnhealthy)
    );
    assert!(manager.active_descriptor().is_none());
}

#[test]
fn observed_load_accepts_equal_samples_but_rejects_invalid_admission_before_backend() {
    let mut manager = manager();
    let mut registry = deployment_registry();
    let calls = Rc::new(Calls::default());
    assert!(
        initial(
            &mut manager,
            &mut registry,
            Backend::new(1, &calls),
            1,
            &[1]
        )
        .is_err()
    );
    assert_eq!(calls.load.get(), 0);
    let receipt = manager
        .load_initial_observed(
            &mut registry,
            correlation(1),
            ExecutionId::from_u128(1),
            4,
            descriptor_revision(1),
            Backend::new(1, &calls),
            time(30),
            time(1000),
            || time(2),
        )
        .expect("coarse clock");
    assert_eq!(receipt.started_at(), time(2));
    assert_eq!(receipt.completed_at(), time(2));
    assert_eq!(receipt.outcome(), ModelDeploymentOutcome::Committed);
}

#[test]
fn reassigned_coordinator_defers_clock_recovery_cleanup_without_touching_backend() {
    let mut manager = manager();
    let mut registry = deployment_registry();
    let calls = Rc::new(Calls::default());
    assert!(
        initial(
            &mut manager,
            &mut registry,
            Backend::new(1, &calls),
            5,
            &[1, 0]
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
            .expire(original.resource_id(), time(6))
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
            time(6),
            time(30),
            time(6),
        )
        .expect("reassigned");
    let receipt = manager
        .complete_failed_load_observed(&mut registry, || time(7))
        .expect("deferred");
    assert_eq!(
        receipt.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateCleanupIncomplete)
    );
    assert_eq!(calls.unload.get(), 0);
    assert_eq!(
        registry.active_lease(deployment_requirement().resource_id()),
        Some(lease)
    );
    registry.release(lease, other).expect("exact other owner");
    let cleaned = manager
        .retry_candidate_cleanup_observed(
            &mut registry,
            correlation(2),
            ExecutionId::from_u128(2),
            4,
            time(30),
            || time(8),
        )
        .expect("admitted cleanup of interrupted loading");
    assert_eq!(cleaned.outcome(), ModelDeploymentOutcome::Committed);
    assert_eq!(calls.unload.get(), 1);
    assert!(manager.pending_candidate_descriptor().is_none());
}

#[test]
fn observed_failed_upgrade_preserves_active_and_clock_recovery_cannot_promote() {
    let mut manager = manager();
    let mut registry = deployment_registry();
    let calls = Rc::new(Calls::default());
    initial(
        &mut manager,
        &mut registry,
        Backend::new(1, &calls),
        30,
        &[1, 2, 3, 4, 5, 6],
    )
    .expect("active");
    let mut candidate = Backend::new(2, &calls);
    candidate.validation_fails = true;
    let failed = manager
        .upgrade_observed(
            &mut registry,
            correlation(2),
            ExecutionId::from_u128(2),
            4,
            descriptor_revision(2),
            candidate,
            time(30),
            time(1000),
            clock(&[7, 8, 9, 10, 11, 12]),
        )
        .expect("failed upgrade");
    assert!(matches!(
        failed.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateBackend(_))
    ));
    assert_eq!(manager.active_descriptor(), Some(descriptor_revision(1)));
    assert!(manager.rollback_descriptor().is_none());
    assert_eq!(calls.drops.get(), 1);
    assert!(
        manager
            .upgrade_observed(
                &mut registry,
                correlation(3),
                ExecutionId::from_u128(3),
                4,
                descriptor_revision(3),
                Backend::new(3, &calls),
                time(30),
                time(1000),
                clock(&[13, 0])
            )
            .is_err()
    );
    manager
        .mark_active_failed(time(15))
        .expect("local health closes readiness");
    let recovered = manager
        .complete_failed_load_observed(&mut registry, clock(&[16, 17]))
        .expect("rejected recovery");
    assert_eq!(
        recovered.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateTime)
    );
    assert_eq!(manager.active_descriptor(), Some(descriptor_revision(1)));
    assert_eq!(
        manager.active_lifecycle(),
        Some(ModelLifecycleState::Failed)
    );
    assert!(manager.rollback_descriptor().is_none());
}

#[test]
fn observed_load_rejects_foreign_health_identity_and_resource_conflict_before_backend() {
    let mut manager = manager();
    let mut registry = deployment_registry();
    let calls = Rc::new(Calls::default());
    assert!(
        manager
            .load_initial_observed(
                &mut registry,
                correlation(1),
                ExecutionId::from_u128(1),
                4,
                descriptor_revision(1),
                Backend::new(1, &calls),
                time(20),
                other_time(1000),
                || time(1)
            )
            .is_err()
    );
    let mismatch = manager
        .load_initial_observed(
            &mut registry,
            correlation(2),
            ExecutionId::from_u128(2),
            4,
            descriptor_revision_for(ModelId::from_u128(99), 1),
            Backend::new(1, &calls),
            time(20),
            time(1000),
            || time(1),
        )
        .expect("identity rejection");
    assert_eq!(
        mismatch.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::ModelMismatch)
    );
    let lease = registry
        .acquire_model_deployment_resource(
            deployment_requirement(),
            ExecutionId::from_u128(99),
            4,
            time(1),
            time(30),
            time(1),
        )
        .expect("other owner");
    let conflict = initial(
        &mut manager,
        &mut registry,
        Backend::new(1, &calls),
        20,
        &[2],
    )
    .expect("conflict");
    assert_eq!(
        conflict.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::ResourceUnavailable)
    );
    assert_eq!(
        registry.active_lease(deployment_requirement().resource_id()),
        Some(lease)
    );
    assert_eq!(calls.load.get(), 0);
    assert_eq!(calls.validate.get(), 0);
    assert_eq!(calls.unload.get(), 0);
}
