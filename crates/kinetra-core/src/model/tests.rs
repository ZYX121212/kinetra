use std::{num::NonZeroU16, time::Duration};

use crate::{
    BoundModelStateInput, ClockDomain, ExecutionId, FrameId, HealthStatus, InferenceId, IntentId,
    MAX_BOUND_STATE_FIELDS, ModelArtifactDigest, ModelBackendId, ModelDeploymentAction,
    ModelDeploymentFailureReason, ModelDeploymentLeaseEvidence, ModelDeploymentOutcome,
    ModelDeploymentReceipt, ModelDeploymentReceiptError, ModelDeploymentSnapshot, ModelDescriptor,
    ModelDescriptorError, ModelExecutionResourceRequirement, ModelExecutionTargetId, ModelFallback,
    ModelHealth, ModelLatencyContract, ModelLifecycleError, ModelLifecycleState,
    ModelLifecycleTransition, ModelResourceEligibilityError, ModelResourceLeaseSet,
    ModelResourceRequirement, ModelResourceRole, ModelRevision, ModelRuntimeRequirements,
    ModelStateInput, ModelStateInputError, ModelStatePayload, MotionAction, MotionIntent,
    MotionModelInput, MotionModelInputError, MotionModelOutput, PlanarPose, PolicyId,
    ResourceCapacity, ResourceGeneration, ResourceId, ResourceLease, ResourceRequest, StateFieldId,
    StateFieldLineage, StateSnapshot, StateSourceId, StateVersion, StateViewBinding,
    StateViewLineage, Timestamp,
};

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

fn resource_requirements() -> ModelRuntimeRequirements {
    ModelRuntimeRequirements::new(
        NonZeroU16::new(2).expect("fixture thread count is non-zero"),
        1_048_576,
        ModelExecutionTargetId::from_u128(4),
    )
    .expect("fixture memory is non-zero")
    .with_execution_resource(ModelExecutionResourceRequirement::new(
        ResourceId::from_u128(70),
        ResourceGeneration::new(3).expect("fixture generation is non-zero"),
        ResourceCapacity::new(2).expect("fixture units are non-zero"),
    ))
    .expect("execution role is unique")
}

fn full_resource_requirements() -> ModelRuntimeRequirements {
    const MEMORY_BYTES: u64 = 8 * 1024 * 1024 * 1024;
    ModelRuntimeRequirements::new(
        NonZeroU16::new(4).expect("fixture thread count is non-zero"),
        MEMORY_BYTES,
        ModelExecutionTargetId::from_u128(4),
    )
    .expect("fixture memory is non-zero")
    .with_cpu_resource(ModelResourceRequirement::new(
        ResourceId::from_u128(68),
        ResourceGeneration::new(1).expect("fixture generation is non-zero"),
        ResourceCapacity::new(4).expect("fixture units are non-zero"),
    ))
    .expect("CPU reservation covers the declared thread ceiling")
    .with_memory_resource(ModelResourceRequirement::new(
        ResourceId::from_u128(69),
        ResourceGeneration::new(2).expect("fixture generation is non-zero"),
        ResourceCapacity::new(MEMORY_BYTES).expect("fixture bytes are non-zero"),
    ))
    .expect("memory reservation covers the declared byte ceiling")
    .with_execution_resource(ModelResourceRequirement::new(
        ResourceId::from_u128(70),
        ResourceGeneration::new(3).expect("fixture generation is non-zero"),
        ResourceCapacity::new(2).expect("fixture units are non-zero"),
    ))
    .expect("execution role is unique")
}

#[allow(clippy::too_many_arguments)]
fn resource_lease(
    resource_id: ResourceId,
    generation: ResourceGeneration,
    execution_id: ExecutionId,
    units: ResourceCapacity,
    requested_at: Timestamp,
    valid_until: Timestamp,
    granted_at: Timestamp,
) -> ResourceLease {
    let request = ResourceRequest::new(
        resource_id,
        generation,
        execution_id,
        units,
        5,
        requested_at,
        valid_until,
    )
    .expect("fixture resource request is coherent");
    ResourceLease::from_request(request, granted_at)
}

fn descriptor() -> ModelDescriptor {
    ModelDescriptor::new(
        crate::ModelId::from_u128(1),
        ModelRevision::new(1).expect("fixture revision is non-zero"),
        ModelArtifactDigest::from_bytes([7; 32]),
        ModelBackendId::from_u128(2),
        PolicyId::from_u128(3),
        64,
        16,
        1,
        ModelLatencyContract::new(Duration::from_millis(5)).expect("fixture latency is non-zero"),
        ModelRuntimeRequirements::new(
            NonZeroU16::new(1).expect("fixture thread count is non-zero"),
            1_048_576,
            ModelExecutionTargetId::from_u128(4),
        )
        .expect("fixture memory is non-zero"),
        ModelFallback::new(PolicyId::from_u128(5)),
    )
    .expect("fixture descriptor is valid")
}

fn snapshot(valid_until: u64) -> StateSnapshot<PlanarPose> {
    StateSnapshot::new(
        PlanarPose::new(FrameId::from_u128(1), 0.0, 0.0, 0.0).expect("fixture pose is finite"),
        StateVersion::new(9),
        StateSourceId::from_u128(8),
        time(10),
        time(valid_until),
    )
    .expect("fixture snapshot validity is coherent")
}

fn heterogeneous_state_binding() -> StateViewBinding<MAX_BOUND_STATE_FIELDS> {
    let requested_at = time(20);
    let fields = std::array::from_fn(|index| {
        StateFieldLineage::new(
            StateFieldId::from_u128((index + 1) as u128),
            StateSourceId::from_u128((index + 10) as u128),
            StateVersion::new((index + 1) as u64),
            time(10),
            time(100),
        )
    });
    StateViewBinding::new(StateViewLineage::new(requested_at, fields))
        .expect("fixture heterogeneous state binding is valid")
}

#[derive(Debug, Clone, PartialEq)]
struct TestModelPayload {
    binding: StateViewBinding<MAX_BOUND_STATE_FIELDS>,
    scalar: f32,
}

impl ModelStatePayload<MAX_BOUND_STATE_FIELDS> for TestModelPayload {
    fn state_binding(&self) -> StateViewBinding<MAX_BOUND_STATE_FIELDS> {
        self.binding
    }
}

#[test]
fn model_state_input_binds_heterogeneous_state_to_request() {
    let input = ModelStateInput::new(
        crate::ModelId::from_u128(1),
        ModelRevision::new(2).expect("fixture revision is non-zero"),
        InferenceId::from_u128(3),
        crate::ExecutionId::from_u128(4),
        time(20),
        time(30),
        heterogeneous_state_binding(),
    )
    .expect("fixture model state input is valid");

    assert_eq!(input.model_id(), crate::ModelId::from_u128(1));
    assert_eq!(input.model_revision(), ModelRevision::new(2).unwrap());
    assert_eq!(input.inference_id(), InferenceId::from_u128(3));
    assert_eq!(input.execution_id(), crate::ExecutionId::from_u128(4));
    assert_eq!(input.requested_at(), time(20));
    assert_eq!(input.deadline(), time(30));
    assert!(input.state().contains(StateFieldId::from_u128(8)));
}

#[test]
fn model_state_input_rejects_mismatched_time_and_empty_deadline() {
    let state = heterogeneous_state_binding();
    assert_eq!(
        ModelStateInput::new(
            crate::ModelId::from_u128(1),
            ModelRevision::new(2).unwrap(),
            InferenceId::from_u128(3),
            crate::ExecutionId::from_u128(4),
            time(21),
            time(30),
            state,
        ),
        Err(ModelStateInputError::StateTimeMismatch)
    );
    assert_eq!(
        ModelStateInput::new(
            crate::ModelId::from_u128(1),
            ModelRevision::new(2).unwrap(),
            InferenceId::from_u128(3),
            crate::ExecutionId::from_u128(4),
            time(20),
            time(20),
            state,
        ),
        Err(ModelStateInputError::EmptyDeadline)
    );
}

#[test]
fn bound_payload_deadline_cannot_be_extended_by_later_adapter_mutation() {
    struct MutablePayload {
        binding: StateViewBinding<MAX_BOUND_STATE_FIELDS>,
        deadline: std::cell::Cell<Option<Timestamp>>,
    }
    impl ModelStatePayload<MAX_BOUND_STATE_FIELDS> for MutablePayload {
        fn state_binding(&self) -> StateViewBinding<MAX_BOUND_STATE_FIELDS> {
            self.binding
        }
        fn payload_valid_until(&self) -> Option<Timestamp> {
            self.deadline.get()
        }
    }
    let state = heterogeneous_state_binding();
    let envelope = ModelStateInput::new(
        crate::ModelId::from_u128(1),
        ModelRevision::new(2).expect("revision"),
        InferenceId::from_u128(3),
        crate::ExecutionId::from_u128(4),
        time(20),
        time(30),
        state,
    )
    .expect("coherent envelope");
    let bound = BoundModelStateInput::new(
        envelope,
        MutablePayload {
            binding: state,
            deadline: std::cell::Cell::new(Some(time(25))),
        },
    )
    .expect("bound payload");
    bound.payload().deadline.set(Some(time(99)));
    assert_eq!(bound.payload_valid_until(), Some(time(25)));
    bound.payload().deadline.set(None);
    assert_eq!(bound.payload_valid_until(), Some(time(25)));
}

#[test]
fn bound_model_state_input_accepts_only_payload_from_exact_view() {
    let state = heterogeneous_state_binding();
    let input = ModelStateInput::new(
        crate::ModelId::from_u128(1),
        ModelRevision::new(2).unwrap(),
        InferenceId::from_u128(3),
        crate::ExecutionId::from_u128(4),
        time(20),
        time(30),
        state,
    )
    .expect("fixture model state input is valid");
    let payload = TestModelPayload {
        binding: state,
        scalar: 0.5,
    };
    let bound = BoundModelStateInput::new(input, payload.clone())
        .expect("payload and input share exact state binding");
    assert_eq!(bound.input(), input);
    assert_eq!(bound.payload(), &payload);

    let other_state = StateViewBinding::new(StateViewLineage::new(
        time(20),
        std::array::from_fn(|index| {
            StateFieldLineage::new(
                StateFieldId::from_u128((index + 20) as u128),
                StateSourceId::from_u128((index + 10) as u128),
                StateVersion::new((index + 1) as u64),
                time(10),
                time(100),
            )
        }),
    ))
    .expect("second fixture binding is valid");
    assert_eq!(
        BoundModelStateInput::new(
            input,
            TestModelPayload {
                binding: other_state,
                scalar: 0.5,
            },
        ),
        Err(ModelStateInputError::StateBindingMismatch)
    );
}

#[test]
fn test_descriptor_rejects_recursive_fallback() {
    let learned = PolicyId::from_u128(3);
    let result = ModelDescriptor::new(
        crate::ModelId::from_u128(1),
        ModelRevision::new(1).expect("fixture revision is non-zero"),
        ModelArtifactDigest::from_bytes([7; 32]),
        ModelBackendId::from_u128(2),
        learned,
        64,
        16,
        1,
        ModelLatencyContract::new(Duration::from_millis(5)).expect("fixture latency is non-zero"),
        ModelRuntimeRequirements::new(
            NonZeroU16::new(1).expect("fixture thread count is non-zero"),
            1,
            ModelExecutionTargetId::from_u128(4),
        )
        .expect("fixture memory is non-zero"),
        ModelFallback::new(learned),
    );

    assert_eq!(result, Err(ModelDescriptorError::RecursiveFallback));
}

#[test]
fn model_runtime_requirements_bind_exact_execution_resource_lease() {
    let requirements = resource_requirements();
    let declared = requirements
        .execution_resource()
        .expect("fixture declares finite execution resource");
    assert_eq!(declared.resource_id(), ResourceId::from_u128(70));
    assert_eq!(declared.generation().get(), 3);
    assert_eq!(declared.units().get(), 2);
    assert_eq!(requirements.cpu_threads().get(), 2);
    assert_eq!(requirements.maximum_memory_bytes(), 1_048_576);

    let execution_id = ExecutionId::from_u128(40);
    let lease = resource_lease(
        declared.resource_id(),
        declared.generation(),
        execution_id,
        declared.units(),
        time(5),
        time(20),
        time(5),
    );
    assert_eq!(
        requirements.validate_execution_resource_lease(
            execution_id,
            time(10),
            time(20),
            Some(lease),
        ),
        Ok(())
    );
    assert_eq!(
        requirements.validate_execution_resource_lease(execution_id, time(10), time(20), None),
        Err(ModelResourceEligibilityError::MissingLease(
            ModelResourceRole::ExecutionSlot
        ))
    );

    let no_resource = ModelRuntimeRequirements::new(
        NonZeroU16::new(1).expect("fixture thread count is non-zero"),
        1024,
        ModelExecutionTargetId::from_u128(4),
    )
    .expect("fixture memory is non-zero");
    assert_eq!(
        no_resource.validate_execution_resource_lease(
            execution_id,
            time(10),
            time(20),
            Some(lease),
        ),
        Err(ModelResourceEligibilityError::UnexpectedLease(
            ModelResourceRole::ExecutionSlot
        ))
    );
}

#[test]
fn model_runtime_requirements_bind_cpu_memory_and_execution_leases() {
    let requirements = full_resource_requirements();
    let execution_id = ExecutionId::from_u128(40);
    let lease_for = |requirement: ModelResourceRequirement| {
        resource_lease(
            requirement.resource_id(),
            requirement.generation(),
            execution_id,
            requirement.units(),
            time(5),
            time(20),
            time(5),
        )
    };
    let cpu = lease_for(requirements.cpu_resource().expect("CPU requirement"));
    let memory = lease_for(requirements.memory_resource().expect("memory requirement"));
    let execution = lease_for(
        requirements
            .execution_resource()
            .expect("execution requirement"),
    );
    let leases = ModelResourceLeaseSet::new(Some(cpu), Some(memory), Some(execution));

    assert_eq!(
        requirements.validate_resource_leases(execution_id, time(10), time(20), &leases),
        Ok(())
    );
    assert_eq!(
        requirements.validate_resource_lease_presence(&ModelResourceLeaseSet::new(
            Some(cpu),
            None,
            Some(execution),
        )),
        Err(ModelResourceEligibilityError::MissingLease(
            ModelResourceRole::MemoryBytes
        ))
    );
}

#[test]
fn model_resource_reservations_cannot_understate_declared_cpu_or_memory() {
    const MEMORY_BYTES: u64 = 8 * 1024 * 1024 * 1024;
    let base = ModelRuntimeRequirements::new(
        NonZeroU16::new(4).expect("fixture thread count is non-zero"),
        MEMORY_BYTES,
        ModelExecutionTargetId::from_u128(4),
    )
    .expect("fixture memory is non-zero");
    let generation = ResourceGeneration::new(1).expect("fixture generation is non-zero");

    assert_eq!(
        base.with_cpu_resource(ModelResourceRequirement::new(
            ResourceId::from_u128(68),
            generation,
            ResourceCapacity::new(3).expect("fixture units are non-zero"),
        )),
        Err(ModelDescriptorError::InsufficientCpuResourceUnits {
            required: 4,
            declared: 3,
        })
    );
    assert_eq!(
        base.with_memory_resource(ModelResourceRequirement::new(
            ResourceId::from_u128(69),
            generation,
            ResourceCapacity::new(MEMORY_BYTES - 1).expect("fixture bytes are non-zero"),
        )),
        Err(ModelDescriptorError::InsufficientMemoryResourceUnits {
            required: MEMORY_BYTES,
            declared: MEMORY_BYTES - 1,
        })
    );

    let cpu_resource = ModelResourceRequirement::new(
        ResourceId::from_u128(68),
        generation,
        ResourceCapacity::new(4).expect("fixture units are non-zero"),
    );
    let with_cpu = base
        .with_cpu_resource(cpu_resource)
        .expect("first CPU role is valid");
    assert_eq!(
        with_cpu.with_cpu_resource(cpu_resource),
        Err(ModelDescriptorError::DuplicateModelResourceRole(
            ModelResourceRole::CpuThreads
        ))
    );
    assert_eq!(
        with_cpu.with_memory_resource(ModelResourceRequirement::new(
            cpu_resource.resource_id(),
            generation,
            ResourceCapacity::new(MEMORY_BYTES).expect("fixture bytes are non-zero"),
        )),
        Err(ModelDescriptorError::DuplicateModelResource {
            resource_id: cpu_resource.resource_id(),
            existing_role: ModelResourceRole::CpuThreads,
            new_role: ModelResourceRole::MemoryBytes,
        })
    );
}

#[test]
fn model_resource_eligibility_rejects_substitution_and_insufficient_units() {
    let requirements = resource_requirements();
    let declared = requirements
        .execution_resource()
        .expect("fixture declares finite execution resource");
    let execution_id = ExecutionId::from_u128(40);
    let lease = |resource_id, generation, execution_id, units| {
        resource_lease(
            resource_id,
            generation,
            execution_id,
            units,
            time(5),
            time(20),
            time(5),
        )
    };

    assert!(matches!(
        requirements.validate_execution_resource_lease(
            execution_id,
            time(10),
            time(20),
            Some(lease(
                ResourceId::from_u128(71),
                declared.generation(),
                execution_id,
                declared.units(),
            )),
        ),
        Err(ModelResourceEligibilityError::ResourceMismatch { .. })
    ));
    assert!(matches!(
        requirements.validate_execution_resource_lease(
            execution_id,
            time(10),
            time(20),
            Some(lease(
                declared.resource_id(),
                ResourceGeneration::new(4).expect("fixture generation is non-zero"),
                execution_id,
                declared.units(),
            )),
        ),
        Err(ModelResourceEligibilityError::GenerationMismatch { .. })
    ));
    assert!(matches!(
        requirements.validate_execution_resource_lease(
            execution_id,
            time(10),
            time(20),
            Some(lease(
                declared.resource_id(),
                declared.generation(),
                execution_id,
                ResourceCapacity::new(1).expect("fixture units are non-zero"),
            )),
        ),
        Err(ModelResourceEligibilityError::InsufficientUnits { .. })
    ));
    assert!(matches!(
        requirements.validate_execution_resource_lease(
            execution_id,
            time(10),
            time(20),
            Some(lease(
                declared.resource_id(),
                declared.generation(),
                ExecutionId::from_u128(41),
                declared.units(),
            )),
        ),
        Err(ModelResourceEligibilityError::ExecutionMismatch { .. })
    ));
}

#[test]
fn model_resource_eligibility_requires_live_full_deadline_coverage() {
    let requirements = resource_requirements();
    let declared = requirements
        .execution_resource()
        .expect("fixture declares finite execution resource");
    let execution_id = ExecutionId::from_u128(40);
    let lease_until = |valid_until| {
        resource_lease(
            declared.resource_id(),
            declared.generation(),
            execution_id,
            declared.units(),
            time(5),
            time(valid_until),
            time(5),
        )
    };

    assert_eq!(
        requirements.validate_execution_resource_lease(
            execution_id,
            time(10),
            time(20),
            Some(lease_until(10)),
        ),
        Err(ModelResourceEligibilityError::ExpiredAtRequest(
            ModelResourceRole::ExecutionSlot
        ))
    );
    assert_eq!(
        requirements.validate_execution_resource_lease(
            execution_id,
            time(10),
            time(20),
            Some(lease_until(19)),
        ),
        Err(ModelResourceEligibilityError::ExpiresBeforeDeadline(
            ModelResourceRole::ExecutionSlot
        ))
    );

    let other_clock_lease = resource_lease(
        declared.resource_id(),
        declared.generation(),
        execution_id,
        declared.units(),
        other_time(5),
        other_time(20),
        other_time(5),
    );
    assert!(matches!(
        requirements.validate_execution_resource_lease(
            execution_id,
            time(10),
            time(20),
            Some(other_clock_lease),
        ),
        Err(ModelResourceEligibilityError::InvalidLeaseTime { .. })
    ));
}

#[test]
fn test_model_input_preserves_exact_lineage() {
    let descriptor = descriptor();
    let snapshot = snapshot(100);
    let intent = MotionIntent::MoveTo {
        target: PlanarPose::new(FrameId::from_u128(1), 1.0, 2.0, 0.5)
            .expect("fixture target is finite"),
    };
    let lineage = StateViewLineage::new(
        time(20),
        [StateFieldLineage::new(
            StateFieldId::from_u128(90),
            snapshot.source(),
            snapshot.version(),
            snapshot.observed_at(),
            snapshot.valid_until(),
        )],
    );
    let input = MotionModelInput::new_with_lineage(
        InferenceId::from_u128(6),
        descriptor,
        crate::ExecutionId::from_u128(10),
        IntentId::from_u128(7),
        intent,
        &snapshot,
        time(20),
        time(30),
        lineage,
    )
    .expect("fresh state and forward deadline are valid");

    assert_eq!(input.model_id(), descriptor.model_id());
    assert_eq!(input.model_revision(), descriptor.revision());
    assert_eq!(input.artifact_digest(), descriptor.artifact_digest());
    assert_eq!(input.intent(), intent);
    assert_eq!(input.state_source(), snapshot.source());
    assert_eq!(input.state_version(), snapshot.version());
    assert_eq!(input.current_pose(), *snapshot.state());
    assert_eq!(input.state_lineage(), Some(lineage));
}

#[test]
fn test_model_input_rejects_substituted_state_view_lineage() {
    let snapshot = snapshot(100);
    let lineage = StateViewLineage::new(
        time(20),
        [StateFieldLineage::new(
            StateFieldId::from_u128(90),
            snapshot.source(),
            StateVersion::new(10),
            snapshot.observed_at(),
            snapshot.valid_until(),
        )],
    );
    let result = MotionModelInput::new_with_lineage(
        InferenceId::from_u128(6),
        descriptor(),
        crate::ExecutionId::from_u128(10),
        IntentId::from_u128(7),
        MotionIntent::Stop,
        &snapshot,
        time(20),
        time(30),
        lineage,
    );

    assert_eq!(result, Err(MotionModelInputError::StateLineageMismatch));
}

#[test]
fn test_model_input_rejects_state_stale_at_request() {
    let result = MotionModelInput::new(
        InferenceId::from_u128(6),
        descriptor(),
        crate::ExecutionId::from_u128(10),
        IntentId::from_u128(7),
        MotionIntent::Stop,
        &snapshot(20),
        time(20),
        time(30),
    );

    assert!(matches!(
        result,
        Err(MotionModelInputError::StateUnavailable(_))
    ));
}

#[test]
fn test_model_output_rejects_completion_before_request() {
    let input = MotionModelInput::new(
        InferenceId::from_u128(6),
        descriptor(),
        crate::ExecutionId::from_u128(10),
        IntentId::from_u128(7),
        MotionIntent::Stop,
        &snapshot(100),
        time(20),
        time(30),
    )
    .expect("fixture input is valid");

    assert!(MotionModelOutput::new(input, MotionAction::Stop, time(19)).is_err());
}

#[test]
fn test_only_declared_model_lifecycle_edges_are_legal() {
    assert!(
        ModelLifecycleTransition::new(
            1,
            ModelLifecycleState::Registered,
            ModelLifecycleState::Loading,
            time(1),
        )
        .is_ok()
    );
    assert_eq!(
        ModelLifecycleTransition::new(
            1,
            ModelLifecycleState::Registered,
            ModelLifecycleState::Ready,
            time(1),
        ),
        Err(ModelLifecycleError::IllegalTransition {
            from: ModelLifecycleState::Registered,
            to: ModelLifecycleState::Ready,
        })
    );
}

#[test]
fn deployment_receipt_binds_atomic_upgrade_to_exact_resource_evidence() {
    let first = ModelRevision::new(1).expect("first revision is non-zero");
    let second = ModelRevision::new(2).expect("second revision is non-zero");
    let execution_id = ExecutionId::from_u128(90);
    let requirement = ModelResourceRequirement::new(
        ResourceId::from_u128(91),
        ResourceGeneration::new(3).expect("generation is non-zero"),
        ResourceCapacity::new(1).expect("deployment unit is non-zero"),
    );
    let lease = resource_lease(
        requirement.resource_id(),
        requirement.generation(),
        execution_id,
        requirement.units(),
        time(10),
        time(20),
        time(10),
    );
    let evidence =
        ModelDeploymentLeaseEvidence::new(requirement, execution_id, time(10), time(20), lease)
            .expect("lease covers the deployment window");
    let before = ModelDeploymentSnapshot::new(Some(first), None).expect("distinct slots");
    let after = ModelDeploymentSnapshot::new(Some(second), Some(first)).expect("distinct slots");
    let receipt = ModelDeploymentReceipt::new(
        crate::CorrelationId::new(7).expect("correlation is non-zero"),
        execution_id,
        crate::ModelId::from_u128(1),
        ModelDeploymentAction::Upgrade {
            from: first,
            target: second,
        },
        before,
        after,
        time(10),
        time(20),
        Some(evidence),
        ModelDeploymentOutcome::Committed,
    )
    .expect("upgrade receipt is coherent");

    assert_eq!(receipt.before(), before);
    assert_eq!(receipt.after(), after);
    assert_eq!(receipt.lease(), Some(evidence));
    assert_eq!(receipt.outcome(), ModelDeploymentOutcome::Committed);
}

#[test]
fn deployment_receipt_rejects_unproven_or_mutating_failure() {
    let first = ModelRevision::new(1).expect("first revision is non-zero");
    let second = ModelRevision::new(2).expect("second revision is non-zero");
    let before = ModelDeploymentSnapshot::new(Some(first), None).expect("distinct slots");
    let after = ModelDeploymentSnapshot::new(Some(second), Some(first)).expect("distinct slots");
    let args = (
        crate::CorrelationId::new(7).expect("correlation is non-zero"),
        ExecutionId::from_u128(90),
        crate::ModelId::from_u128(1),
        ModelDeploymentAction::Upgrade {
            from: first,
            target: second,
        },
    );

    assert_eq!(
        ModelDeploymentReceipt::new(
            args.0,
            args.1,
            args.2,
            args.3,
            before,
            after,
            time(10),
            time(20),
            None,
            ModelDeploymentOutcome::Committed,
        ),
        Err(ModelDeploymentReceiptError::MissingLease)
    );
    assert_eq!(
        ModelDeploymentReceipt::new(
            args.0,
            args.1,
            args.2,
            args.3,
            before,
            after,
            time(10),
            time(20),
            None,
            ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::ResourceUnavailable,),
        ),
        Err(ModelDeploymentReceiptError::RejectedStateChanged)
    );
}

#[test]
fn deployment_rejection_requires_lease_only_after_resource_admission() {
    let revision = ModelRevision::new(1).expect("revision is non-zero");
    let execution_id = ExecutionId::from_u128(90);
    let correlation_id = crate::CorrelationId::new(7).expect("correlation is non-zero");
    let model_id = crate::ModelId::from_u128(1);
    let action = ModelDeploymentAction::InitialLoad { target: revision };
    let snapshot = ModelDeploymentSnapshot::default();
    let requirement = ModelResourceRequirement::new(
        ResourceId::from_u128(91),
        ResourceGeneration::new(3).expect("generation is non-zero"),
        ResourceCapacity::new(1).expect("deployment unit is non-zero"),
    );
    let evidence = ModelDeploymentLeaseEvidence::new(
        requirement,
        execution_id,
        time(10),
        time(20),
        resource_lease(
            requirement.resource_id(),
            requirement.generation(),
            execution_id,
            requirement.units(),
            time(10),
            time(20),
            time(10),
        ),
    )
    .expect("lease covers deployment attempt");

    assert_eq!(
        ModelDeploymentReceipt::new(
            correlation_id,
            execution_id,
            model_id,
            action,
            snapshot,
            snapshot,
            time(10),
            time(20),
            None,
            ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateBackend(
                crate::ModelBackendFailureCode::ArtifactLoad,
            )),
        ),
        Err(ModelDeploymentReceiptError::MissingLease)
    );
    assert_eq!(
        ModelDeploymentReceipt::new(
            correlation_id,
            execution_id,
            model_id,
            action,
            snapshot,
            snapshot,
            time(10),
            time(20),
            Some(evidence),
            ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::ResourceUnavailable),
        ),
        Err(ModelDeploymentReceiptError::UnexpectedLease)
    );
}

#[test]
fn test_model_health_is_eligible_only_while_healthy_and_fresh() {
    let health = ModelHealth::new(
        1,
        HealthStatus::Healthy,
        StateSourceId::from_u128(8),
        StateVersion::new(1),
        time(10),
        time(20),
    )
    .expect("fixture health is coherent");

    assert_eq!(health.is_eligible_at(time(19)), Ok(true));
    assert_eq!(health.is_eligible_at(time(20)), Ok(false));
}

#[test]
fn model_eligibility_accepts_health_covering_observed_readiness_not_future_or_expired_health() {
    let model = descriptor();
    let ready = ModelLifecycleTransition::new(
        1,
        ModelLifecycleState::Validating,
        ModelLifecycleState::Ready,
        time(10),
    )
    .expect("valid ready transition");
    let validation = crate::ModelValidationEvidence::new(model.artifact_digest(), 64, 16, 1, true);
    for (generation, observed, until, accepted) in [
        (1, time(8), time(20), true),
        (1, time(10), time(20), true),
        (1, time(11), time(20), false),
        (1, time(8), time(10), false),
        (2, time(8), time(20), false),
        (1, other_time(8), other_time(20), false),
    ] {
        let health = ModelHealth::new(
            generation,
            HealthStatus::Healthy,
            StateSourceId::from_u128(8),
            StateVersion::new(1),
            observed,
            until,
        )
        .expect("internally coherent health");
        let result = crate::ModelEligibilityEvidence::new(model, ready, validation, health);
        assert_eq!(result.is_ok(), accepted);
        if let Ok(evidence) = result {
            assert_eq!(evidence.health().observed_at(), observed);
            assert_eq!(evidence.ready_transition().occurred_at(), time(10));
        }
    }
}

#[test]
fn observed_deployment_attempt_retains_overrun_but_never_authorizes_late_commit() {
    let requirement = ModelResourceRequirement::new(
        ResourceId::from_u128(91),
        ResourceGeneration::new(3).expect("generation"),
        ResourceCapacity::new(1).expect("units"),
    );
    let owner = ExecutionId::from_u128(90);
    let lease = resource_lease(
        requirement.resource_id(),
        requirement.generation(),
        owner,
        requirement.units(),
        time(10),
        time(20),
        time(10),
    );
    assert!(
        ModelDeploymentLeaseEvidence::new(requirement, owner, time(10), time(30), lease).is_err()
    );
    let evidence =
        ModelDeploymentLeaseEvidence::new_attempt(requirement, owner, time(10), time(30), lease)
            .expect("admitted operation may fail after lease expiry");
    assert_eq!(evidence.completed_at(), time(30));
    assert_eq!(evidence.lease().valid_until(), time(20));
    let empty = ModelDeploymentSnapshot::default();
    let revision = ModelRevision::new(1).expect("revision");
    let selected = ModelDeploymentSnapshot::new(Some(revision), None).expect("selection");
    let build = |after, outcome| {
        ModelDeploymentReceipt::new(
            crate::CorrelationId::new(7).expect("correlation"),
            owner,
            crate::ModelId::from_u128(1),
            ModelDeploymentAction::InitialLoad { target: revision },
            empty,
            after,
            time(10),
            time(30),
            Some(evidence),
            outcome,
        )
    };
    assert!(
        build(
            empty,
            ModelDeploymentOutcome::Rejected(
                ModelDeploymentFailureReason::OperationDeadlineExceeded
            )
        )
        .is_ok()
    );
    assert_eq!(
        build(selected, ModelDeploymentOutcome::Committed),
        Err(ModelDeploymentReceiptError::LeaseEvidenceMismatch)
    );
    assert_eq!(
        build(
            selected,
            ModelDeploymentOutcome::Rejected(
                ModelDeploymentFailureReason::OperationDeadlineExceeded
            )
        ),
        Err(ModelDeploymentReceiptError::RejectedStateChanged)
    );
    assert!(
        ModelDeploymentLeaseEvidence::new_attempt(
            requirement,
            owner,
            time(10),
            other_time(30),
            lease
        )
        .is_err()
    );
    assert!(
        ModelDeploymentLeaseEvidence::new_attempt(
            requirement,
            ExecutionId::from_u128(99),
            time(10),
            time(30),
            lease
        )
        .is_err()
    );
    assert!(
        ModelDeploymentLeaseEvidence::new_attempt(requirement, owner, time(20), time(30), lease)
            .is_err()
    );
}

#[test]
fn deployment_deadline_rejection_needs_exact_admission_and_reached_deadline() {
    let requirement = ModelResourceRequirement::new(
        ResourceId::from_u128(91),
        ResourceGeneration::new(3).expect("generation"),
        ResourceCapacity::new(1).expect("units"),
    );
    let owner = ExecutionId::from_u128(90);
    let lease = resource_lease(
        requirement.resource_id(),
        requirement.generation(),
        owner,
        requirement.units(),
        time(10),
        time(20),
        time(10),
    );
    for completed in [19, 20, 21] {
        let evidence = ModelDeploymentLeaseEvidence::new_attempt(
            requirement,
            owner,
            time(10),
            time(completed),
            lease,
        )
        .expect("admitted attempt");
        for admitted in [false, true] {
            let result = ModelDeploymentReceipt::new(
                crate::CorrelationId::new(7).expect("correlation"),
                owner,
                crate::ModelId::from_u128(1),
                ModelDeploymentAction::InitialLoad {
                    target: ModelRevision::new(1).expect("revision"),
                },
                ModelDeploymentSnapshot::default(),
                ModelDeploymentSnapshot::default(),
                time(10),
                time(completed),
                admitted.then_some(evidence),
                ModelDeploymentOutcome::Rejected(
                    ModelDeploymentFailureReason::OperationDeadlineExceeded,
                ),
            );
            assert_eq!(result.is_ok(), admitted && completed >= 20);
        }
    }
}
