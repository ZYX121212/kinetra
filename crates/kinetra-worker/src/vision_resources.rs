//! One finite model-task reservation owner, separate from submitted inference leases.
//! These task-local budgets are declaration admission, not process RSS enforcement.
use super::BootstrapError;
use kinetra_core::{
    ExecutionId, ModelResourceLeaseSet, ModelResourceRequirement, ModelRuntimeRequirements,
    ResourceCapacity, ResourceDescriptor, ResourceGeneration, ResourceId, ResourceKind,
    ResourceOwnerId, ResourceShareMode, Timestamp,
};
use kinetra_runtime::ResourceRegistry;
use std::time::Duration;

// Independent application ceilings. Never derive capacity from model demand.
const MODEL_MEMORY_BYTES: u64 = 32 * 1024 * 1024;
const OWNED_STORAGE_BYTES: u64 = 1024 * 1024;
const TOTAL_MEMORY_BYTES: u64 = MODEL_MEMORY_BYTES + OWNED_STORAGE_BYTES;
const CPU: ResourceId = ResourceId::from_u128(0xfb01);
const MEMORY: ResourceId = ResourceId::from_u128(0xfb02);
const EXECUTION: ExecutionId = ExecutionId::from_u128(0xfb00);

/// Owns task-local reservation metadata for the complete native/storage lifetime.
/// Production creates one visual task; this is not a process-wide model scheduler.
pub(super) struct ResidencyOwner {
    registry: ResourceRegistry<2>,
    leases: ModelResourceLeaseSet,
}
impl ResidencyOwner {
    pub(super) fn validate(requirements: ModelRuntimeRequirements) -> Result<(), BootstrapError> {
        if requirements.cpu_threads().get() != 1
            || requirements.maximum_memory_bytes() > MODEL_MEMORY_BYTES
        {
            return Err(BootstrapError::ResidencyBudget {
                declared_threads: requirements.cpu_threads().get(),
                declared_memory_bytes: requirements.maximum_memory_bytes(),
            });
        }
        Ok(())
    }

    pub(super) fn acquire(
        requirements: ModelRuntimeRequirements,
        at: Timestamp,
    ) -> Result<Self, BootstrapError> {
        Self::validate(requirements)?;
        let generation = ResourceGeneration::new(1).expect("fixed residency generation");
        let owner = ResourceOwnerId::from_u128(0xfb03);
        let mut registry = ResourceRegistry::<2>::new().map_err(BootstrapError::contract)?;
        for (id, kind, units) in [
            (CPU, ResourceKind::Compute, 1),
            (MEMORY, ResourceKind::Memory, TOTAL_MEMORY_BYTES),
        ] {
            registry
                .register(ResourceDescriptor::new(
                    id,
                    owner,
                    kind,
                    ResourceCapacity::new(units).expect("fixed positive capacity"),
                    generation,
                    ResourceShareMode::Exclusive,
                ))
                .map_err(BootstrapError::contract)?;
        }
        // Full application allowance is reserved, including finite backend reader/scratch storage.
        // The original submitted descriptor and inference claims remain unchanged.
        let reservation = ModelRuntimeRequirements::new(
            requirements.cpu_threads(),
            TOTAL_MEMORY_BYTES,
            requirements.execution_target_id(),
        )
        .map_err(BootstrapError::contract)?
        .with_cpu_resource(ModelResourceRequirement::new(
            CPU,
            generation,
            ResourceCapacity::new(1).expect("CPU allowance"),
        ))
        .map_err(BootstrapError::contract)?
        .with_memory_resource(ModelResourceRequirement::new(
            MEMORY,
            generation,
            ResourceCapacity::new(TOTAL_MEMORY_BYTES).expect("memory allowance"),
        ))
        .map_err(BootstrapError::contract)?;
        let until = at
            .checked_add(Duration::from_secs(60))
            .map_err(BootstrapError::contract)?;
        let leases = registry
            .acquire_model_resources(reservation, EXECUTION, 1, at, until, at)
            .map_err(BootstrapError::contract)?;
        registry
            .retain_model_resources(&leases, EXECUTION, at)
            .map_err(BootstrapError::contract)?;
        Ok(Self { registry, leases })
    }

    /// Fresh authorization is checked before new work, never renewed by inference.
    pub(super) fn authorize(&self, at: Timestamp) -> Result<(), BootstrapError> {
        for lease in [self.leases.cpu(), self.leases.memory()]
            .into_iter()
            .flatten()
        {
            if self.registry.active_lease(lease.resource_id()) != Some(lease)
                || !lease.is_live_at(at).map_err(BootstrapError::contract)?
            {
                return Err(BootstrapError::ResidencyExpired);
            }
        }
        Ok(())
    }

    /// Caller has unloaded and dropped the native backend and its reader storage.
    pub(super) fn release(mut self) -> Result<(), BootstrapError> {
        self.registry
            .release_model_resources(&self.leases, EXECUTION)
            .map_err(BootstrapError::contract)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_core::{ClockDomain, ModelExecutionTargetId};
    use std::num::NonZeroU16;
    fn requirements(bytes: u64) -> ModelRuntimeRequirements {
        ModelRuntimeRequirements::new(
            NonZeroU16::new(1).expect("CPU"),
            bytes,
            ModelExecutionTargetId::from_u128(1),
        )
        .expect("positive declaration")
    }
    fn time(n: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::simulation(81).expect("clock"), n)
    }
    #[test]
    fn visual_residency_budget_is_independent_of_requested_memory() {
        assert!(ResidencyOwner::validate(requirements(MODEL_MEMORY_BYTES)).is_ok());
        assert!(matches!(
            ResidencyOwner::acquire(requirements(MODEL_MEMORY_BYTES + 1), time(1)),
            Err(BootstrapError::ResidencyBudget { .. })
        ));
        let owner = ResidencyOwner::acquire(requirements(1), time(1)).expect("small demand");
        assert_eq!(
            owner.leases.cpu().expect("actual CPU grant").units().get(),
            1
        );
        assert_eq!(
            owner
                .leases
                .memory()
                .expect("actual memory grant")
                .units()
                .get(),
            TOTAL_MEMORY_BYTES
        );
        owner
            .release()
            .expect("no native or storage entered in this metadata test");
    }
    #[test]
    fn visual_residency_authorization_expiry_does_not_reclaim_occupied_slots() {
        let mut owner = ResidencyOwner::acquire(requirements(16 * 1024 * 1024), time(1))
            .expect("independent admission");
        let leases = owner.leases;
        let deadline = leases.memory().expect("memory").valid_until();
        assert!(owner.authorize(time(2)).is_ok());
        assert!(matches!(
            owner.authorize(deadline),
            Err(BootstrapError::ResidencyExpired)
        ));
        for lease in [leases.cpu(), leases.memory()].into_iter().flatten() {
            assert!(
                !owner
                    .registry
                    .expire(lease.resource_id(), deadline)
                    .expect("retained")
            );
            assert_eq!(
                owner.registry.active_lease(lease.resource_id()),
                Some(lease)
            );
        }
        owner.release().expect("explicit retirement can be late");
    }
}
