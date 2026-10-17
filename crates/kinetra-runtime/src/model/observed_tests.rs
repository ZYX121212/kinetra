use super::*;
use crate::HeterogeneousModelRunError;
use std::{cell::Cell, rc::Rc};

// Backend work advances the shared test clock. Sampling before the call cannot
// accidentally satisfy these completion assertions; no wall-clock sleep is used.
struct AdvancingBackend {
    inner: FakeBackend,
    clock: Rc<Cell<u64>>,
    load_end: u64,
    validation_end: u64,
    inference_end: u64,
    unload_end: u64,
}

impl ModelInferenceBackend for AdvancingBackend {
    fn load(&mut self, descriptor: ModelDescriptor) -> Result<(), ModelBackendFailure> {
        let result = self.inner.load(descriptor);
        self.clock.set(self.load_end);
        result
    }

    fn validate(
        &mut self,
        descriptor: ModelDescriptor,
        validated_at: Timestamp,
        health_valid_until: Timestamp,
    ) -> Result<ModelValidationEvidence, ModelBackendFailure> {
        let result = self
            .inner
            .validate(descriptor, validated_at, health_valid_until);
        self.clock.set(self.validation_end);
        result
    }

    fn infer(&mut self, input: &MotionModelInput) -> Result<MotionAction, ModelBackendFailure> {
        let result = self.inner.infer(input);
        self.clock.set(self.inference_end);
        result
    }

    fn cancel(&mut self, inference_id: InferenceId) -> Result<(), ModelBackendFailure> {
        self.inner.cancel(inference_id)
    }

    fn unload(&mut self) -> Result<(), ModelBackendFailure> {
        let result = self.inner.unload();
        self.clock.set(self.unload_end);
        result
    }

    fn health(&self) -> ModelHealth {
        self.inner.health()
    }
}

impl ModelStateInferenceBackend<TestStatePayload, 1> for AdvancingBackend {
    type Output = u32;

    fn infer_state(
        &mut self,
        input: &BoundModelStateInput<TestStatePayload, 1>,
    ) -> Result<Self::Output, ModelBackendFailure> {
        let result = self.inner.infer_state(input);
        self.clock.set(self.inference_end);
        result
    }
}

fn backend(clock: &Rc<Cell<u64>>, outcome: FakeOutcome) -> AdvancingBackend {
    AdvancingBackend {
        inner: FakeBackend::new(outcome),
        clock: Rc::clone(clock),
        load_end: 2,
        validation_end: 4,
        inference_end: 15,
        unload_end: 19,
    }
}

#[test]
fn observed_lifecycle_and_motion_use_post_backend_times() {
    let clock = Rc::new(Cell::new(1));
    let mut runner =
        MotionInferenceRunner::<_, 1>::new(descriptor(), backend(&clock, FakeOutcome::OnTime))
            .expect("bounded runner");
    let timeline = runner
        .load_and_validate_observed(time(100), || time(clock.get()))
        .expect("observed healthy validation");
    assert_eq!(timeline.loading_at(), time(1));
    assert_eq!(timeline.loaded_at(), time(2));
    assert_eq!(timeline.validating_at(), time(2));
    assert_eq!(timeline.ready_at(), time(4));
    assert!(!runner.is_ready_at(time(3)));
    assert!(runner.is_ready_at(time(4)));
    clock.set(11);
    let request = input(100, 20);
    let receipt = runner
        .run_observed(&request, &ModelResourceLeaseSet::default(), || {
            time(clock.get())
        })
        .expect("coherent observed clock");
    let ModelInferenceOutcome::Completed(output) = receipt.outcome() else {
        panic!("on-time backend output must complete");
    };
    assert_eq!(output.completed_at(), time(15));
    assert_eq!(runner.receipt(request.inference_id()), Some(receipt));
    clock.set(16);
    let unloaded = runner
        .unload_observed(|| time(clock.get()))
        .expect("cleanup");
    assert_eq!(unloaded.unloading_at(), time(16));
    assert_eq!(unloaded.unloaded_at(), time(19));
    assert_eq!(runner.lifecycle(), ModelLifecycleState::Unloaded);
    assert!(runner.validation().is_none());
}

#[test]
fn observed_load_never_becomes_ready_after_health_window_expires() {
    for (load_end, validation_end) in [(2, 100), (100, 101)] {
        let clock = Rc::new(Cell::new(1));
        let mut adapter = backend(&clock, FakeOutcome::ShouldNotRun);
        adapter.load_end = load_end;
        adapter.validation_end = validation_end;
        let mut runner = MotionInferenceRunner::<_, 1>::new(descriptor(), adapter).expect("runner");
        assert_eq!(
            runner.load_and_validate_observed(time(100), || time(clock.get())),
            Err(ModelRunnerError::Unhealthy)
        );
        assert_eq!(runner.lifecycle(), ModelLifecycleState::Failed);
        assert!(runner.validation().is_none());
        // When loading consumed the budget, validation was never called.
        assert_eq!(clock.get(), 100);
        runner
            .unload_observed(|| time(101))
            .expect("failed generation stays cleanable");
    }
}

#[test]
fn observed_load_rejects_bad_clock_without_fabricating_readiness() {
    for (samples, expected) in [
        (vec![time(1), other_time(2)], ModelLifecycleState::Loading),
        (vec![time(1), time(0)], ModelLifecycleState::Loading),
        (
            vec![time(1), time(2), time(2), time(1)],
            ModelLifecycleState::Validating,
        ),
        (
            vec![time(1), time(2), time(2), other_time(4)],
            ModelLifecycleState::Validating,
        ),
    ] {
        let mut samples = samples.into_iter();
        let mut runner = MotionInferenceRunner::<_, 1>::new(
            descriptor(),
            FakeBackend::new(FakeOutcome::ShouldNotRun),
        )
        .expect("runner");
        assert!(matches!(
            runner.load_and_validate_observed(time(100), || samples
                .next()
                .expect("bounded clock calls")),
            Err(ModelRunnerError::InvalidTime(_))
        ));
        assert_eq!(runner.lifecycle(), expected);
        assert!(runner.validation().is_none());
        runner
            .mark_failed(time(5))
            .expect("recovered clock can close failed operation");
        runner
            .unload_observed(|| time(6))
            .expect("explicit cleanup");
    }
}

#[test]
fn observed_loading_failure_uses_sample_after_backend() {
    let clock = Rc::new(Cell::new(1));
    let mut runner = MotionInferenceRunner::<_, 1>::new(
        descriptor_revision(2),
        backend(&clock, FakeOutcome::ShouldNotRun),
    )
    .expect("runner");
    assert!(matches!(
        runner.load_and_validate_observed(time(100), || time(clock.get())),
        Err(ModelRunnerError::Backend(_))
    ));
    assert_eq!(clock.get(), 2);
    assert_eq!(runner.lifecycle(), ModelLifecycleState::Failed);
    assert!(matches!(
        runner.unload_observed(|| time(1)),
        Err(ModelRunnerError::InvalidTime(_))
    ));
    runner
        .unload_observed(|| time(3))
        .expect("failed load remains owned for cleanup");
}

#[test]
fn observed_motion_deadline_is_checked_after_backend_returns() {
    for completion in [20, 21] {
        let clock = Rc::new(Cell::new(1));
        let mut adapter = backend(&clock, FakeOutcome::OnTime);
        adapter.inference_end = completion;
        let mut runner = MotionInferenceRunner::<_, 1>::new(descriptor(), adapter).expect("runner");
        runner
            .load_and_validate_observed(time(100), || time(clock.get()))
            .expect("ready");
        clock.set(11);
        let receipt = runner
            .run_observed(&input(101, 20), &ModelResourceLeaseSet::default(), || {
                time(clock.get())
            })
            .expect("coherent clock");
        assert_eq!(
            receipt.outcome(),
            ModelInferenceOutcome::DeadlineMissed {
                detected_at: time(completion)
            }
        );
    }
}

#[test]
fn observed_motion_rejects_queue_expiry_and_stale_health_without_backend_call() {
    for (health_end, started, expected) in [
        (
            100,
            20,
            ModelInferenceOutcome::DeadlineMissed {
                detected_at: time(20),
            },
        ),
        (
            11,
            11,
            ModelInferenceOutcome::ModelUnavailable {
                detected_at: time(11),
            },
        ),
    ] {
        let mut runner = MotionInferenceRunner::<_, 1>::new(
            descriptor(),
            FakeBackend::new(FakeOutcome::ShouldNotRun),
        )
        .expect("runner");
        runner
            .load_and_validate_observed(time(health_end), || time(1))
            .expect("ready");
        let mut calls = 0;
        let receipt = runner
            .run_observed(&input(102, 20), &ModelResourceLeaseSet::default(), || {
                calls += 1;
                time(started)
            })
            .expect("coherent clock");
        assert_eq!(calls, 1);
        assert_eq!(receipt.outcome(), expected);
    }
}

#[test]
fn observed_motion_clock_failure_never_returns_output_or_invented_receipt() {
    for samples in [
        vec![time(9)],
        vec![other_time(11)],
        vec![time(11), time(10)],
        vec![time(11), other_time(15)],
    ] {
        let mut samples = samples.into_iter();
        let outcome = if samples.len() == 1 {
            FakeOutcome::ShouldNotRun
        } else {
            FakeOutcome::OnTime
        };
        let mut runner =
            MotionInferenceRunner::<_, 1>::new(descriptor(), FakeBackend::new(outcome))
                .expect("runner");
        runner.load_and_validate(timing()).expect("ready");
        assert!(matches!(
            runner.run_observed(&input(103, 20), &ModelResourceLeaseSet::default(), || {
                samples.next().expect("bounded samples")
            }),
            Err(ModelRunnerError::InvalidTime(_))
        ));
        assert_eq!(runner.receipt_count(), 0);
    }
}

#[test]
fn observed_motion_backend_failure_is_timestamped_after_call() {
    let clock = Rc::new(Cell::new(1));
    let mut runner =
        MotionInferenceRunner::<_, 1>::new(descriptor(), backend(&clock, FakeOutcome::Failed))
            .expect("runner");
    runner
        .load_and_validate_observed(time(100), || time(clock.get()))
        .expect("ready");
    clock.set(11);
    let receipt = runner
        .run_observed(&input(104, 20), &ModelResourceLeaseSet::default(), || {
            time(clock.get())
        })
        .expect("clock");
    assert_eq!(
        receipt.outcome(),
        ModelInferenceOutcome::BackendFailed {
            failure: ModelBackendFailure::new(ModelBackendFailureCode::Inference),
            failed_at: time(15),
        }
    );
}

#[test]
fn observed_motion_requires_and_retains_exact_resources() {
    let model = descriptor_with_full_resources();
    let request = input_with_descriptor(&model, 105, 20);
    let resources = full_resource_leases(request.execution_id(), 100);
    for (leases, outcome) in [
        (ModelResourceLeaseSet::default(), FakeOutcome::ShouldNotRun),
        (resources, FakeOutcome::OnTime),
    ] {
        let mut runner = MotionInferenceRunner::<_, 1>::new(
            model,
            FakeBackend::with_descriptor(&model, outcome),
        )
        .expect("runner");
        runner.load_and_validate(timing()).expect("ready");
        let receipt = runner
            .run_observed(&request, &leases, || time(11))
            .expect("clock");
        if leases.is_empty() {
            assert_eq!(
                receipt.outcome(),
                ModelInferenceOutcome::ModelUnavailable {
                    detected_at: time(11)
                }
            );
        } else {
            assert!(matches!(
                receipt.outcome(),
                ModelInferenceOutcome::Completed(_)
            ));
            assert_eq!(
                receipt
                    .eligibility()
                    .expect("eligibility")
                    .resource_leases(),
                &resources
            );
        }
    }
}

#[test]
fn observed_state_checks_actual_completion_and_preserves_lineage() {
    for completion in [15, 20] {
        let clock = Rc::new(Cell::new(1));
        let mut adapter = backend(&clock, FakeOutcome::OnTime);
        adapter.inference_end = completion;
        let mut runner = MotionInferenceRunner::<_, 1>::new(descriptor(), adapter).expect("runner");
        runner
            .load_and_validate_observed(time(100), || time(clock.get()))
            .expect("ready");
        clock.set(11);
        let request = state_input(1, 20);
        let expected_input = request.clone();
        let result = runner.run_state_observed(request, &ModelResourceLeaseSet::default(), || {
            time(clock.get())
        });
        if completion == 20 {
            assert_eq!(result, Err(HeterogeneousModelRunError::DeadlineMissed));
        } else {
            let output = result.expect("on-time state output");
            assert_eq!(output.completed_at(), time(15));
            assert_eq!(output.input(), &expected_input);
        }
    }
}

#[test]
fn observed_state_rejects_entry_expiry_stale_health_and_missing_resources() {
    for (model, health_end, started, expected) in [
        (
            descriptor(),
            100,
            20,
            HeterogeneousModelRunError::DeadlineMissed,
        ),
        (
            descriptor(),
            11,
            11,
            HeterogeneousModelRunError::ModelUnavailable,
        ),
    ] {
        let mut runner = MotionInferenceRunner::<_, 1>::new(
            model,
            FakeBackend::with_descriptor(&model, FakeOutcome::ShouldNotRun),
        )
        .expect("runner");
        runner
            .load_and_validate_observed(time(health_end), || time(1))
            .expect("ready");
        assert_eq!(
            runner.run_state_observed(
                state_input(1, 20),
                &ModelResourceLeaseSet::default(),
                || time(started)
            ),
            Err(expected)
        );
    }
    let model = descriptor_with_full_resources();
    let mut runner = MotionInferenceRunner::<_, 1>::new(
        model,
        FakeBackend::with_descriptor(&model, FakeOutcome::ShouldNotRun),
    )
    .expect("runner");
    runner.load_and_validate(timing()).expect("ready");
    assert!(matches!(
        runner.run_state_observed(
            state_input(1, 20),
            &ModelResourceLeaseSet::default(),
            || time(11)
        ),
        Err(HeterogeneousModelRunError::Resource(_))
    ));
}

#[test]
fn observed_state_rejects_clock_changes_on_both_sides_of_backend() {
    for samples in [
        vec![time(9)],
        vec![other_time(11)],
        vec![time(11), time(10)],
        vec![time(11), other_time(15)],
    ] {
        let mut samples = samples.into_iter();
        let outcome = if samples.len() == 1 {
            FakeOutcome::ShouldNotRun
        } else {
            FakeOutcome::OnTime
        };
        let mut runner =
            MotionInferenceRunner::<_, 1>::new(descriptor(), FakeBackend::new(outcome))
                .expect("runner");
        runner.load_and_validate(timing()).expect("ready");
        assert!(matches!(
            runner.run_state_observed(
                state_input(1, 20),
                &ModelResourceLeaseSet::default(),
                || samples.next().expect("bounded samples")
            ),
            Err(HeterogeneousModelRunError::Completion(_))
        ));
    }
}

#[test]
fn observed_unload_failure_and_clock_error_remain_non_ready_and_cleanable() {
    for failure in [false, true] {
        let mut adapter = FakeBackend::new(FakeOutcome::ShouldNotRun);
        if failure {
            adapter.unload_failure = Some(ModelBackendFailureCode::Cancellation);
        }
        let mut runner = MotionInferenceRunner::<_, 1>::new(descriptor(), adapter).expect("runner");
        runner.load_and_validate(timing()).expect("ready");
        let mut samples = [time(11), if failure { time(15) } else { other_time(15) }].into_iter();
        let result = runner.unload_observed(|| samples.next().expect("two samples"));
        if failure {
            assert!(matches!(result, Err(ModelRunnerError::Backend(_))));
            assert_eq!(runner.lifecycle(), ModelLifecycleState::Failed);
            assert!(matches!(
                runner.unload_observed(|| time(14)),
                Err(ModelRunnerError::InvalidTime(_))
            ));
        } else {
            assert!(matches!(result, Err(ModelRunnerError::InvalidTime(_))));
            assert_eq!(runner.lifecycle(), ModelLifecycleState::Unloading);
            runner.mark_failed(time(16)).expect("recovered clock");
            runner.unload_observed(|| time(17)).expect("explicit retry");
        }
        assert!(!runner.is_ready_at(time(20)));
    }
}

#[test]
fn observed_inference_rejects_state_that_expired_while_queued() {
    let mut runner = MotionInferenceRunner::<_, 1>::new(
        descriptor(),
        FakeBackend::new(FakeOutcome::ShouldNotRun),
    )
    .expect("runner");
    runner
        .load_and_validate_observed(time(300), || time(1))
        .expect("ready");
    // Both input fixtures are fresh at request time 10, but expire at 100.
    let receipt = runner
        .run_observed(&input(106, 200), &ModelResourceLeaseSet::default(), || {
            time(100)
        })
        .expect("clock");
    assert_eq!(
        receipt.outcome(),
        ModelInferenceOutcome::ModelUnavailable {
            detected_at: time(100)
        }
    );
    assert_eq!(
        runner.run_state_observed(
            state_input(1, 200),
            &ModelResourceLeaseSet::default(),
            || time(100)
        ),
        Err(HeterogeneousModelRunError::StateExpired(
            StateFieldId::from_u128(11)
        ))
    );
}

#[test]
fn observed_state_cannot_retroactively_admit_a_request_before_readiness() {
    let mut runner = MotionInferenceRunner::<_, 1>::new(
        descriptor(),
        FakeBackend::new(FakeOutcome::ShouldNotRun),
    )
    .expect("runner");
    runner
        .load_and_validate_observed(time(100), || time(11))
        .expect("ready after original request");
    assert_eq!(
        runner.run_state_observed(
            state_input(1, 20),
            &ModelResourceLeaseSet::default(),
            || time(12)
        ),
        Err(HeterogeneousModelRunError::ModelUnavailable)
    );
}

#[test]
fn observed_managed_motion_fences_later_operations_at_actual_completion() {
    let (mut manager, _resources) = loaded_deployment::<2>();
    let mut samples = [time(11), time(15)].into_iter();
    let receipt = manager
        .run_observed(&input(200, 20), &ModelResourceLeaseSet::default(), || {
            samples.next().expect("entry and completion")
        })
        .expect("managed inference");
    assert_eq!(receipt.occurred_at(), time(15));
    assert!(matches!(
        receipt.outcome(),
        ModelInferenceOutcome::Completed(_)
    ));
    assert!(matches!(
        manager.mark_active_failed(time(14)),
        Err(ModelDeploymentManagerError::Runner(
            ModelRunnerError::InvalidTime(_)
        ))
    ));
    manager
        .mark_active_failed(time(15))
        .expect("actual completion is the time fence");
}

#[test]
fn observed_managed_failure_preserves_last_trustworthy_clock_not_foreign_completion() {
    for completion in [time(10), other_time(15)] {
        let (mut manager, _resources) = loaded_deployment::<2>();
        let mut samples = [time(11), completion].into_iter();
        assert!(matches!(
            manager.run_observed(&input(201, 20), &ModelResourceLeaseSet::default(), || {
                samples.next().expect("two samples")
            }),
            Err(ModelDeploymentManagerError::Runner(
                ModelRunnerError::InvalidTime(_)
            ))
        ));
        assert!(matches!(
            manager.mark_active_failed(time(10)),
            Err(ModelDeploymentManagerError::Runner(
                ModelRunnerError::InvalidTime(_)
            ))
        ));
        manager
            .mark_active_failed(time(11))
            .expect("failed completion does not replace entry fence");
    }
}

#[test]
fn observed_managed_state_deadline_and_clock_failure_still_advance_fence() {
    for completion in [time(15), time(20), other_time(15)] {
        let (mut manager, _resources) = loaded_deployment::<2>();
        let mut samples = [time(11), completion].into_iter();
        let result = manager.run_state_observed(
            state_input(1, 20),
            &ModelResourceLeaseSet::default(),
            || samples.next().expect("two samples"),
        );
        let fence = if completion == time(15) {
            assert_eq!(
                result.expect("timely state output").completed_at(),
                time(15)
            );
            15
        } else if completion == time(20) {
            assert_eq!(
                result,
                Err(ModelDeploymentManagerError::Inference(
                    HeterogeneousModelRunError::DeadlineMissed
                ))
            );
            20
        } else {
            assert!(matches!(
                result,
                Err(ModelDeploymentManagerError::Inference(
                    HeterogeneousModelRunError::Completion(_)
                ))
            ));
            11
        };
        assert!(manager.mark_active_failed(time(fence - 1)).is_err());
        manager
            .mark_active_failed(time(fence))
            .expect("last coherent observation retained");
    }
}

#[test]
fn observed_managed_admission_errors_do_not_read_clock_or_call_backend() {
    let mut empty = ModelDeploymentManager::<FakeBackend, 1, 1>::new(
        ModelId::from_u128(1),
        deployment_requirement(),
    )
    .expect("manager");
    assert_eq!(
        empty.run_observed(
            &input(202, 20),
            &ModelResourceLeaseSet::default(),
            || panic!("no revision")
        ),
        Err(ModelDeploymentManagerError::NoActiveRevision)
    );
    assert_eq!(
        empty.run_state_observed(
            state_input(1, 20),
            &ModelResourceLeaseSet::default(),
            || panic!("no revision")
        ),
        Err(ModelDeploymentManagerError::NoActiveRevision)
    );
    let (mut manager, _resources) = loaded_deployment::<2>();
    manager
        .run_observed(&input(203, 20), &ModelResourceLeaseSet::default(), || {
            time(15)
        })
        .expect("first inference");
    assert!(matches!(
        manager.run_observed(
            &input(204, 20),
            &ModelResourceLeaseSet::default(),
            || panic!("retroactive request")
        ),
        Err(ModelDeploymentManagerError::Runner(
            ModelRunnerError::InvalidTime(_)
        ))
    ));
    assert!(matches!(
        manager.run_state_observed(
            state_input(1, 20),
            &ModelResourceLeaseSet::default(),
            || panic!("retroactive request")
        ),
        Err(ModelDeploymentManagerError::Runner(
            ModelRunnerError::InvalidTime(_)
        ))
    ));
}
