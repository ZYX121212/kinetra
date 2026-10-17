use std::{num::NonZeroU16, time::Duration};

#[path = "recording_tests.rs"]
mod recording_tests;

#[path = "observed_tests.rs"]
mod observed_tests;

#[path = "cleanup_tests.rs"]
mod cleanup_tests;

#[path = "load_tests.rs"]
mod load_tests;

use kinetra_core::{
    BoundModelStateInput, ClockDomain, CorrelationId, ExecutionId, FrameId, HealthStatus,
    InferenceId, IntentId, ModelArtifactDigest, ModelBackendFailure, ModelBackendFailureCode,
    ModelBackendId, ModelDeploymentAction, ModelDeploymentFailureReason, ModelDeploymentOutcome,
    ModelDescriptor, ModelExecutionResourceRequirement, ModelExecutionTargetId, ModelFallback,
    ModelHealth, ModelId, ModelInferenceBackend, ModelInferenceOutcome, ModelLatencyContract,
    ModelLifecycleState, ModelResourceEligibilityError, ModelResourceLeaseSet,
    ModelResourceRequirement, ModelResourceRole, ModelRevision, ModelRuntimeRequirements,
    ModelStateInferenceBackend, ModelStateInput, ModelStatePayload, ModelValidationEvidence,
    MotionAction, MotionIntent, MotionModelInput, PlanarPose, PolicyId, ResourceCapacity,
    ResourceDescriptor, ResourceGeneration, ResourceId, ResourceKind, ResourceLease,
    ResourceOwnerId, ResourceRequest, ResourceShareMode, StateFieldId, StateFieldLineage,
    StateSnapshot, StateSourceId, StateVersion, StateViewBinding, StateViewLineage, Timestamp,
};

use super::{
    ModelDeploymentManager, ModelDeploymentManagerError, ModelLoadTiming, ModelRegistry,
    ModelRegistryCapacity, ModelRegistryError, ModelRunnerError, ModelUnloadTiming,
    MotionInferenceRunner,
};

const HEALTH_SOURCE: StateSourceId = StateSourceId::from_u128(90);

fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::monotonic(1).expect("clock identity is non-zero"),
        nanos,
    )
}

fn other_time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::monotonic(2).expect("second clock identity is non-zero"),
        nanos,
    )
}

fn correlation(value: u128) -> CorrelationId {
    CorrelationId::new(value).expect("fixture correlation is non-zero")
}

fn descriptor() -> ModelDescriptor {
    descriptor_with_requirements(
        ModelRuntimeRequirements::new(
            NonZeroU16::new(1).expect("fixture thread count is non-zero"),
            1024,
            ModelExecutionTargetId::from_u128(4),
        )
        .expect("fixture memory is non-zero"),
    )
}

fn descriptor_with_resource() -> ModelDescriptor {
    let requirements = ModelRuntimeRequirements::new(
        NonZeroU16::new(1).expect("fixture thread count is non-zero"),
        1024,
        ModelExecutionTargetId::from_u128(4),
    )
    .expect("fixture memory is non-zero")
    .with_execution_resource(ModelExecutionResourceRequirement::new(
        ResourceId::from_u128(80),
        ResourceGeneration::new(2).expect("fixture generation is non-zero"),
        ResourceCapacity::new(2).expect("fixture units are non-zero"),
    ))
    .expect("execution role is unique");
    descriptor_with_requirements(requirements)
}

fn full_resource_requirements() -> ModelRuntimeRequirements {
    const MEMORY_BYTES: u64 = 8 * 1024 * 1024 * 1024;
    ModelRuntimeRequirements::new(
        NonZeroU16::new(2).expect("fixture thread count is non-zero"),
        MEMORY_BYTES,
        ModelExecutionTargetId::from_u128(4),
    )
    .expect("fixture memory is non-zero")
    .with_cpu_resource(ModelResourceRequirement::new(
        ResourceId::from_u128(82),
        ResourceGeneration::new(1).expect("CPU generation is non-zero"),
        ResourceCapacity::new(2).expect("CPU units are non-zero"),
    ))
    .expect("CPU reservation covers declared threads")
    .with_memory_resource(ModelResourceRequirement::new(
        ResourceId::from_u128(83),
        ResourceGeneration::new(2).expect("memory generation is non-zero"),
        ResourceCapacity::new(MEMORY_BYTES).expect("memory bytes are non-zero"),
    ))
    .expect("memory reservation covers declared bytes")
    .with_execution_resource(ModelResourceRequirement::new(
        ResourceId::from_u128(84),
        ResourceGeneration::new(3).expect("execution generation is non-zero"),
        ResourceCapacity::new(1).expect("execution units are non-zero"),
    ))
    .expect("execution role is unique")
}

fn descriptor_with_full_resources() -> ModelDescriptor {
    descriptor_with_requirements(full_resource_requirements())
}

fn descriptor_with_requirements(requirements: ModelRuntimeRequirements) -> ModelDescriptor {
    ModelDescriptor::new(
        kinetra_core::ModelId::from_u128(1),
        ModelRevision::new(1).expect("fixture revision is non-zero"),
        ModelArtifactDigest::from_bytes([3; 32]),
        ModelBackendId::from_u128(2),
        PolicyId::from_u128(3),
        64,
        16,
        1,
        ModelLatencyContract::new(Duration::from_nanos(10)).expect("fixture latency is non-zero"),
        requirements,
        ModelFallback::new(PolicyId::from_u128(5)),
    )
    .expect("fixture descriptor is valid")
}

fn descriptor_revision(revision: u64) -> ModelDescriptor {
    descriptor_revision_for(ModelId::from_u128(1), revision)
}

fn descriptor_revision_for(model_id: ModelId, revision: u64) -> ModelDescriptor {
    ModelDescriptor::new(
        model_id,
        ModelRevision::new(revision).expect("fixture revision is non-zero"),
        ModelArtifactDigest::from_bytes([3; 32]),
        ModelBackendId::from_u128(2),
        PolicyId::from_u128(3),
        64,
        16,
        1,
        ModelLatencyContract::new(Duration::from_nanos(10)).expect("fixture latency is non-zero"),
        ModelRuntimeRequirements::new(
            NonZeroU16::new(1).expect("fixture thread count is non-zero"),
            1024,
            ModelExecutionTargetId::from_u128(4),
        )
        .expect("fixture memory is non-zero"),
        ModelFallback::new(PolicyId::from_u128(5)),
    )
    .expect("fixture revision descriptor is valid")
}

fn deployment_requirement() -> ModelResourceRequirement {
    ModelResourceRequirement::new(
        ResourceId::from_u128(95),
        ResourceGeneration::new(1).expect("deployment generation is non-zero"),
        ResourceCapacity::new(1).expect("deployment units are non-zero"),
    )
}

fn deployment_registry() -> crate::ResourceRegistry<1> {
    let mut registry = crate::ResourceRegistry::<1>::new().expect("registry is bounded");
    registry
        .register(ResourceDescriptor::new(
            deployment_requirement().resource_id(),
            ResourceOwnerId::from_u128(96),
            ResourceKind::Compute,
            ResourceCapacity::new(1).expect("deployment capacity is non-zero"),
            deployment_requirement().generation(),
            ResourceShareMode::Exclusive,
        ))
        .expect("deployment resource registers");
    registry
}

fn snapshot() -> StateSnapshot<PlanarPose> {
    StateSnapshot::new(
        PlanarPose::new(FrameId::from_u128(1), 0.0, 0.0, 0.0).expect("fixture pose is finite"),
        StateVersion::new(7),
        StateSourceId::from_u128(8),
        time(0),
        time(100),
    )
    .expect("fixture state is coherent")
}

fn input(inference: u128, deadline: u64) -> MotionModelInput {
    input_with_descriptor(&descriptor(), inference, deadline)
}

fn input_with_descriptor(
    descriptor: &ModelDescriptor,
    inference: u128,
    deadline: u64,
) -> MotionModelInput {
    MotionModelInput::new(
        InferenceId::from_u128(inference),
        *descriptor,
        ExecutionId::from_u128(6),
        IntentId::from_u128(7),
        MotionIntent::Stop,
        &snapshot(),
        time(10),
        time(deadline),
    )
    .expect("fixture input is coherent")
}

fn resource_lease(execution_id: ExecutionId, valid_until: u64) -> ResourceLease {
    let resource_id = ResourceId::from_u128(80);
    let generation = ResourceGeneration::new(2).expect("fixture generation is non-zero");
    let units = ResourceCapacity::new(2).expect("fixture units are non-zero");
    let mut registry = crate::ResourceRegistry::<1>::new().expect("fixture registry is bounded");
    registry
        .register(ResourceDescriptor::new(
            resource_id,
            ResourceOwnerId::from_u128(81),
            ResourceKind::Compute,
            units,
            generation,
            ResourceShareMode::Exclusive,
        ))
        .expect("fixture compute resource registers");
    let request = ResourceRequest::new(
        resource_id,
        generation,
        execution_id,
        units,
        4,
        time(5),
        time(valid_until),
    )
    .expect("fixture resource request is coherent");
    registry
        .acquire(request, time(5))
        .expect("fixture arbiter admits available compute resource")
}

fn full_resource_leases(execution_id: ExecutionId, valid_until: u64) -> ModelResourceLeaseSet {
    const MEMORY_BYTES: u64 = 8 * 1024 * 1024 * 1024;
    let mut registry = crate::ResourceRegistry::<3>::new().expect("fixture registry is bounded");
    for descriptor in [
        ResourceDescriptor::new(
            ResourceId::from_u128(82),
            ResourceOwnerId::from_u128(81),
            ResourceKind::Compute,
            ResourceCapacity::new(2).expect("CPU units are non-zero"),
            ResourceGeneration::new(1).expect("CPU generation is non-zero"),
            ResourceShareMode::Exclusive,
        ),
        ResourceDescriptor::new(
            ResourceId::from_u128(83),
            ResourceOwnerId::from_u128(81),
            ResourceKind::Memory,
            ResourceCapacity::new(MEMORY_BYTES).expect("memory bytes are non-zero"),
            ResourceGeneration::new(2).expect("memory generation is non-zero"),
            ResourceShareMode::Exclusive,
        ),
        ResourceDescriptor::new(
            ResourceId::from_u128(84),
            ResourceOwnerId::from_u128(81),
            ResourceKind::Compute,
            ResourceCapacity::new(1).expect("execution units are non-zero"),
            ResourceGeneration::new(3).expect("execution generation is non-zero"),
            ResourceShareMode::Exclusive,
        ),
    ] {
        registry
            .register(descriptor)
            .expect("fixture model resource registers");
    }
    registry
        .acquire_model_resources(
            full_resource_requirements(),
            execution_id,
            4,
            time(5),
            time(valid_until),
            time(5),
        )
        .expect("fixture model resources admit atomically")
}

fn timing() -> ModelLoadTiming {
    ModelLoadTiming::new(time(1), time(2), time(3), time(4), time(100))
        .expect("fixture timing is ordered")
}

fn deployment_timing(start: u64) -> ModelLoadTiming {
    ModelLoadTiming::new(
        time(start),
        time(start + 1),
        time(start + 2),
        time(start + 3),
        time(start + 100),
    )
    .expect("deployment timing is ordered")
}

#[derive(Debug, Clone, Copy)]
enum FakeOutcome {
    OnTime,
    AtDeadline,
    Failed,
    ShouldNotRun,
}

#[derive(Debug)]
struct FakeBackend {
    descriptor: ModelDescriptor,
    health: Option<ModelHealth>,
    outcome: FakeOutcome,
    loaded: bool,
    heterogeneous_calls: u32,
    unload_failure: Option<ModelBackendFailureCode>,
}

impl FakeBackend {
    fn new(outcome: FakeOutcome) -> Self {
        Self::with_descriptor(&descriptor(), outcome)
    }

    fn with_descriptor(descriptor: &ModelDescriptor, outcome: FakeOutcome) -> Self {
        Self {
            descriptor: *descriptor,
            health: None,
            outcome,
            loaded: false,
            heterogeneous_calls: 0,
            unload_failure: None,
        }
    }

    fn with_unload_failure(descriptor: &ModelDescriptor, code: ModelBackendFailureCode) -> Self {
        let mut backend = Self::with_descriptor(descriptor, FakeOutcome::OnTime);
        backend.unload_failure = Some(code);
        backend
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct TestStatePayload {
    binding: StateViewBinding<1>,
    value: u32,
    valid_until: Option<Timestamp>,
}

impl ModelStatePayload<1> for TestStatePayload {
    fn state_binding(&self) -> StateViewBinding<1> {
        self.binding
    }

    fn payload_valid_until(&self) -> Option<Timestamp> {
        self.valid_until
    }
}

fn state_binding() -> StateViewBinding<1> {
    StateViewBinding::new(StateViewLineage::new(
        time(10),
        [StateFieldLineage::new(
            StateFieldId::from_u128(11),
            StateSourceId::from_u128(12),
            StateVersion::new(3),
            time(0),
            time(100),
        )],
    ))
    .expect("fixture state binding is valid")
}

fn state_input(model_id: u128, deadline: u64) -> BoundModelStateInput<TestStatePayload, 1> {
    let binding = state_binding();
    let input = ModelStateInput::new(
        kinetra_core::ModelId::from_u128(model_id),
        ModelRevision::new(1).unwrap(),
        InferenceId::from_u128(21),
        ExecutionId::from_u128(22),
        time(10),
        time(deadline),
        binding,
    )
    .expect("fixture state input is valid");
    BoundModelStateInput::new(
        input,
        TestStatePayload {
            binding,
            value: 7,
            valid_until: None,
        },
    )
    .expect("fixture payload is bound to state input")
}

impl ModelInferenceBackend for FakeBackend {
    fn load(&mut self, descriptor: ModelDescriptor) -> Result<(), ModelBackendFailure> {
        if descriptor != self.descriptor {
            return Err(ModelBackendFailure::new(
                ModelBackendFailureCode::ArtifactDigestMismatch,
            ));
        }
        self.loaded = true;
        Ok(())
    }

    fn validate(
        &mut self,
        descriptor: ModelDescriptor,
        validated_at: Timestamp,
        health_valid_until: Timestamp,
    ) -> Result<ModelValidationEvidence, ModelBackendFailure> {
        if !self.loaded {
            return Err(ModelBackendFailure::new(
                ModelBackendFailureCode::ArtifactLoad,
            ));
        }
        self.health = Some(
            ModelHealth::new(
                1,
                HealthStatus::Healthy,
                HEALTH_SOURCE,
                StateVersion::new(1),
                validated_at,
                health_valid_until,
            )
            .map_err(|_| ModelBackendFailure::new(ModelBackendFailureCode::SchemaMismatch))?,
        );
        Ok(ModelValidationEvidence::new(
            descriptor.artifact_digest(),
            64,
            16,
            descriptor.policy_contract_revision(),
            true,
        ))
    }

    fn infer(&mut self, _input: &MotionModelInput) -> Result<MotionAction, ModelBackendFailure> {
        match self.outcome {
            FakeOutcome::OnTime | FakeOutcome::AtDeadline => Ok(MotionAction::Stop),
            FakeOutcome::Failed => {
                Err(ModelBackendFailure::new(ModelBackendFailureCode::Inference))
            }
            FakeOutcome::ShouldNotRun => panic!("resource rejection must precede inference"),
        }
    }

    fn cancel(&mut self, _inference_id: InferenceId) -> Result<(), ModelBackendFailure> {
        Ok(())
    }

    fn unload(&mut self) -> Result<(), ModelBackendFailure> {
        if let Some(code) = self.unload_failure {
            return Err(ModelBackendFailure::new(code));
        }
        self.loaded = false;
        self.health = None;
        Ok(())
    }

    fn health(&self) -> ModelHealth {
        self.health.unwrap_or_else(|| {
            ModelHealth::new(
                1,
                HealthStatus::Unknown,
                HEALTH_SOURCE,
                StateVersion::new(0),
                time(0),
                time(1),
            )
            .expect("fake initial health is coherent")
        })
    }
}

impl ModelStateInferenceBackend<TestStatePayload, 1> for FakeBackend {
    type Output = u32;

    fn infer_state(
        &mut self,
        input: &BoundModelStateInput<TestStatePayload, 1>,
    ) -> Result<Self::Output, ModelBackendFailure> {
        if matches!(self.outcome, FakeOutcome::ShouldNotRun) {
            panic!("resource rejection must precede heterogeneous inference");
        }
        self.heterogeneous_calls = self.heterogeneous_calls.saturating_add(1);
        Ok(input.payload().value.saturating_add(35))
    }
}

#[test]
fn test_registry_is_bounded_and_rejects_duplicate_revision() {
    let mut registry =
        ModelRegistry::new(ModelRegistryCapacity::new(1).expect("capacity is non-zero"));
    registry
        .register(descriptor())
        .expect("first descriptor fits");
    assert!(matches!(
        registry.register(descriptor()),
        Err(ModelRegistryError::Duplicate { .. })
    ));
    assert_eq!(registry.len(), 1);
}

#[test]
fn test_deployment_manager_rejects_zero_fixed_capacities() {
    assert!(matches!(
        ModelDeploymentManager::<FakeBackend, 0, 1>::new(
            ModelId::from_u128(1),
            deployment_requirement(),
        ),
        Err(ModelDeploymentManagerError::ZeroInferenceReceiptCapacity)
    ));
    assert!(matches!(
        ModelDeploymentManager::<FakeBackend, 1, 0>::new(
            ModelId::from_u128(1),
            deployment_requirement(),
        ),
        Err(ModelDeploymentManagerError::ZeroDeploymentReceiptCapacity)
    ));
}

#[test]
fn test_runner_becomes_ready_only_after_load_validation_and_health() {
    let mut runner =
        MotionInferenceRunner::<_, 2>::new(descriptor(), FakeBackend::new(FakeOutcome::OnTime))
            .expect("capacity is non-zero");
    assert_eq!(runner.lifecycle(), ModelLifecycleState::Registered);

    runner
        .load_and_validate(timing())
        .expect("fake backend validates");

    assert_eq!(runner.lifecycle(), ModelLifecycleState::Ready);
    assert!(runner.validation().is_some());
}

#[test]
fn test_runner_lifecycle_rejects_regressed_time_and_unloads_explicitly() {
    let model = descriptor();
    let mut runner = MotionInferenceRunner::<_, 1>::new(
        model,
        FakeBackend::with_descriptor(&model, FakeOutcome::ShouldNotRun),
    )
    .expect("capacity is non-zero");
    runner
        .load_and_validate(timing())
        .expect("fake backend validates");

    assert!(matches!(
        runner.mark_degraded(time(3)),
        Err(ModelRunnerError::InvalidTime(_))
    ));
    assert!(matches!(
        runner.unload(
            ModelUnloadTiming::new(other_time(5), other_time(6))
                .expect("other-clock interval is internally ordered")
        ),
        Err(ModelRunnerError::InvalidTime(_))
    ));
    assert_eq!(runner.lifecycle(), ModelLifecycleState::Ready);

    let transition = runner
        .unload(ModelUnloadTiming::new(time(5), time(6)).expect("unload interval is ordered"))
        .expect("backend unload succeeds");
    assert_eq!(transition.from(), ModelLifecycleState::Unloading);
    assert_eq!(transition.to(), ModelLifecycleState::Unloaded);
    assert_eq!(runner.lifecycle(), ModelLifecycleState::Unloaded);
    assert!(runner.validation().is_none());
    assert!(matches!(
        runner.run(&input(40, 20), time(19)).outcome(),
        ModelInferenceOutcome::ModelUnavailable { .. }
    ));
}

#[test]
fn test_ready_runner_accepts_on_time_output_and_retains_bounded_receipt() {
    let mut runner =
        MotionInferenceRunner::<_, 1>::new(descriptor(), FakeBackend::new(FakeOutcome::OnTime))
            .expect("capacity is non-zero");
    runner
        .load_and_validate(timing())
        .expect("fake backend validates");

    let first_input = input(11, 20);
    let first = runner.run(&first_input, time(19));
    assert!(matches!(
        first.outcome(),
        ModelInferenceOutcome::Completed(_)
    ));
    let second_input = input(12, 20);
    let second = runner.run(&second_input, time(19));
    assert!(runner.receipt(InferenceId::from_u128(11)).is_none());
    assert_eq!(runner.receipt(InferenceId::from_u128(12)), Some(second));
    assert_eq!(runner.receipt_count(), 1);
}

#[test]
fn test_completion_at_exclusive_deadline_is_never_eligible() {
    let mut runner =
        MotionInferenceRunner::<_, 1>::new(descriptor(), FakeBackend::new(FakeOutcome::AtDeadline))
            .expect("capacity is non-zero");
    runner
        .load_and_validate(timing())
        .expect("fake backend validates");

    let inference = input(11, 20);
    assert!(matches!(
        runner.run(&inference, time(20)).outcome(),
        ModelInferenceOutcome::DeadlineMissed { .. }
    ));
}

#[test]
fn test_backend_failure_becomes_typed_receipt_without_retry() {
    let mut runner =
        MotionInferenceRunner::<_, 1>::new(descriptor(), FakeBackend::new(FakeOutcome::Failed))
            .expect("capacity is non-zero");
    runner
        .load_and_validate(timing())
        .expect("fake backend validates");

    let inference = input(11, 20);
    assert!(matches!(
        runner.run(&inference, time(19)).outcome(),
        ModelInferenceOutcome::BackendFailed { failure, .. }
            if failure.code() == ModelBackendFailureCode::Inference
    ));
}

#[test]
fn test_registered_model_does_not_call_backend_inference() {
    let mut runner =
        MotionInferenceRunner::<_, 1>::new(descriptor(), FakeBackend::new(FakeOutcome::OnTime))
            .expect("capacity is non-zero");

    let inference = input(11, 20);
    assert!(matches!(
        runner.run(&inference, time(19)).outcome(),
        ModelInferenceOutcome::ModelUnavailable { .. }
    ));
}

#[test]
fn test_model_resource_lease_is_required_and_retained_in_motion_receipt() {
    let descriptor = descriptor_with_resource();
    let mut rejected = MotionInferenceRunner::<_, 1>::new(
        descriptor,
        FakeBackend::with_descriptor(&descriptor, FakeOutcome::ShouldNotRun),
    )
    .expect("capacity is non-zero");
    rejected
        .load_and_validate(timing())
        .expect("fake backend validates");
    let inference = input_with_descriptor(&descriptor, 31, 20);
    assert!(matches!(
        rejected.run(&inference, time(19)).outcome(),
        ModelInferenceOutcome::ModelUnavailable { .. }
    ));

    let mut accepted = MotionInferenceRunner::<_, 1>::new(
        descriptor,
        FakeBackend::with_descriptor(&descriptor, FakeOutcome::OnTime),
    )
    .expect("capacity is non-zero");
    accepted
        .load_and_validate(timing())
        .expect("fake backend validates");
    let lease = resource_lease(inference.execution_id(), 20);
    let receipt = accepted.run_with_resource(&inference, time(19), lease);
    assert!(matches!(
        receipt.outcome(),
        ModelInferenceOutcome::Completed(_)
    ));
    assert_eq!(
        receipt
            .eligibility()
            .expect("accepted inference retains eligibility")
            .resource_lease(),
        Some(lease)
    );
}

#[test]
fn test_motion_runner_rejects_resource_lease_that_ends_before_deadline() {
    let descriptor = descriptor_with_resource();
    let mut runner = MotionInferenceRunner::<_, 1>::new(
        descriptor,
        FakeBackend::with_descriptor(&descriptor, FakeOutcome::ShouldNotRun),
    )
    .expect("capacity is non-zero");
    runner
        .load_and_validate(timing())
        .expect("fake backend validates");
    let inference = input_with_descriptor(&descriptor, 32, 20);

    assert!(matches!(
        runner
            .run_with_resource(
                &inference,
                time(19),
                resource_lease(inference.execution_id(), 19),
            )
            .outcome(),
        ModelInferenceOutcome::ModelUnavailable { .. }
    ));
}

#[test]
fn test_motion_runner_retains_full_atomic_resource_evidence() {
    let descriptor = descriptor_with_full_resources();
    let mut runner = MotionInferenceRunner::<_, 1>::new(
        descriptor,
        FakeBackend::with_descriptor(&descriptor, FakeOutcome::OnTime),
    )
    .expect("capacity is non-zero");
    runner
        .load_and_validate(timing())
        .expect("fake backend validates");
    let inference = input_with_descriptor(&descriptor, 33, 20);
    let leases = full_resource_leases(inference.execution_id(), 20);

    let receipt = runner.run_with_resources(&inference, time(19), &leases);
    assert!(matches!(
        receipt.outcome(),
        ModelInferenceOutcome::Completed(_)
    ));
    assert_eq!(
        receipt
            .eligibility()
            .expect("accepted inference retains eligibility")
            .resource_leases(),
        &leases
    );
}

#[test]
fn test_heterogeneous_runner_rejects_missing_memory_before_backend() {
    let descriptor = descriptor_with_full_resources();
    let mut runner = MotionInferenceRunner::<_, 1>::new(
        descriptor,
        FakeBackend::with_descriptor(&descriptor, FakeOutcome::ShouldNotRun),
    )
    .expect("capacity is non-zero");
    runner
        .load_and_validate(timing())
        .expect("fake backend validates");
    let complete = full_resource_leases(ExecutionId::from_u128(22), 30);
    let missing_memory = ModelResourceLeaseSet::new(complete.cpu(), None, complete.execution());

    assert_eq!(
        runner.run_state_with_resources(state_input(1, 30), time(20), &missing_memory),
        Err(super::HeterogeneousModelRunError::Resource(
            ModelResourceEligibilityError::MissingLease(ModelResourceRole::MemoryBytes),
        ))
    );
}

#[test]
fn test_ready_runner_executes_lineage_bound_heterogeneous_payload() {
    let mut runner =
        MotionInferenceRunner::<_, 1>::new(descriptor(), FakeBackend::new(FakeOutcome::OnTime))
            .expect("capacity is non-zero");
    runner
        .load_and_validate(timing())
        .expect("fake backend validates");

    let result = runner
        .run_state(state_input(1, 30), time(20))
        .expect("ready backend accepts the bound state payload");
    assert_eq!(*result.output(), 42);
    assert_eq!(result.completed_at(), time(20));
    assert_eq!(
        result.input().input().model_id(),
        kinetra_core::ModelId::from_u128(1)
    );
}

#[test]
fn test_heterogeneous_runner_requires_exact_resource_lease_before_backend() {
    let descriptor = descriptor_with_resource();
    let mut rejected = MotionInferenceRunner::<_, 1>::new(
        descriptor,
        FakeBackend::with_descriptor(&descriptor, FakeOutcome::ShouldNotRun),
    )
    .expect("capacity is non-zero");
    rejected
        .load_and_validate(timing())
        .expect("fake backend validates");
    assert_eq!(
        rejected.run_state(state_input(1, 30), time(20)),
        Err(super::HeterogeneousModelRunError::Resource(
            ModelResourceEligibilityError::MissingLease(ModelResourceRole::ExecutionSlot),
        ))
    );

    let mut accepted = MotionInferenceRunner::<_, 1>::new(
        descriptor,
        FakeBackend::with_descriptor(&descriptor, FakeOutcome::OnTime),
    )
    .expect("capacity is non-zero");
    accepted
        .load_and_validate(timing())
        .expect("fake backend validates");
    let result = accepted
        .run_state_with_resource(
            state_input(1, 30),
            time(20),
            resource_lease(ExecutionId::from_u128(22), 30),
        )
        .expect("exact resource evidence admits heterogeneous inference");
    assert_eq!(*result.output(), 42);
}

#[test]
fn test_heterogeneous_runner_fails_closed_before_backend_and_at_deadline() {
    let mut runner =
        MotionInferenceRunner::<_, 1>::new(descriptor(), FakeBackend::new(FakeOutcome::OnTime))
            .expect("capacity is non-zero");
    assert_eq!(
        runner.run_state(state_input(1, 30), time(20)),
        Err(super::HeterogeneousModelRunError::ModelUnavailable)
    );

    runner
        .load_and_validate(timing())
        .expect("fake backend validates");
    assert_eq!(
        runner.run_state(state_input(1, 30), time(30)),
        Err(super::HeterogeneousModelRunError::DeadlineMissed)
    );
}

#[test]
fn test_heterogeneous_runner_rejects_completion_on_another_clock_before_backend() {
    let mut runner =
        MotionInferenceRunner::<_, 1>::new(descriptor(), FakeBackend::new(FakeOutcome::OnTime))
            .expect("capacity is non-zero");
    runner
        .load_and_validate(timing())
        .expect("fake backend validates");

    assert!(matches!(
        runner.run_state(state_input(1, 30), other_time(20)),
        Err(super::HeterogeneousModelRunError::Completion(
            kinetra_core::BoundModelStateOutputError::InvalidCompletionTime(_)
        ))
    ));
}

#[test]
fn test_deployment_identity_and_revision_preconditions_reject_before_admission() {
    let requirement = deployment_requirement();
    let mut resources = deployment_registry();
    let mut deployment =
        ModelDeploymentManager::<FakeBackend, 1, 4>::new(ModelId::from_u128(1), requirement)
            .expect("deployment capacities are non-zero");
    let first = descriptor_revision(1);
    let foreign = descriptor_revision_for(ModelId::from_u128(2), 1);

    let wrong_model = deployment
        .load_initial(
            &mut resources,
            correlation(90),
            ExecutionId::from_u128(91),
            4,
            foreign,
            FakeBackend::with_descriptor(&foreign, FakeOutcome::ShouldNotRun),
            deployment_timing(10),
        )
        .expect("identity rejection is auditable");
    assert_eq!(
        wrong_model.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::ModelMismatch)
    );
    assert!(wrong_model.lease().is_none());
    assert!(deployment.active_descriptor().is_none());

    deployment
        .load_initial(
            &mut resources,
            correlation(92),
            ExecutionId::from_u128(93),
            4,
            first,
            FakeBackend::with_descriptor(&first, FakeOutcome::OnTime),
            deployment_timing(20),
        )
        .expect("initial revision commits");
    let stale = deployment
        .upgrade(
            &mut resources,
            correlation(94),
            ExecutionId::from_u128(95),
            4,
            first,
            FakeBackend::with_descriptor(&first, FakeOutcome::ShouldNotRun),
            deployment_timing(30),
        )
        .expect("non-newer revision rejection is auditable");
    assert_eq!(
        stale.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::RevisionNotNewer)
    );
    assert!(stale.lease().is_none());
    assert_eq!(deployment.active_descriptor(), Some(first));
    assert!(deployment.rollback_descriptor().is_none());
    assert!(resources.active_lease(requirement.resource_id()).is_none());
}

#[test]
fn test_deployment_upgrade_failure_preserves_active_and_rollback_restores_ready_revision() {
    let requirement = deployment_requirement();
    let mut resources = deployment_registry();
    let mut deployment =
        ModelDeploymentManager::<FakeBackend, 2, 8>::new(ModelId::from_u128(1), requirement)
            .expect("deployment capacities are non-zero");
    let first = descriptor_revision(1);
    let second = descriptor_revision(2);

    let initial = deployment
        .load_initial(
            &mut resources,
            correlation(100),
            ExecutionId::from_u128(101),
            4,
            first,
            FakeBackend::with_descriptor(&first, FakeOutcome::OnTime),
            deployment_timing(10),
        )
        .expect("initial candidate commits");
    assert_eq!(initial.outcome(), ModelDeploymentOutcome::Committed);
    assert_eq!(deployment.active_descriptor(), Some(first));
    assert!(deployment.rollback_descriptor().is_none());
    assert!(resources.active_lease(requirement.resource_id()).is_none());

    let rejected = deployment
        .upgrade(
            &mut resources,
            correlation(110),
            ExecutionId::from_u128(111),
            4,
            second,
            FakeBackend::with_descriptor(&first, FakeOutcome::ShouldNotRun),
            deployment_timing(20),
        )
        .expect("candidate rejection is an auditable outcome");
    assert_eq!(
        rejected.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateBackend(
            ModelBackendFailureCode::ArtifactDigestMismatch,
        ))
    );
    assert_eq!(deployment.active_descriptor(), Some(first));
    assert!(deployment.rollback_descriptor().is_none());

    let upgraded = deployment
        .upgrade(
            &mut resources,
            correlation(120),
            ExecutionId::from_u128(121),
            4,
            second,
            FakeBackend::with_descriptor(&second, FakeOutcome::OnTime),
            deployment_timing(30),
        )
        .expect("validated candidate cuts over atomically");
    assert_eq!(upgraded.outcome(), ModelDeploymentOutcome::Committed);
    assert_eq!(deployment.active_descriptor(), Some(second));
    assert_eq!(deployment.rollback_descriptor(), Some(first));

    deployment
        .mark_active_failed(time(40))
        .expect("active health failure becomes authoritative");
    assert_eq!(
        deployment.active_lifecycle(),
        Some(ModelLifecycleState::Failed)
    );
    assert!(deployment.active_runner().is_none());

    let rollback = deployment
        .rollback(
            &mut resources,
            correlation(130),
            ExecutionId::from_u128(131),
            7,
            time(41),
            time(42),
        )
        .expect("warm revision restores atomically");
    assert_eq!(rollback.outcome(), ModelDeploymentOutcome::Committed);
    assert_eq!(deployment.active_descriptor(), Some(first));
    assert_eq!(deployment.rollback_descriptor(), Some(second));
    assert_eq!(
        deployment.active_lifecycle(),
        Some(ModelLifecycleState::Ready)
    );
    assert!(deployment.active_runner().is_some());
    assert!(resources.active_lease(requirement.resource_id()).is_none());

    let unavailable = deployment
        .rollback(
            &mut resources,
            correlation(140),
            ExecutionId::from_u128(141),
            7,
            time(43),
            time(44),
        )
        .expect("failed fallback is an auditable rejection");
    assert_eq!(
        unavailable.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::RollbackUnavailable)
    );
    assert!(unavailable.lease().is_none());
    assert_eq!(deployment.active_descriptor(), Some(first));
    assert_eq!(deployment.rollback_descriptor(), Some(second));

    assert_eq!(deployment.receipt_count(), 5);
}

#[test]
fn test_deployment_conflict_and_occupied_rollback_slot_fail_closed() {
    let requirement = deployment_requirement();
    let mut resources = deployment_registry();
    let blocker_execution = ExecutionId::from_u128(200);
    let blocker = resources
        .acquire_model_deployment_resource(
            requirement,
            blocker_execution,
            9,
            time(1),
            time(100),
            time(1),
        )
        .expect("fixture holds deployment coordinator");
    let mut deployment =
        ModelDeploymentManager::<FakeBackend, 1, 4>::new(ModelId::from_u128(1), requirement)
            .expect("deployment capacities are non-zero");
    let first = descriptor_revision(1);
    let second = descriptor_revision(2);
    let third = descriptor_revision(3);

    let conflict = deployment
        .load_initial(
            &mut resources,
            correlation(201),
            ExecutionId::from_u128(202),
            4,
            first,
            FakeBackend::with_descriptor(&first, FakeOutcome::ShouldNotRun),
            deployment_timing(10),
        )
        .expect("resource conflict is retained as rejection");
    assert_eq!(
        conflict.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::ResourceUnavailable)
    );
    assert!(conflict.lease().is_none());
    assert!(deployment.active_descriptor().is_none());
    resources
        .release(blocker, blocker_execution)
        .expect("fixture releases coordinator");

    deployment
        .load_initial(
            &mut resources,
            correlation(210),
            ExecutionId::from_u128(211),
            4,
            first,
            FakeBackend::with_descriptor(&first, FakeOutcome::OnTime),
            deployment_timing(20),
        )
        .expect("initial revision commits");
    deployment
        .upgrade(
            &mut resources,
            correlation(220),
            ExecutionId::from_u128(221),
            4,
            second,
            FakeBackend::with_descriptor(&second, FakeOutcome::OnTime),
            deployment_timing(30),
        )
        .expect("second revision commits");

    let occupied = deployment
        .upgrade(
            &mut resources,
            correlation(230),
            ExecutionId::from_u128(231),
            4,
            third,
            FakeBackend::with_descriptor(&third, FakeOutcome::ShouldNotRun),
            deployment_timing(40),
        )
        .expect("occupied rollback slot is an auditable rejection");
    assert_eq!(
        occupied.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::RollbackSlotOccupied)
    );
    assert!(occupied.lease().is_none());
    assert_eq!(deployment.active_descriptor(), Some(second));
    assert_eq!(deployment.rollback_descriptor(), Some(first));
    assert!(resources.active_lease(requirement.resource_id()).is_none());
}

#[test]
fn test_deployment_unload_reopens_upgrade_and_receipt_ring_is_bounded() {
    let requirement = deployment_requirement();
    let mut resources = deployment_registry();
    let mut deployment =
        ModelDeploymentManager::<FakeBackend, 1, 4>::new(ModelId::from_u128(1), requirement)
            .expect("deployment capacities are non-zero");
    let first = descriptor_revision(1);
    let second = descriptor_revision(2);
    let third = descriptor_revision(3);
    deployment
        .load_initial(
            &mut resources,
            correlation(210),
            ExecutionId::from_u128(211),
            4,
            first,
            FakeBackend::with_descriptor(&first, FakeOutcome::OnTime),
            deployment_timing(20),
        )
        .expect("initial revision commits");
    deployment
        .upgrade(
            &mut resources,
            correlation(220),
            ExecutionId::from_u128(221),
            4,
            second,
            FakeBackend::with_descriptor(&second, FakeOutcome::OnTime),
            deployment_timing(30),
        )
        .expect("second revision commits");

    deployment
        .unload_rollback(
            &mut resources,
            correlation(240),
            ExecutionId::from_u128(241),
            4,
            ModelUnloadTiming::new(time(50), time(51)).expect("unload interval is ordered"),
        )
        .expect("rollback revision unloads explicitly");
    deployment
        .upgrade(
            &mut resources,
            correlation(250),
            ExecutionId::from_u128(251),
            4,
            third,
            FakeBackend::with_descriptor(&third, FakeOutcome::OnTime),
            deployment_timing(60),
        )
        .expect("third revision commits after rollback release");
    deployment
        .unload_active(
            &mut resources,
            correlation(260),
            ExecutionId::from_u128(261),
            4,
            ModelUnloadTiming::new(time(70), time(71)).expect("unload interval is ordered"),
        )
        .expect("active revision unloads explicitly");
    deployment
        .unload_rollback(
            &mut resources,
            correlation(270),
            ExecutionId::from_u128(271),
            4,
            ModelUnloadTiming::new(time(80), time(81)).expect("unload interval is ordered"),
        )
        .expect("remaining rollback unloads explicitly");

    assert!(deployment.active_descriptor().is_none());
    assert!(deployment.rollback_descriptor().is_none());
    assert_eq!(deployment.receipt_count(), 4);
    let retained_actions = deployment
        .receipts()
        .map(|receipt| receipt.action())
        .collect::<Vec<_>>();
    assert_eq!(
        retained_actions,
        vec![
            ModelDeploymentAction::UnloadRollback {
                target: ModelRevision::new(1).expect("revision is non-zero"),
            },
            ModelDeploymentAction::Upgrade {
                from: ModelRevision::new(2).expect("revision is non-zero"),
                target: ModelRevision::new(3).expect("revision is non-zero"),
            },
            ModelDeploymentAction::UnloadActive {
                target: ModelRevision::new(3).expect("revision is non-zero"),
            },
            ModelDeploymentAction::UnloadRollback {
                target: ModelRevision::new(2).expect("revision is non-zero"),
            },
        ]
    );
    assert!(resources.active_lease(requirement.resource_id()).is_none());
}

#[test]
fn test_deployment_unload_failure_and_empty_window_never_drop_selected_revision() {
    let requirement = deployment_requirement();
    let first = descriptor_revision(1);
    let mut resources = deployment_registry();
    let mut deployment =
        ModelDeploymentManager::<FakeBackend, 1, 4>::new(ModelId::from_u128(1), requirement)
            .expect("deployment capacities are non-zero");
    deployment
        .load_initial(
            &mut resources,
            correlation(300),
            ExecutionId::from_u128(301),
            4,
            first,
            FakeBackend::with_unload_failure(&first, ModelBackendFailureCode::Cancellation),
            deployment_timing(10),
        )
        .expect("initial revision commits");

    let empty_window = deployment.unload_active(
        &mut resources,
        correlation(310),
        ExecutionId::from_u128(311),
        4,
        ModelUnloadTiming::new(time(20), time(20)).expect("equal times are ordered"),
    );
    assert_eq!(
        empty_window,
        Err(ModelDeploymentManagerError::Receipt(
            kinetra_core::ModelDeploymentReceiptError::EmptyWindow,
        ))
    );
    assert_eq!(deployment.active_descriptor(), Some(first));
    assert_eq!(
        deployment.active_lifecycle(),
        Some(ModelLifecycleState::Ready)
    );

    let failed = deployment
        .unload_active(
            &mut resources,
            correlation(320),
            ExecutionId::from_u128(321),
            4,
            ModelUnloadTiming::new(time(21), time(22)).expect("unload interval is ordered"),
        )
        .expect("backend cleanup failure is retained as a rejection");
    assert_eq!(
        failed.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::UnloadBackend(
            ModelBackendFailureCode::Cancellation,
        ))
    );
    assert_eq!(failed.before(), failed.after());
    assert_eq!(deployment.active_descriptor(), Some(first));
    assert_eq!(
        deployment.active_lifecycle(),
        Some(ModelLifecycleState::Failed)
    );
    assert!(deployment.active_runner().is_none());
    assert!(resources.active_lease(requirement.resource_id()).is_none());
}

fn loaded_deployment<const RECEIPTS: usize>() -> (
    ModelDeploymentManager<FakeBackend, 2, RECEIPTS>,
    crate::ResourceRegistry<1>,
) {
    let mut resources = deployment_registry();
    let mut deployment =
        ModelDeploymentManager::new(ModelId::from_u128(1), deployment_requirement())
            .expect("bounded deployment");
    let first = descriptor_revision(1);
    deployment
        .load_initial(
            &mut resources,
            correlation(400),
            ExecutionId::from_u128(401),
            4,
            first,
            FakeBackend::with_descriptor(&first, FakeOutcome::OnTime),
            deployment_timing(1),
        )
        .expect("initial revision loads");
    (deployment, resources)
}

fn upgraded_deployment<const RECEIPTS: usize>() -> (
    ModelDeploymentManager<FakeBackend, 2, RECEIPTS>,
    crate::ResourceRegistry<1>,
) {
    let (mut deployment, mut resources) = loaded_deployment();
    let second = descriptor_revision(2);
    deployment
        .upgrade(
            &mut resources,
            correlation(410),
            ExecutionId::from_u128(411),
            4,
            second,
            FakeBackend::with_descriptor(&second, FakeOutcome::OnTime),
            deployment_timing(20),
        )
        .expect("newer revision upgrades");
    (deployment, resources)
}

#[test]
fn test_rollback_rechecks_health_at_exclusive_cutover_deadline() {
    for (start, end, committed) in [(99, 100, true), (100, 101, false), (101, 102, false)] {
        let (mut deployment, mut resources) = upgraded_deployment::<4>();
        let before = deployment.snapshot().expect("valid slots");
        let receipt = deployment
            .rollback(
                &mut resources,
                correlation(420),
                ExecutionId::from_u128(421),
                4,
                time(start),
                time(end),
            )
            .expect("rollback has auditable outcome");
        if committed {
            assert_eq!(receipt.outcome(), ModelDeploymentOutcome::Committed);
            assert_eq!(deployment.active_descriptor(), Some(descriptor_revision(1)));
        } else {
            assert_eq!(
                receipt.outcome(),
                ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::RollbackUnavailable,)
            );
            assert_eq!(deployment.snapshot().expect("valid slots"), before);
            assert!(receipt.lease().is_none());
        }
        assert!(
            resources
                .active_lease(deployment_requirement().resource_id())
                .is_none()
        );
    }
}

#[test]
fn test_deployment_clock_fence_survives_receipt_overwrite_and_active_failure() {
    let (mut deployment, mut resources) = upgraded_deployment::<1>();
    deployment
        .mark_active_failed(time(40))
        .expect("health failure recorded");
    for (start, end) in [
        (time(22), time(24)),
        (time(39), time(41)),
        (other_time(41), other_time(42)),
    ] {
        assert!(matches!(
            deployment.rollback(
                &mut resources,
                correlation(430),
                ExecutionId::from_u128(431),
                4,
                start,
                end,
            ),
            Err(ModelDeploymentManagerError::Runner(
                ModelRunnerError::InvalidTime(_)
            ))
        ));
    }
    assert_eq!(deployment.active_descriptor(), Some(descriptor_revision(2)));
    assert_eq!(deployment.receipt_count(), 1);
    let result = deployment
        .rollback(
            &mut resources,
            correlation(432),
            ExecutionId::from_u128(433),
            4,
            time(40),
            time(41),
        )
        .expect("rollback after latest failure is valid");
    assert_eq!(result.outcome(), ModelDeploymentOutcome::Committed);
    assert!(
        resources
            .active_lease(deployment_requirement().resource_id())
            .is_none()
    );
}

#[test]
fn test_deployment_rejects_backdated_upgrade_and_failure_after_cutover() {
    let (mut deployment, mut resources) = loaded_deployment::<2>();
    let second = descriptor_revision(2);
    assert!(matches!(
        deployment.upgrade(
            &mut resources,
            correlation(440),
            ExecutionId::from_u128(441),
            4,
            second,
            FakeBackend::with_descriptor(&second, FakeOutcome::OnTime),
            deployment_timing(2),
        ),
        Err(ModelDeploymentManagerError::Runner(
            ModelRunnerError::InvalidTime(_)
        ))
    ));
    assert_eq!(deployment.active_descriptor(), Some(descriptor_revision(1)));
    deployment
        .upgrade(
            &mut resources,
            correlation(442),
            ExecutionId::from_u128(443),
            4,
            second,
            FakeBackend::with_descriptor(&second, FakeOutcome::OnTime),
            deployment_timing(20),
        )
        .expect("valid upgrade");
    deployment
        .rollback(
            &mut resources,
            correlation(444),
            ExecutionId::from_u128(445),
            4,
            time(30),
            time(31),
        )
        .expect("valid rollback");
    assert!(matches!(
        deployment.mark_active_failed(time(29)),
        Err(ModelDeploymentManagerError::Runner(
            ModelRunnerError::InvalidTime(_)
        ))
    ));
    assert_eq!(
        deployment.active_lifecycle(),
        Some(ModelLifecycleState::Ready)
    );
}

#[test]
fn test_deployed_inference_preserves_ownership_and_fences_later_lifecycle_calls() {
    let (mut deployment, mut resources) = loaded_deployment::<4>();
    let model = descriptor_revision(1);
    let request = input_with_descriptor(&model, 450, 30);
    let receipt = deployment
        .run_with_resources(&request, time(20), &ModelResourceLeaseSet::default())
        .expect("selected runner handles inference");
    assert!(matches!(
        receipt.outcome(),
        ModelInferenceOutcome::Completed(_)
    ));
    assert_eq!(
        deployment
            .active_runner()
            .expect("read-only view")
            .receipt(request.inference_id()),
        Some(receipt)
    );
    assert!(matches!(
        deployment.unload_active(
            &mut resources,
            correlation(452),
            ExecutionId::from_u128(453),
            4,
            ModelUnloadTiming::new(time(19), time(21)).expect("ordered interval"),
        ),
        Err(ModelDeploymentManagerError::Runner(
            ModelRunnerError::InvalidTime(_)
        ))
    ));
    let unloaded = deployment
        .unload_active(
            &mut resources,
            correlation(454),
            ExecutionId::from_u128(455),
            4,
            ModelUnloadTiming::new(time(20), time(21)).expect("ordered interval"),
        )
        .expect("explicit unload after inference");
    assert_eq!(unloaded.outcome(), ModelDeploymentOutcome::Committed);
    assert!(deployment.active_runner().is_none());
}

#[test]
fn test_deployed_state_inference_rejects_retroactive_request_before_backend() {
    let (mut deployment, _resources) = loaded_deployment::<2>();
    assert!(matches!(
        deployment.run_state_with_resources(
            state_input(1, 30),
            other_time(20),
            &ModelResourceLeaseSet::default(),
        ),
        Err(ModelDeploymentManagerError::Runner(
            ModelRunnerError::InvalidTime(_)
        ))
    ));
    let output = deployment
        .run_state_with_resources(
            state_input(1, 30),
            time(20),
            &ModelResourceLeaseSet::default(),
        )
        .expect("state inference uses selected revision");
    assert_eq!(*output.output(), 42);
    assert!(matches!(
        deployment.run_state_with_resources(
            state_input(1, 30),
            time(21),
            &ModelResourceLeaseSet::default(),
        ),
        Err(ModelDeploymentManagerError::Runner(
            ModelRunnerError::InvalidTime(_)
        ))
    ));
}

#[test]
fn heterogeneous_payload_invalid_time_is_rejected_before_backend() {
    use super::HeterogeneousModelRunError;
    use kinetra_core::TimeError;
    use std::error::Error;

    let cases = [
        (
            other_time(20),
            TimeError::ClockDomainMismatch {
                start: time(10).domain(),
                end: other_time(20).domain(),
            },
        ),
        (
            time(9),
            TimeError::BeforeStart {
                start_nanos: 10,
                end_nanos: 9,
            },
        ),
    ];
    for (deadline, expected) in cases {
        let mut runner = MotionInferenceRunner::<_, 1>::new(
            descriptor(),
            FakeBackend::new(FakeOutcome::ShouldNotRun),
        )
        .expect("bounded fixture runner");
        runner
            .load_and_validate(timing())
            .expect("fixture validates");
        let original = state_input(1, 30);
        let mut payload = *original.payload();
        payload.valid_until = Some(deadline);
        let request = BoundModelStateInput::new(original.input(), payload)
            .expect("payload retains exact state binding");
        for observed in [false, true] {
            let result = if observed {
                runner.run_state_observed(
                    request.clone(),
                    &ModelResourceLeaseSet::default(),
                    || time(12),
                )
            } else {
                runner.run_state(request.clone(), time(20))
            };
            let error = result.expect_err("invalid payload clock/order must reject");
            assert_eq!(
                error,
                HeterogeneousModelRunError::InvalidPayloadValidity(expected)
            );
            assert_eq!(
                error
                    .source()
                    .and_then(|source| source.downcast_ref::<TimeError>()),
                Some(&expected)
            );
        }
    }
}

#[test]
fn heterogeneous_payload_expiry_at_request_is_exclusive() {
    use super::HeterogeneousModelRunError;

    let mut runner = MotionInferenceRunner::<_, 1>::new(
        descriptor(),
        FakeBackend::new(FakeOutcome::ShouldNotRun),
    )
    .expect("bounded fixture runner");
    runner
        .load_and_validate(timing())
        .expect("fixture validates");
    let original = state_input(1, 30);
    let mut payload = *original.payload();
    payload.valid_until = Some(time(10));
    let request = BoundModelStateInput::new(original.input(), payload)
        .expect("payload retains exact state binding");
    assert_eq!(
        runner.run_state(request.clone(), time(20)),
        Err(HeterogeneousModelRunError::PayloadExpired(time(10)))
    );
    assert_eq!(
        runner.run_state_observed(request, &ModelResourceLeaseSet::default(), || time(10)),
        Err(HeterogeneousModelRunError::PayloadExpired(time(10)))
    );
}
