//! Deterministic, fixed-capacity resource admission.
//!
//! The registry owns only reservation metadata.  It never exposes a device
//! handle and never waits for another task to release a resource.

use std::{error::Error, fmt};

use kinetra_core::{
    ExecutionId, ModelResourceLeaseSet, ModelResourceRequirement, ModelRuntimeRequirements,
    ResourceDescriptor, ResourceGeneration, ResourceId, ResourceKind, ResourceLease,
    ResourceRequest, ResourceRequestError, ResourceShareMode, Timestamp,
};

/// Failure to construct or mutate a bounded resource registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceRegistryError {
    /// A zero-capacity registry cannot admit resources.
    ZeroCapacity,
    /// The resource identity is already registered.
    Duplicate(ResourceId),
    /// No descriptor slot remains.
    CapacityExhausted,
    /// The resource is not registered.
    Unknown(ResourceId),
    /// Request generation does not match the registered resource.
    GenerationMismatch {
        /// Resource whose generation was checked.
        resource_id: ResourceId,
        /// Generation currently registered.
        expected: ResourceGeneration,
        /// Generation carried by the request.
        actual: ResourceGeneration,
    },
    /// The requested units exceed the descriptor capacity.
    UnitsExceedCapacity {
        /// Resource whose capacity was exceeded.
        resource_id: ResourceId,
        /// Number of requested units.
        requested: u64,
        /// Registered capacity.
        capacity: u64,
    },
    /// The resource is currently held by another execution.
    Busy {
        /// Resource that cannot be admitted.
        resource_id: ResourceId,
        /// Execution currently holding the resource.
        holder: ExecutionId,
    },
    /// A lease is not owned by the supplied execution.
    LeaseOwnerMismatch {
        /// Resource whose lease was checked.
        resource_id: ResourceId,
        /// Execution recorded in the lease.
        expected: ExecutionId,
        /// Execution supplied to release.
        actual: ExecutionId,
    },
    /// The lease no longer exists or has expired.
    LeaseUnavailable(ResourceId),
    /// A timestamp cannot be compared with the lease clock.
    InvalidTime(kinetra_core::TimeError),
    /// The grant instant is outside the request's half-open validity window.
    RequestNotLive,
    /// A model requirement named a resource with an incompatible semantic kind.
    KindMismatch {
        /// Resource whose kind was checked.
        resource_id: ResourceId,
        /// Kind required by the model-resource role.
        expected: ResourceKind,
        /// Kind declared by the registered descriptor.
        actual: ResourceKind,
    },
    /// A lifecycle coordinator resource was not registered as exclusive.
    ShareModeMismatch {
        /// Resource whose sharing policy was checked.
        resource_id: ResourceId,
        /// Sharing policy required by the operation.
        expected: ResourceShareMode,
        /// Sharing policy declared by the registered descriptor.
        actual: ResourceShareMode,
    },
    /// The requested model-resource window was invalid.
    InvalidRequest(ResourceRequestError),
    /// An atomic admission bundle contained no requests.
    EmptyBundle,
    /// One resource appeared more than once in an atomic bundle.
    DuplicateBundleResource(ResourceId),
    /// One request contradicted the common atomic-bundle contract.
    BundleMismatch {
        /// Resource whose request contradicted the first request.
        resource_id: ResourceId,
        /// Exact common field that differed.
        field: ResourceBundleField,
    },
    /// An already validated atomic operation could not be rolled back.
    AtomicRollbackFailed(ResourceId),
}

/// Common request field that made an atomic resource bundle incoherent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResourceBundleField {
    /// Requests belonged to different executions.
    Execution,
    /// Requests did not share one admission instant.
    RequestedAt,
    /// Requests did not share one exclusive expiry.
    ValidUntil,
    /// Requests did not share one arbitration priority.
    Priority,
}

impl fmt::Display for ResourceRegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroCapacity => f.write_str("resource registry capacity must be non-zero"),
            Self::Duplicate(id) => write!(f, "resource {id} is already registered"),
            Self::CapacityExhausted => f.write_str("resource registry is full"),
            Self::Unknown(id) => write!(f, "resource {id} is unknown"),
            Self::GenerationMismatch {
                resource_id,
                expected,
                actual,
            } => write!(
                f,
                "resource {resource_id} generation mismatch: expected {}, got {}",
                expected.get(),
                actual.get()
            ),
            Self::UnitsExceedCapacity {
                resource_id,
                requested,
                capacity,
            } => write!(
                f,
                "resource {resource_id} requested {requested} units, capacity is {capacity}"
            ),
            Self::Busy {
                resource_id,
                holder,
            } => write!(f, "resource {resource_id} is held by {holder}"),
            Self::LeaseOwnerMismatch {
                resource_id,
                expected,
                actual,
            } => write!(
                f,
                "resource {resource_id} lease belongs to {expected}, not {actual}"
            ),
            Self::LeaseUnavailable(id) => write!(f, "resource {id} lease is unavailable"),
            Self::InvalidTime(error) => write!(f, "invalid resource time: {error}"),
            Self::RequestNotLive => f.write_str("resource request is not live at grant time"),
            Self::KindMismatch {
                resource_id,
                expected,
                actual,
            } => write!(
                f,
                "resource {resource_id} has kind {actual:?}, expected {expected:?}"
            ),
            Self::ShareModeMismatch {
                resource_id,
                expected,
                actual,
            } => write!(
                f,
                "resource {resource_id} has sharing mode {actual:?}, expected {expected:?}"
            ),
            Self::InvalidRequest(error) => write!(f, "invalid model resource request: {error}"),
            Self::EmptyBundle => f.write_str("resource admission bundle must not be empty"),
            Self::DuplicateBundleResource(resource_id) => {
                write!(f, "resource {resource_id} appears twice in one bundle")
            }
            Self::BundleMismatch { resource_id, field } => write!(
                f,
                "resource {resource_id} has mismatched bundle field {field:?}"
            ),
            Self::AtomicRollbackFailed(resource_id) => write!(
                f,
                "atomic resource rollback lost committed lease {resource_id}"
            ),
        }
    }
}
impl Error for ResourceRegistryError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidTime(error) => Some(error),
            Self::InvalidRequest(error) => Some(error),
            Self::ZeroCapacity
            | Self::Duplicate(_)
            | Self::CapacityExhausted
            | Self::Unknown(_)
            | Self::GenerationMismatch { .. }
            | Self::UnitsExceedCapacity { .. }
            | Self::Busy { .. }
            | Self::LeaseOwnerMismatch { .. }
            | Self::LeaseUnavailable(_)
            | Self::RequestNotLive
            | Self::KindMismatch { .. }
            | Self::ShareModeMismatch { .. }
            | Self::EmptyBundle
            | Self::DuplicateBundleResource(_)
            | Self::BundleMismatch { .. }
            | Self::AtomicRollbackFailed(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LeaseRetention {
    Expiring,
    UntilOwnerRelease,
}

#[derive(Debug)]
struct ResourceSlot<const LEASE_CAPACITY: usize> {
    descriptor: ResourceDescriptor,
    leases: Box<[Option<ResourceLease>]>,
    // A held slot counts against capacity even after its authorization expires.
    retention: Box<[LeaseRetention]>,
}

/// Fixed-capacity deterministic resource registry.
#[derive(Debug)]
pub struct ResourceRegistry<const CAPACITY: usize> {
    slots: Box<[Option<ResourceSlot<CAPACITY>>]>,
}

impl<const CAPACITY: usize> ResourceRegistry<CAPACITY> {
    /// Creates an empty registry with all storage allocated up front.
    ///
    /// # Errors
    ///
    /// Returns [`ResourceRegistryError::ZeroCapacity`] when the const capacity
    /// is zero.
    pub fn new() -> Result<Self, ResourceRegistryError> {
        if CAPACITY == 0 {
            return Err(ResourceRegistryError::ZeroCapacity);
        }
        Ok(Self {
            slots: (0..CAPACITY).map(|_| None).collect(),
        })
    }

    /// Registers one immutable resource descriptor.
    ///
    /// # Errors
    ///
    /// Returns a typed duplicate or capacity error without partial mutation.
    pub fn register(
        &mut self,
        descriptor: ResourceDescriptor,
    ) -> Result<(), ResourceRegistryError> {
        if self
            .slots
            .iter()
            .flatten()
            .any(|slot| slot.descriptor.id() == descriptor.id())
        {
            return Err(ResourceRegistryError::Duplicate(descriptor.id()));
        }
        let slot = self
            .slots
            .iter_mut()
            .find(|slot| slot.is_none())
            .ok_or(ResourceRegistryError::CapacityExhausted)?;
        *slot = Some(ResourceSlot {
            descriptor,
            leases: (0..CAPACITY).map(|_| None).collect(),
            retention: (0..CAPACITY).map(|_| LeaseRetention::Expiring).collect(),
        });
        Ok(())
    }

    /// Returns a descriptor without exposing mutable registry state.
    #[must_use]
    pub fn descriptor(&self, resource_id: ResourceId) -> Option<ResourceDescriptor> {
        self.slots
            .iter()
            .flatten()
            .find(|slot| slot.descriptor.id() == resource_id)
            .map(|slot| slot.descriptor)
    }

    /// Attempts immediate admission.  There is no implicit queue or wait.
    ///
    /// # Errors
    ///
    /// Returns a typed unknown, generation, capacity, conflict, or time error.
    pub fn acquire(
        &mut self,
        request: ResourceRequest,
        granted_at: Timestamp,
    ) -> Result<ResourceLease, ResourceRegistryError> {
        self.validate_acquire(request, granted_at)?;
        self.commit_acquire(request, granted_at)
    }

    /// Atomically admits a fixed set of resources for one execution window.
    ///
    /// Every request must share execution, request time, exclusive expiry, and
    /// priority, and each resource may appear only once. The registry validates
    /// the complete set before committing any new lease. There is no wait,
    /// retry, allocation, or implicit queue.
    ///
    /// # Errors
    ///
    /// Returns a typed bundle or ordinary admission error without retaining a
    /// partial grant. Expired pre-existing leases may still be cleaned while
    /// the bundle is evaluated.
    pub fn acquire_bundle<const N: usize>(
        &mut self,
        requests: [ResourceRequest; N],
        granted_at: Timestamp,
    ) -> Result<[ResourceLease; N], ResourceRegistryError> {
        let first = requests
            .first()
            .copied()
            .ok_or(ResourceRegistryError::EmptyBundle)?;
        Self::validate_bundle_shape(&requests, first)?;
        for request in requests {
            self.validate_acquire(request, granted_at)?;
        }

        let placeholder = ResourceLease::from_request(first, granted_at);
        let mut leases = [placeholder; N];
        let mut committed = 0_usize;
        for (index, request) in requests.into_iter().enumerate() {
            match self.commit_acquire(request, granted_at) {
                Ok(lease) => {
                    leases[index] = lease;
                    committed = committed.saturating_add(1);
                }
                Err(error) => {
                    self.rollback_committed(&leases[..committed])?;
                    return Err(error);
                }
            }
        }
        Ok(leases)
    }

    /// Atomically admits every finite resource declared by a model.
    ///
    /// CPU requirements must name `Compute` resources, memory requirements
    /// must name `Memory` resources, and execution-slot requirements must name
    /// `Compute` resources. All configured roles are admitted as one fixed
    /// bundle for the same execution and half-open inference window. The
    /// method neither allocates, queues, retries, nor waits.
    ///
    /// # Errors
    ///
    /// Returns a typed descriptor, request, or admission error without
    /// retaining a partial model-resource grant.
    #[allow(clippy::too_many_arguments)]
    pub fn acquire_model_resources(
        &mut self,
        requirements: ModelRuntimeRequirements,
        execution_id: ExecutionId,
        priority: u8,
        requested_at: Timestamp,
        valid_until: Timestamp,
        granted_at: Timestamp,
    ) -> Result<ModelResourceLeaseSet, ResourceRegistryError> {
        let cpu = self.model_request(
            requirements.cpu_resource(),
            ResourceKind::Compute,
            execution_id,
            priority,
            requested_at,
            valid_until,
        )?;
        let memory = self.model_request(
            requirements.memory_resource(),
            ResourceKind::Memory,
            execution_id,
            priority,
            requested_at,
            valid_until,
        )?;
        let execution = self.model_request(
            requirements.execution_resource(),
            ResourceKind::Compute,
            execution_id,
            priority,
            requested_at,
            valid_until,
        )?;

        match (cpu, memory, execution) {
            (None, None, None) => Ok(ModelResourceLeaseSet::default()),
            (Some(cpu), None, None) => {
                let [cpu] = self.acquire_bundle([cpu], granted_at)?;
                Ok(ModelResourceLeaseSet::new(Some(cpu), None, None))
            }
            (None, Some(memory), None) => {
                let [memory] = self.acquire_bundle([memory], granted_at)?;
                Ok(ModelResourceLeaseSet::new(None, Some(memory), None))
            }
            (None, None, Some(execution)) => {
                let [execution] = self.acquire_bundle([execution], granted_at)?;
                Ok(ModelResourceLeaseSet::execution_only(execution))
            }
            (Some(cpu), Some(memory), None) => {
                let [cpu, memory] = self.acquire_bundle([cpu, memory], granted_at)?;
                Ok(ModelResourceLeaseSet::new(Some(cpu), Some(memory), None))
            }
            (Some(cpu), None, Some(execution)) => {
                let [cpu, execution] = self.acquire_bundle([cpu, execution], granted_at)?;
                Ok(ModelResourceLeaseSet::new(Some(cpu), None, Some(execution)))
            }
            (None, Some(memory), Some(execution)) => {
                let [memory, execution] = self.acquire_bundle([memory, execution], granted_at)?;
                Ok(ModelResourceLeaseSet::new(
                    None,
                    Some(memory),
                    Some(execution),
                ))
            }
            (Some(cpu), Some(memory), Some(execution)) => {
                let [cpu, memory, execution] =
                    self.acquire_bundle([cpu, memory, execution], granted_at)?;
                Ok(ModelResourceLeaseSet::new(
                    Some(cpu),
                    Some(memory),
                    Some(execution),
                ))
            }
        }
    }

    /// Immediately acquires one exclusive model-deployment coordinator slot.
    ///
    /// The requirement must name a registered `Compute` resource. The lease
    /// serializes lifecycle mutations such as load, upgrade, rollback, and
    /// unload; it grants no model backend or actuator handle. Its capacity is
    /// retained until explicit owner release, even after the operation deadline.
    /// Expiry never proves that a synchronous native operation has returned.
    ///
    /// # Errors
    ///
    /// Returns a typed kind, request-window, generation, capacity, conflict,
    /// or time error without waiting or queueing.
    #[allow(clippy::too_many_arguments)]
    pub fn acquire_model_deployment_resource(
        &mut self,
        requirement: ModelResourceRequirement,
        execution_id: ExecutionId,
        priority: u8,
        requested_at: Timestamp,
        valid_until: Timestamp,
        granted_at: Timestamp,
    ) -> Result<ResourceLease, ResourceRegistryError> {
        let descriptor = self
            .descriptor(requirement.resource_id())
            .ok_or(ResourceRegistryError::Unknown(requirement.resource_id()))?;
        if descriptor.share_mode() != ResourceShareMode::Exclusive {
            return Err(ResourceRegistryError::ShareModeMismatch {
                resource_id: descriptor.id(),
                expected: ResourceShareMode::Exclusive,
                actual: descriptor.share_mode(),
            });
        }
        let request = self.required_model_request(
            requirement,
            ResourceKind::Compute,
            execution_id,
            priority,
            requested_at,
            valid_until,
        )?;
        let lease = self.acquire(request, granted_at)?;
        self.retain_model_resources(
            &ModelResourceLeaseSet::execution_only(lease),
            execution_id,
            granted_at,
        )?;
        Ok(lease)
    }

    /// Retains an admitted model bundle until its owner explicitly releases it.
    ///
    /// Call before starting non-preemptible work, while every exact original
    /// lease is live. Expiry still revokes authorization: original times are
    /// unchanged, and this does not make a late result eligible. It only prevents
    /// `expire` or another admission from reclaiming capacity while native work
    /// or resident storage may still exist. There is no timer-driven release.
    /// Owners must release only after the work/storage has actually retired;
    /// unconfirmed native cleanup requires containing-process teardown instead.
    /// This is reservation metadata, not an OS memory cap or native cancellation.
    /// All roles validate before any mutation; an empty bundle succeeds.
    ///
    /// # Errors
    /// Rejects wrong ownership, unknown/missing/substituted leases, expired
    /// authorization or incomparable clocks without partially retaining a bundle.
    pub fn retain_model_resources(
        &mut self,
        leases: &ModelResourceLeaseSet,
        owner: ExecutionId,
        at: Timestamp,
    ) -> Result<(), ResourceRegistryError> {
        let roles = [leases.cpu(), leases.memory(), leases.execution()];
        for (index, lease) in roles.iter().copied().enumerate() {
            let Some(lease) = lease else {
                continue;
            };
            if roles[..index]
                .iter()
                .flatten()
                .any(|prior| prior.resource_id() == lease.resource_id())
            {
                return Err(ResourceRegistryError::DuplicateBundleResource(
                    lease.resource_id(),
                ));
            }
            if lease.execution_id() != owner {
                return Err(ResourceRegistryError::LeaseOwnerMismatch {
                    resource_id: lease.resource_id(),
                    expected: lease.execution_id(),
                    actual: owner,
                });
            }
            if !self.contains_exact_lease(lease)? {
                return Err(ResourceRegistryError::LeaseUnavailable(lease.resource_id()));
            }
            if !lease.is_live_at(at).map_err(|error| match error {
                kinetra_core::ResourceLeaseError::InvalidCheckTime(time) => {
                    ResourceRegistryError::InvalidTime(time)
                }
            })? {
                return Err(ResourceRegistryError::RequestNotLive);
            }
        }
        for lease in roles.into_iter().flatten() {
            let slot = self.slot_mut(lease.resource_id())?;
            let index = slot
                .leases
                .iter()
                .position(|entry| *entry == Some(lease))
                .ok_or(ResourceRegistryError::LeaseUnavailable(lease.resource_id()))?;
            slot.retention[index] = LeaseRetention::UntilOwnerRelease;
        }
        Ok(())
    }

    /// Atomically releases every lease in a model-resource set.
    ///
    /// The complete set is validated before any lease is removed, preserving
    /// the same all-or-nothing ownership rule as [`Self::release_bundle`]. An
    /// empty set is already released and succeeds without mutation.
    ///
    /// # Errors
    ///
    /// Returns a typed ownership or lease-presence error without partial
    /// release.
    pub fn release_model_resources(
        &mut self,
        leases: &ModelResourceLeaseSet,
        owner: ExecutionId,
    ) -> Result<(), ResourceRegistryError> {
        match (leases.cpu(), leases.memory(), leases.execution()) {
            (None, None, None) => Ok(()),
            (Some(cpu), None, None) => self.release_bundle([cpu], owner),
            (None, Some(memory), None) => self.release_bundle([memory], owner),
            (None, None, Some(execution)) => self.release_bundle([execution], owner),
            (Some(cpu), Some(memory), None) => self.release_bundle([cpu, memory], owner),
            (Some(cpu), None, Some(execution)) => self.release_bundle([cpu, execution], owner),
            (None, Some(memory), Some(execution)) => {
                self.release_bundle([memory, execution], owner)
            }
            (Some(cpu), Some(memory), Some(execution)) => {
                self.release_bundle([cpu, memory, execution], owner)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn model_request(
        &self,
        requirement: Option<ModelResourceRequirement>,
        expected_kind: ResourceKind,
        execution_id: ExecutionId,
        priority: u8,
        requested_at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<Option<ResourceRequest>, ResourceRegistryError> {
        let Some(requirement) = requirement else {
            return Ok(None);
        };
        self.required_model_request(
            requirement,
            expected_kind,
            execution_id,
            priority,
            requested_at,
            valid_until,
        )
        .map(Some)
    }

    #[allow(clippy::too_many_arguments)]
    fn required_model_request(
        &self,
        requirement: ModelResourceRequirement,
        expected_kind: ResourceKind,
        execution_id: ExecutionId,
        priority: u8,
        requested_at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<ResourceRequest, ResourceRegistryError> {
        let descriptor = self
            .descriptor(requirement.resource_id())
            .ok_or(ResourceRegistryError::Unknown(requirement.resource_id()))?;
        if descriptor.kind() != expected_kind {
            return Err(ResourceRegistryError::KindMismatch {
                resource_id: descriptor.id(),
                expected: expected_kind,
                actual: descriptor.kind(),
            });
        }
        ResourceRequest::new(
            requirement.resource_id(),
            requirement.generation(),
            execution_id,
            requirement.units(),
            priority,
            requested_at,
            valid_until,
        )
        .map_err(ResourceRegistryError::InvalidRequest)
    }

    fn validate_acquire(
        &mut self,
        request: ResourceRequest,
        granted_at: Timestamp,
    ) -> Result<(), ResourceRegistryError> {
        granted_at
            .checked_duration_since(request.requested_at())
            .map_err(ResourceRegistryError::InvalidTime)?;
        if granted_at.as_nanos() >= request.valid_until().as_nanos() {
            return Err(ResourceRegistryError::RequestNotLive);
        }
        let slot = self.slot_mut(request.resource_id())?;
        let descriptor = slot.descriptor;
        for (index, lease) in slot.leases.iter_mut().enumerate() {
            if let Some(retained) = lease {
                if !retained
                    .is_live_at(granted_at)
                    .map_err(|error| match error {
                        kinetra_core::ResourceLeaseError::InvalidCheckTime(time) => {
                            ResourceRegistryError::InvalidTime(time)
                        }
                    })?
                    && slot.retention[index] == LeaseRetention::Expiring
                {
                    *lease = None;
                }
            }
        }
        if descriptor.generation() != request.generation() {
            return Err(ResourceRegistryError::GenerationMismatch {
                resource_id: descriptor.id(),
                expected: descriptor.generation(),
                actual: request.generation(),
            });
        }
        if request.units().get() > descriptor.capacity().get() {
            return Err(ResourceRegistryError::UnitsExceedCapacity {
                resource_id: descriptor.id(),
                requested: request.units().get(),
                capacity: descriptor.capacity().get(),
            });
        }
        if let Some(lease) = slot.leases.iter().flatten().next().copied() {
            if matches!(descriptor.share_mode(), ResourceShareMode::Exclusive) {
                return Err(ResourceRegistryError::Busy {
                    resource_id: descriptor.id(),
                    holder: lease.execution_id(),
                });
            }
        }
        let used_units = slot
            .leases
            .iter()
            .flatten()
            .map(|lease| lease.units().get())
            .sum::<u64>();
        if used_units.saturating_add(request.units().get()) > descriptor.capacity().get() {
            let holder = slot
                .leases
                .iter()
                .flatten()
                .next()
                .map_or(request.execution_id(), |lease| lease.execution_id());
            return Err(ResourceRegistryError::Busy {
                resource_id: descriptor.id(),
                holder,
            });
        }
        if slot.leases.iter().all(Option::is_some) {
            return Err(ResourceRegistryError::Busy {
                resource_id: descriptor.id(),
                holder: request.execution_id(),
            });
        }
        Ok(())
    }

    fn commit_acquire(
        &mut self,
        request: ResourceRequest,
        granted_at: Timestamp,
    ) -> Result<ResourceLease, ResourceRegistryError> {
        let slot = self.slot_mut(request.resource_id())?;
        let lease = ResourceLease::from_request(request, granted_at);
        let target = slot.leases.iter_mut().find(|entry| entry.is_none()).ok_or(
            ResourceRegistryError::Busy {
                resource_id: request.resource_id(),
                holder: request.execution_id(),
            },
        )?;
        *target = Some(lease);
        Ok(lease)
    }

    /// Releases a lease only when its execution owner matches.
    ///
    /// # Errors
    ///
    /// Returns a typed ownership or unavailable-lease error without releasing
    /// another execution's reservation.
    pub fn release(
        &mut self,
        lease: ResourceLease,
        owner: ExecutionId,
    ) -> Result<(), ResourceRegistryError> {
        let slot = self.slot_mut(lease.resource_id())?;
        let index = slot
            .leases
            .iter()
            .position(|entry| *entry == Some(lease))
            .ok_or(ResourceRegistryError::LeaseUnavailable(lease.resource_id()))?;
        if owner != lease.execution_id() {
            return Err(ResourceRegistryError::LeaseOwnerMismatch {
                resource_id: lease.resource_id(),
                expected: lease.execution_id(),
                actual: owner,
            });
        }
        slot.leases[index] = None;
        slot.retention[index] = LeaseRetention::Expiring;
        Ok(())
    }

    /// Atomically releases a fixed lease set owned by one execution.
    ///
    /// The full set is validated before any lease is removed. A wrong owner,
    /// duplicate resource, missing lease, or unknown resource therefore cannot
    /// partially release another execution's reservation.
    ///
    /// # Errors
    ///
    /// Returns a typed validation error without partial release.
    pub fn release_bundle<const N: usize>(
        &mut self,
        leases: [ResourceLease; N],
        owner: ExecutionId,
    ) -> Result<(), ResourceRegistryError> {
        let first = leases
            .first()
            .copied()
            .ok_or(ResourceRegistryError::EmptyBundle)?;
        for (index, lease) in leases.iter().copied().enumerate() {
            if leases[..index]
                .iter()
                .any(|prior| prior.resource_id() == lease.resource_id())
            {
                return Err(ResourceRegistryError::DuplicateBundleResource(
                    lease.resource_id(),
                ));
            }
            if lease.execution_id() != first.execution_id() {
                return Err(ResourceRegistryError::BundleMismatch {
                    resource_id: lease.resource_id(),
                    field: ResourceBundleField::Execution,
                });
            }
            if owner != lease.execution_id() {
                return Err(ResourceRegistryError::LeaseOwnerMismatch {
                    resource_id: lease.resource_id(),
                    expected: lease.execution_id(),
                    actual: owner,
                });
            }
            if !self.contains_exact_lease(lease)? {
                return Err(ResourceRegistryError::LeaseUnavailable(lease.resource_id()));
            }
        }
        for lease in leases {
            if !self.remove_exact_lease(lease)? {
                return Err(ResourceRegistryError::AtomicRollbackFailed(
                    lease.resource_id(),
                ));
            }
        }
        Ok(())
    }

    /// Removes expired ordinary leases, but never explicitly retained capacity.
    ///
    /// A retained lease can be expired authorization and still occupy its slot.
    /// Only exact owner release retires that occupancy. Returns whether at least
    /// one ordinary lease was removed.
    ///
    /// # Errors
    ///
    /// Returns a typed unknown-resource or incomparable-time error.
    pub fn expire(
        &mut self,
        resource_id: ResourceId,
        at: Timestamp,
    ) -> Result<bool, ResourceRegistryError> {
        let slot = self.slot_mut(resource_id)?;
        let mut expired = false;
        for (index, lease) in slot.leases.iter_mut().enumerate() {
            if let Some(retained) = lease {
                if !retained.is_live_at(at).map_err(|error| match error {
                    kinetra_core::ResourceLeaseError::InvalidCheckTime(time) => {
                        ResourceRegistryError::InvalidTime(time)
                    }
                })? && slot.retention[index] == LeaseRetention::Expiring
                {
                    *lease = None;
                    expired = true;
                }
            }
        }
        Ok(expired)
    }

    /// Returns the active lease, if any, for diagnostics and replay evidence.
    #[must_use]
    pub fn active_lease(&self, resource_id: ResourceId) -> Option<ResourceLease> {
        self.slots
            .iter()
            .flatten()
            .find(|slot| slot.descriptor.id() == resource_id)
            .and_then(|slot| slot.leases.iter().flatten().next().copied())
    }

    /// Returns the number of registered descriptors.
    #[must_use]
    pub fn len(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    /// Returns whether no resources are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn slot_mut(
        &mut self,
        resource_id: ResourceId,
    ) -> Result<&mut ResourceSlot<CAPACITY>, ResourceRegistryError> {
        self.slots
            .iter_mut()
            .flatten()
            .find(|slot| slot.descriptor.id() == resource_id)
            .ok_or(ResourceRegistryError::Unknown(resource_id))
    }

    fn validate_bundle_shape<const N: usize>(
        requests: &[ResourceRequest; N],
        first: ResourceRequest,
    ) -> Result<(), ResourceRegistryError> {
        for (index, request) in requests.iter().copied().enumerate() {
            if requests[..index]
                .iter()
                .any(|prior| prior.resource_id() == request.resource_id())
            {
                return Err(ResourceRegistryError::DuplicateBundleResource(
                    request.resource_id(),
                ));
            }
            let field = if request.execution_id() != first.execution_id() {
                Some(ResourceBundleField::Execution)
            } else if request.requested_at() != first.requested_at() {
                Some(ResourceBundleField::RequestedAt)
            } else if request.valid_until() != first.valid_until() {
                Some(ResourceBundleField::ValidUntil)
            } else if request.priority() != first.priority() {
                Some(ResourceBundleField::Priority)
            } else {
                None
            };
            if let Some(field) = field {
                return Err(ResourceRegistryError::BundleMismatch {
                    resource_id: request.resource_id(),
                    field,
                });
            }
        }
        Ok(())
    }

    fn contains_exact_lease(&self, lease: ResourceLease) -> Result<bool, ResourceRegistryError> {
        let slot = self
            .slots
            .iter()
            .flatten()
            .find(|slot| slot.descriptor.id() == lease.resource_id())
            .ok_or(ResourceRegistryError::Unknown(lease.resource_id()))?;
        Ok(slot
            .leases
            .iter()
            .any(|entry| entry.as_ref() == Some(&lease)))
    }

    fn remove_exact_lease(&mut self, lease: ResourceLease) -> Result<bool, ResourceRegistryError> {
        let slot = self.slot_mut(lease.resource_id())?;
        let Some(index) = slot.leases.iter().position(|entry| *entry == Some(lease)) else {
            return Ok(false);
        };
        slot.leases[index] = None;
        slot.retention[index] = LeaseRetention::Expiring;
        Ok(true)
    }

    fn rollback_committed(
        &mut self,
        leases: &[ResourceLease],
    ) -> Result<(), ResourceRegistryError> {
        for lease in leases.iter().copied() {
            if !self.remove_exact_lease(lease)? {
                return Err(ResourceRegistryError::AtomicRollbackFailed(
                    lease.resource_id(),
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::num::NonZeroU16;

    use kinetra_core::{
        ClockDomain, ModelExecutionTargetId, ResourceCapacity, ResourceKind, ResourceOwnerId,
    };

    const fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::simulation(1).expect("non-zero clock"), nanos)
    }

    fn descriptor(id: u128) -> ResourceDescriptor {
        ResourceDescriptor::new(
            ResourceId::from_u128(id),
            ResourceOwnerId::from_u128(7),
            ResourceKind::Actuator,
            ResourceCapacity::new(1).expect("non-zero"),
            ResourceGeneration::new(1).expect("non-zero"),
            ResourceShareMode::Exclusive,
        )
    }

    fn shared_descriptor(id: u128) -> ResourceDescriptor {
        ResourceDescriptor::new(
            ResourceId::from_u128(id),
            ResourceOwnerId::from_u128(7),
            ResourceKind::Sensor,
            ResourceCapacity::new(2).expect("non-zero"),
            ResourceGeneration::new(1).expect("non-zero"),
            ResourceShareMode::SharedRead,
        )
    }

    fn model_descriptor(
        id: u128,
        kind: ResourceKind,
        capacity: u64,
        generation: u64,
        share_mode: ResourceShareMode,
    ) -> ResourceDescriptor {
        ResourceDescriptor::new(
            ResourceId::from_u128(id),
            ResourceOwnerId::from_u128(77),
            kind,
            ResourceCapacity::new(capacity).expect("model resource capacity is non-zero"),
            ResourceGeneration::new(generation).expect("model generation is non-zero"),
            share_mode,
        )
    }

    fn model_requirements() -> ModelRuntimeRequirements {
        const MEMORY_BYTES: u64 = 8 * 1024 * 1024 * 1024;
        ModelRuntimeRequirements::new(
            NonZeroU16::new(4).expect("fixture thread count is non-zero"),
            MEMORY_BYTES,
            ModelExecutionTargetId::from_u128(90),
        )
        .expect("fixture memory is non-zero")
        .with_cpu_resource(ModelResourceRequirement::new(
            ResourceId::from_u128(10),
            ResourceGeneration::new(1).expect("CPU generation is non-zero"),
            ResourceCapacity::new(4).expect("CPU units are non-zero"),
        ))
        .expect("CPU reservation covers declared threads")
        .with_memory_resource(ModelResourceRequirement::new(
            ResourceId::from_u128(11),
            ResourceGeneration::new(2).expect("memory generation is non-zero"),
            ResourceCapacity::new(MEMORY_BYTES).expect("memory bytes are non-zero"),
        ))
        .expect("memory reservation covers declared bytes")
        .with_execution_resource(ModelResourceRequirement::new(
            ResourceId::from_u128(12),
            ResourceGeneration::new(3).expect("execution generation is non-zero"),
            ResourceCapacity::new(1).expect("execution units are non-zero"),
        ))
        .expect("execution role is unique")
    }

    fn register_model_resources(registry: &mut ResourceRegistry<3>) {
        registry
            .register(model_descriptor(
                10,
                ResourceKind::Compute,
                8,
                1,
                ResourceShareMode::SharedRead,
            ))
            .expect("CPU pool registers");
        registry
            .register(model_descriptor(
                11,
                ResourceKind::Memory,
                16 * 1024 * 1024 * 1024,
                2,
                ResourceShareMode::SharedRead,
            ))
            .expect("memory pool registers");
        registry
            .register(model_descriptor(
                12,
                ResourceKind::Compute,
                1,
                3,
                ResourceShareMode::Exclusive,
            ))
            .expect("execution slot registers");
    }

    fn request(id: u128, execution: u128) -> ResourceRequest {
        ResourceRequest::new(
            ResourceId::from_u128(id),
            ResourceGeneration::new(1).expect("non-zero"),
            ExecutionId::from_u128(execution),
            ResourceCapacity::new(1).expect("non-zero"),
            1,
            time(10),
            time(100),
        )
        .expect("valid request")
    }

    #[test]
    fn admission_is_bounded_and_conflict_is_explicit() {
        let mut registry = ResourceRegistry::<1>::new().expect("capacity");
        registry.register(descriptor(1)).expect("register");
        let lease = registry
            .acquire(request(1, 11), time(20))
            .expect("first lease");
        assert!(matches!(
            registry.acquire(request(1, 12), time(20)),
            Err(ResourceRegistryError::Busy { .. })
        ));
        assert_eq!(registry.active_lease(ResourceId::from_u128(1)), Some(lease));
    }

    #[test]
    fn generation_and_owner_are_verified_before_release() {
        let mut registry = ResourceRegistry::<1>::new().expect("capacity");
        registry.register(descriptor(1)).expect("register");
        let lease = registry.acquire(request(1, 11), time(20)).expect("lease");
        assert!(matches!(
            registry.release(lease, ExecutionId::from_u128(12)),
            Err(ResourceRegistryError::LeaseOwnerMismatch { .. })
        ));
        assert_eq!(
            registry.active_lease(ResourceId::from_u128(1)),
            Some(lease),
            "wrong owner must not release the retained lease"
        );
        let stale = ResourceRequest::new(
            ResourceId::from_u128(1),
            ResourceGeneration::new(2).expect("non-zero"),
            ExecutionId::from_u128(12),
            ResourceCapacity::new(1).expect("non-zero"),
            1,
            time(10),
            time(100),
        )
        .expect("valid");
        assert!(matches!(
            registry.acquire(stale, time(20)),
            Err(ResourceRegistryError::GenerationMismatch { .. })
        ));
        registry
            .release(lease, ExecutionId::from_u128(11))
            .expect("exact owner releases retained lease");
    }

    #[test]
    fn expiry_releases_without_waiting() {
        let mut registry = ResourceRegistry::<1>::new().expect("capacity");
        registry.register(descriptor(1)).expect("register");
        registry.acquire(request(1, 11), time(20)).expect("lease");
        assert!(
            registry
                .expire(ResourceId::from_u128(1), time(100))
                .expect("expiry")
        );
        assert!(registry.active_lease(ResourceId::from_u128(1)).is_none());
    }

    #[test]
    fn shared_read_capacity_allows_two_bounded_holders() {
        let mut registry = ResourceRegistry::<2>::new().expect("capacity");
        registry.register(shared_descriptor(2)).expect("register");
        let first = registry
            .acquire(request(2, 11), time(20))
            .expect("first reader");
        let second = registry
            .acquire(request(2, 12), time(20))
            .expect("second reader");
        assert_ne!(first.execution_id(), second.execution_id());
        assert!(matches!(
            registry.acquire(request(2, 13), time(20)),
            Err(ResourceRegistryError::Busy { .. })
        ));
        registry
            .release(first, first.execution_id())
            .expect("release first");
        registry
            .acquire(request(2, 13), time(20))
            .expect("capacity returns after release");
    }

    #[test]
    fn grant_must_be_inside_request_validity_window() {
        let mut registry = ResourceRegistry::<1>::new().expect("capacity");
        registry.register(descriptor(1)).expect("register");
        assert!(matches!(
            registry.acquire(request(1, 11), time(5)),
            Err(ResourceRegistryError::InvalidTime(_))
        ));
        assert!(matches!(
            registry.acquire(request(1, 11), time(100)),
            Err(ResourceRegistryError::RequestNotLive)
        ));
    }

    #[test]
    fn bundle_admission_is_atomic_when_one_resource_is_busy() {
        let mut registry = ResourceRegistry::<2>::new().expect("capacity");
        registry.register(descriptor(1)).expect("first resource");
        registry.register(descriptor(2)).expect("second resource");
        let blocker = registry
            .acquire(request(2, 99), time(20))
            .expect("second resource is initially available");

        assert!(matches!(
            registry.acquire_bundle([request(1, 11), request(2, 11)], time(20)),
            Err(ResourceRegistryError::Busy {
                resource_id,
                holder,
            }) if resource_id == ResourceId::from_u128(2)
                && holder == ExecutionId::from_u128(99)
        ));
        assert!(registry.active_lease(ResourceId::from_u128(1)).is_none());
        assert_eq!(
            registry.active_lease(ResourceId::from_u128(2)),
            Some(blocker)
        );

        registry
            .release(blocker, ExecutionId::from_u128(99))
            .expect("blocker releases exact lease");
        let leases = registry
            .acquire_bundle([request(1, 11), request(2, 11)], time(20))
            .expect("both resources admit atomically");
        assert_eq!(
            registry.active_lease(ResourceId::from_u128(1)),
            Some(leases[0])
        );
        assert_eq!(
            registry.active_lease(ResourceId::from_u128(2)),
            Some(leases[1])
        );

        assert!(matches!(
            registry.release_bundle(leases, ExecutionId::from_u128(12)),
            Err(ResourceRegistryError::LeaseOwnerMismatch { .. })
        ));
        assert_eq!(
            registry.active_lease(ResourceId::from_u128(1)),
            Some(leases[0])
        );
        assert_eq!(
            registry.active_lease(ResourceId::from_u128(2)),
            Some(leases[1])
        );
        registry
            .release_bundle(leases, ExecutionId::from_u128(11))
            .expect("exact owner releases complete bundle");
        assert!(registry.active_lease(ResourceId::from_u128(1)).is_none());
        assert!(registry.active_lease(ResourceId::from_u128(2)).is_none());
    }

    #[test]
    fn bundle_shape_rejects_empty_duplicate_and_mixed_execution() {
        let mut registry = ResourceRegistry::<2>::new().expect("capacity");
        registry.register(descriptor(1)).expect("first resource");
        registry.register(descriptor(2)).expect("second resource");

        assert_eq!(
            registry.acquire_bundle([], time(20)),
            Err(ResourceRegistryError::EmptyBundle)
        );
        assert_eq!(
            registry.acquire_bundle([request(1, 11), request(1, 11)], time(20)),
            Err(ResourceRegistryError::DuplicateBundleResource(
                ResourceId::from_u128(1)
            ))
        );
        assert_eq!(
            registry.acquire_bundle([request(1, 11), request(2, 12)], time(20)),
            Err(ResourceRegistryError::BundleMismatch {
                resource_id: ResourceId::from_u128(2),
                field: ResourceBundleField::Execution,
            })
        );
        assert!(registry.active_lease(ResourceId::from_u128(1)).is_none());
        assert!(registry.active_lease(ResourceId::from_u128(2)).is_none());
    }

    #[test]
    fn bundle_release_validates_every_lease_before_mutation() {
        let mut registry = ResourceRegistry::<2>::new().expect("capacity");
        registry.register(descriptor(1)).expect("first resource");
        registry.register(descriptor(2)).expect("second resource");
        let leases = registry
            .acquire_bundle([request(1, 11), request(2, 11)], time(20))
            .expect("both resources admit atomically");
        registry
            .release(leases[1], ExecutionId::from_u128(11))
            .expect("fixture removes second lease");

        assert_eq!(
            registry.release_bundle(leases, ExecutionId::from_u128(11)),
            Err(ResourceRegistryError::LeaseUnavailable(
                ResourceId::from_u128(2)
            ))
        );
        assert_eq!(
            registry.active_lease(ResourceId::from_u128(1)),
            Some(leases[0]),
            "missing second lease must not partially release first"
        );
    }

    #[test]
    fn model_cpu_memory_and_execution_admission_is_atomic() {
        let mut registry = ResourceRegistry::<3>::new().expect("capacity");
        register_model_resources(&mut registry);
        let requirements = model_requirements();
        let first_owner = ExecutionId::from_u128(31);
        let first = registry
            .acquire_model_resources(requirements, first_owner, 5, time(10), time(100), time(20))
            .expect("all three model resources admit atomically");
        assert_eq!(first.cpu().expect("CPU lease").units().get(), 4);
        assert_eq!(
            first.memory().expect("memory lease").units().get(),
            8 * 1024 * 1024 * 1024
        );
        assert_eq!(first.execution().expect("execution lease").units().get(), 1);

        assert!(matches!(
            registry.acquire_model_resources(
                requirements,
                ExecutionId::from_u128(32),
                5,
                time(10),
                time(100),
                time(20),
            ),
            Err(ResourceRegistryError::Busy { resource_id, holder })
                if resource_id == ResourceId::from_u128(12) && holder == first_owner
        ));
        assert_eq!(
            registry.active_lease(ResourceId::from_u128(10)),
            first.cpu(),
            "failed bundle must not add a partial CPU reservation"
        );
        assert_eq!(
            registry.active_lease(ResourceId::from_u128(11)),
            first.memory(),
            "failed bundle must not add a partial memory reservation"
        );

        registry
            .release_model_resources(&first, first_owner)
            .expect("the exact model bundle releases atomically");
        assert!(registry.active_lease(ResourceId::from_u128(10)).is_none());
        assert!(registry.active_lease(ResourceId::from_u128(11)).is_none());
        assert!(registry.active_lease(ResourceId::from_u128(12)).is_none());
    }

    #[test]
    fn model_resource_kind_mismatch_fails_before_admission() {
        let mut registry = ResourceRegistry::<3>::new().expect("capacity");
        registry
            .register(model_descriptor(
                10,
                ResourceKind::Compute,
                8,
                1,
                ResourceShareMode::SharedRead,
            ))
            .expect("CPU pool registers");
        registry
            .register(model_descriptor(
                11,
                ResourceKind::Compute,
                16 * 1024 * 1024 * 1024,
                2,
                ResourceShareMode::SharedRead,
            ))
            .expect("wrong-kind memory fixture registers");
        registry
            .register(model_descriptor(
                12,
                ResourceKind::Compute,
                1,
                3,
                ResourceShareMode::Exclusive,
            ))
            .expect("execution slot registers");

        assert_eq!(
            registry.acquire_model_resources(
                model_requirements(),
                ExecutionId::from_u128(31),
                5,
                time(10),
                time(100),
                time(20),
            ),
            Err(ResourceRegistryError::KindMismatch {
                resource_id: ResourceId::from_u128(11),
                expected: ResourceKind::Memory,
                actual: ResourceKind::Compute,
            })
        );
        assert!(registry.active_lease(ResourceId::from_u128(10)).is_none());
        assert!(registry.active_lease(ResourceId::from_u128(11)).is_none());
        assert!(registry.active_lease(ResourceId::from_u128(12)).is_none());
    }

    #[test]
    fn model_deployment_resource_requires_an_exclusive_compute_slot() {
        let resource_id = ResourceId::from_u128(20);
        let generation = ResourceGeneration::new(4).expect("generation is non-zero");
        let units = ResourceCapacity::new(1).expect("units are non-zero");
        let requirement = ModelResourceRequirement::new(resource_id, generation, units);
        let mut registry = ResourceRegistry::<1>::new().expect("capacity");
        registry
            .register(ResourceDescriptor::new(
                resource_id,
                ResourceOwnerId::from_u128(21),
                ResourceKind::Compute,
                units,
                generation,
                ResourceShareMode::SharedRead,
            ))
            .expect("shared compute resource registers");

        assert_eq!(
            registry.acquire_model_deployment_resource(
                requirement,
                ExecutionId::from_u128(22),
                5,
                time(10),
                time(20),
                time(10),
            ),
            Err(ResourceRegistryError::ShareModeMismatch {
                resource_id,
                expected: ResourceShareMode::Exclusive,
                actual: ResourceShareMode::SharedRead,
            })
        );
        assert!(registry.active_lease(resource_id).is_none());
    }

    fn later_request(id: u128, execution: u128) -> ResourceRequest {
        ResourceRequest::new(
            ResourceId::from_u128(id),
            ResourceGeneration::new(1).expect("generation"),
            ExecutionId::from_u128(execution),
            ResourceCapacity::new(1).expect("units"),
            1,
            time(100),
            time(200),
        )
        .expect("later original window")
    }

    #[test]
    fn retained_work_expiry_revokes_authorization_without_reclaiming_capacity() {
        let mut registry = ResourceRegistry::<1>::new().expect("capacity");
        registry
            .register(model_descriptor(
                1,
                ResourceKind::Compute,
                1,
                1,
                ResourceShareMode::Exclusive,
            ))
            .expect("independent slot");
        let lease = registry
            .acquire(request(1, 11), time(20))
            .expect("admission");
        let set = ModelResourceLeaseSet::execution_only(lease);
        registry
            .retain_model_resources(&set, lease.execution_id(), time(20))
            .expect("before native entry");
        assert!(!lease.is_live_at(time(100)).expect("authorization expired"));
        assert_eq!(
            registry.retain_model_resources(&set, lease.execution_id(), time(100)),
            Err(ResourceRegistryError::RequestNotLive)
        );
        let foreign = Timestamp::from_nanos(ClockDomain::simulation(2).expect("foreign clock"), 20);
        assert!(matches!(
            registry.retain_model_resources(&set, lease.execution_id(), foreign),
            Err(ResourceRegistryError::InvalidTime(_))
        ));
        assert!(
            !registry
                .expire(lease.resource_id(), time(100))
                .expect("expiry is not native return")
        );
        assert!(matches!(registry.acquire(later_request(1, 12), time(100)),
            Err(ResourceRegistryError::Busy { holder, .. }) if holder == lease.execution_id()));
        assert_eq!(registry.active_lease(lease.resource_id()), Some(lease));
        assert!(matches!(
            registry.release_model_resources(&set, ExecutionId::from_u128(12)),
            Err(ResourceRegistryError::LeaseOwnerMismatch { .. })
        ));
        registry
            .release_model_resources(&set, lease.execution_id())
            .expect("actual return retires occupancy");
        let next = registry
            .acquire(later_request(1, 12), time(100))
            .expect("reusable after owner release");
        assert!(
            registry
                .expire(next.resource_id(), time(200))
                .expect("new ordinary lease has no inherited hold")
        );
    }

    #[test]
    fn retained_shared_capacity_survives_expiry_while_other_slots_are_reusable() {
        let mut registry = ResourceRegistry::<2>::new().expect("capacity");
        registry
            .register(model_descriptor(
                1,
                ResourceKind::Memory,
                2,
                1,
                ResourceShareMode::SharedRead,
            ))
            .expect("independent memory pool");
        let held = registry
            .acquire(request(1, 11), time(20))
            .expect("resident memory");
        registry
            .acquire(request(1, 12), time(20))
            .expect("ordinary second reservation");
        registry
            .retain_model_resources(
                &ModelResourceLeaseSet::new(None, Some(held), None),
                held.execution_id(),
                time(20),
            )
            .expect("resident owner");
        assert!(
            registry
                .expire(held.resource_id(), time(100))
                .expect("ordinary slot expired")
        );
        let next = registry
            .acquire(later_request(1, 13), time(100))
            .expect("one returned unit");
        assert!(matches!(
            registry.acquire(later_request(1, 14), time(100)),
            Err(ResourceRegistryError::Busy { .. })
        ));
        registry
            .release(held, held.execution_id())
            .expect("resident storage actually retired");
        registry
            .acquire(later_request(1, 14), time(100))
            .expect("released unit reused");
        registry
            .release(next, next.execution_id())
            .expect("other lease unaffected");
    }

    #[test]
    fn retained_bundle_rejects_missing_wrong_owner_and_duplicate_without_partial_hold() {
        let mut registry = ResourceRegistry::<3>::new().expect("capacity");
        register_model_resources(&mut registry);
        let owner = ExecutionId::from_u128(31);
        let leases = registry
            .acquire_model_resources(
                model_requirements(),
                owner,
                5,
                time(10),
                time(100),
                time(20),
            )
            .expect("atomic independent capacities");
        assert!(matches!(
            registry.retain_model_resources(&leases, ExecutionId::from_u128(32), time(20)),
            Err(ResourceRegistryError::LeaseOwnerMismatch { .. })
        ));
        let cpu = leases.cpu().expect("CPU");
        let duplicate = ModelResourceLeaseSet::new(Some(cpu), None, Some(cpu));
        assert_eq!(
            registry.retain_model_resources(&duplicate, owner, time(20)),
            Err(ResourceRegistryError::DuplicateBundleResource(
                cpu.resource_id()
            ))
        );
        let missing = leases.memory().expect("memory");
        registry
            .release(missing, owner)
            .expect("inject missing second role");
        assert_eq!(
            registry.retain_model_resources(&leases, owner, time(20)),
            Err(ResourceRegistryError::LeaseUnavailable(
                missing.resource_id()
            ))
        );
        for lease in [leases.cpu(), leases.execution()].into_iter().flatten() {
            assert!(
                registry
                    .expire(lease.resource_id(), time(100))
                    .expect("no partial hold")
            );
        }
        assert!(!registry.is_empty());
    }

    #[test]
    fn deployment_coordinator_stays_held_after_deadline_until_explicit_retirement() {
        let mut registry = ResourceRegistry::<1>::new().expect("capacity");
        registry
            .register(model_descriptor(
                1,
                ResourceKind::Compute,
                1,
                1,
                ResourceShareMode::Exclusive,
            ))
            .expect("exclusive native coordinator");
        let requirement = ModelResourceRequirement::new(
            ResourceId::from_u128(1),
            ResourceGeneration::new(1).expect("generation"),
            ResourceCapacity::new(1).expect("capacity"),
        );
        let owner = ExecutionId::from_u128(11);
        let lease = registry
            .acquire_model_deployment_resource(requirement, owner, 1, time(10), time(100), time(20))
            .expect("retained before lifecycle entry");
        assert!(
            !registry
                .expire(lease.resource_id(), time(100))
                .expect("cannot reclaim hung native operation")
        );
        assert!(
            matches!(registry.acquire_model_deployment_resource(requirement, ExecutionId::from_u128(12), 1,
            time(100), time(200), time(100)), Err(ResourceRegistryError::Busy { holder, .. }) if holder == owner)
        );
        registry
            .release(lease, owner)
            .expect("actual lifecycle return");
        registry
            .acquire_model_deployment_resource(
                requirement,
                ExecutionId::from_u128(12),
                1,
                time(100),
                time(200),
                time(100),
            )
            .expect("new lifecycle can enter after confirmed return");
    }
}
