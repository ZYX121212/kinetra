//! Domain contracts for finite resource admission.
//!
//! Resources are bounded capabilities, not scheduler hints.  A lease grants
//! only a typed reservation; it never carries a device or actuator handle.

use std::{error::Error, fmt, num::NonZeroU64};

use crate::{ExecutionId, ResourceId, ResourceOwnerId, TimeError, Timestamp};

/// Kind of finite resource exposed to deterministic admission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResourceKind {
    /// A resource that can cause physical actuation.
    Actuator,
    /// A bounded sensor reader or acquisition slot.
    Sensor,
    /// A CPU, accelerator, or inference execution slot.
    Compute,
    /// A bounded memory or bulk-data pool.
    Memory,
    /// A shared physical or logical bus.
    Bus,
}

/// Sharing policy for one resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResourceShareMode {
    /// Exactly one execution may hold the resource at a time.
    Exclusive,
    /// Multiple bounded readers may hold units concurrently.
    SharedRead,
}

/// Validated finite resource capacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResourceCapacity(NonZeroU64);

impl ResourceCapacity {
    /// Creates a non-zero capacity.
    #[must_use]
    pub const fn new(value: u64) -> Option<Self> {
        match NonZeroU64::new(value) {
            Some(value) => Some(Self(value)),
            None => None,
        }
    }

    /// Returns the number of reservable units.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0.get()
    }
}

/// Monotonic generation of a resource registration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResourceGeneration(NonZeroU64);

impl ResourceGeneration {
    /// Creates a non-zero resource generation.
    #[must_use]
    pub const fn new(value: u64) -> Option<Self> {
        match NonZeroU64::new(value) {
            Some(value) => Some(Self(value)),
            None => None,
        }
    }

    /// Returns the stable generation number.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0.get()
    }
}

/// Immutable ownership and capacity declaration for one resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResourceDescriptor {
    id: ResourceId,
    owner: ResourceOwnerId,
    kind: ResourceKind,
    capacity: ResourceCapacity,
    generation: ResourceGeneration,
    share_mode: ResourceShareMode,
}

impl ResourceDescriptor {
    /// Creates a resource descriptor with explicit owner and generation.
    #[must_use]
    pub const fn new(
        id: ResourceId,
        owner: ResourceOwnerId,
        kind: ResourceKind,
        capacity: ResourceCapacity,
        generation: ResourceGeneration,
        share_mode: ResourceShareMode,
    ) -> Self {
        Self {
            id,
            owner,
            kind,
            capacity,
            generation,
            share_mode,
        }
    }

    /// Returns the resource identity.
    #[must_use]
    pub const fn id(self) -> ResourceId {
        self.id
    }
    /// Returns the owning process or subsystem identity.
    #[must_use]
    pub const fn owner(self) -> ResourceOwnerId {
        self.owner
    }
    /// Returns the resource kind.
    #[must_use]
    pub const fn kind(self) -> ResourceKind {
        self.kind
    }
    /// Returns the capacity in units.
    #[must_use]
    pub const fn capacity(self) -> ResourceCapacity {
        self.capacity
    }
    /// Returns the registration generation.
    #[must_use]
    pub const fn generation(self) -> ResourceGeneration {
        self.generation
    }
    /// Returns the sharing policy.
    #[must_use]
    pub const fn share_mode(self) -> ResourceShareMode {
        self.share_mode
    }
}

/// A bounded request to reserve a resource for one physical execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResourceRequest {
    resource_id: ResourceId,
    generation: ResourceGeneration,
    execution_id: ExecutionId,
    units: ResourceCapacity,
    priority: u8,
    requested_at: Timestamp,
    valid_until: Timestamp,
}

impl ResourceRequest {
    /// Creates a request with a non-empty validity interval.
    ///
    /// # Errors
    ///
    /// Returns a typed error when the interval uses incompatible clocks or is
    /// empty/reversed.
    pub fn new(
        resource_id: ResourceId,
        generation: ResourceGeneration,
        execution_id: ExecutionId,
        units: ResourceCapacity,
        priority: u8,
        requested_at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<Self, ResourceRequestError> {
        valid_until
            .checked_duration_since(requested_at)
            .map_err(ResourceRequestError::InvalidValidity)?;
        if requested_at.as_nanos() >= valid_until.as_nanos() {
            return Err(ResourceRequestError::EmptyValidity);
        }
        Ok(Self {
            resource_id,
            generation,
            execution_id,
            units,
            priority,
            requested_at,
            valid_until,
        })
    }

    /// Returns the requested resource.
    #[must_use]
    pub const fn resource_id(self) -> ResourceId {
        self.resource_id
    }
    /// Returns the expected resource generation.
    #[must_use]
    pub const fn generation(self) -> ResourceGeneration {
        self.generation
    }
    /// Returns the execution asking for admission.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution_id
    }
    /// Returns requested units.
    #[must_use]
    pub const fn units(self) -> ResourceCapacity {
        self.units
    }
    /// Returns deterministic arbitration priority.
    #[must_use]
    pub const fn priority(self) -> u8 {
        self.priority
    }
    /// Returns request time.
    #[must_use]
    pub const fn requested_at(self) -> Timestamp {
        self.requested_at
    }
    /// Returns exclusive lease deadline.
    #[must_use]
    pub const fn valid_until(self) -> Timestamp {
        self.valid_until
    }
}

/// Failure to construct a resource request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceRequestError {
    /// Request and lease deadline use incompatible clocks or are reversed.
    InvalidValidity(TimeError),
    /// A zero-length interval cannot reserve a resource.
    EmptyValidity,
}

impl fmt::Display for ResourceRequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidValidity(error) => write!(f, "invalid resource validity: {error}"),
            Self::EmptyValidity => f.write_str("resource validity must be non-empty"),
        }
    }
}
impl Error for ResourceRequestError {}

/// A successful, bounded reservation.  It grants no device access.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResourceLease {
    resource_id: ResourceId,
    generation: ResourceGeneration,
    execution_id: ExecutionId,
    units: ResourceCapacity,
    priority: u8,
    granted_at: Timestamp,
    valid_until: Timestamp,
}

impl ResourceLease {
    /// Creates a lease from an admitted request.
    #[must_use]
    pub const fn from_request(request: ResourceRequest, granted_at: Timestamp) -> Self {
        Self {
            resource_id: request.resource_id,
            generation: request.generation,
            execution_id: request.execution_id,
            units: request.units,
            priority: request.priority,
            granted_at,
            valid_until: request.valid_until,
        }
    }

    /// Returns the resource identity.
    #[must_use]
    pub const fn resource_id(self) -> ResourceId {
        self.resource_id
    }
    /// Returns the resource generation.
    #[must_use]
    pub const fn generation(self) -> ResourceGeneration {
        self.generation
    }
    /// Returns the owning execution.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution_id
    }
    /// Returns reserved units.
    #[must_use]
    pub const fn units(self) -> ResourceCapacity {
        self.units
    }
    /// Returns arbitration priority.
    #[must_use]
    pub const fn priority(self) -> u8 {
        self.priority
    }
    /// Returns grant time.
    #[must_use]
    pub const fn granted_at(self) -> Timestamp {
        self.granted_at
    }
    /// Returns the exclusive expiry.
    #[must_use]
    pub const fn valid_until(self) -> Timestamp {
        self.valid_until
    }

    /// Checks whether the lease is live at a timestamp.
    ///
    /// # Errors
    ///
    /// Returns [`ResourceLeaseError::InvalidCheckTime`] when `at` uses another
    /// clock domain or precedes the grant time.
    pub fn is_live_at(self, at: Timestamp) -> Result<bool, ResourceLeaseError> {
        at.checked_duration_since(self.granted_at)
            .map_err(ResourceLeaseError::InvalidCheckTime)?;
        Ok(at.as_nanos() < self.valid_until.as_nanos())
    }
}

/// Failure to evaluate lease liveness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceLeaseError {
    /// The check time uses another clock or precedes the grant.
    InvalidCheckTime(TimeError),
}

impl fmt::Display for ResourceLeaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCheckTime(error) => write!(f, "invalid resource lease time: {error}"),
        }
    }
}
impl Error for ResourceLeaseError {}

#[cfg(test)]
mod tests {
    use super::ResourceCapacity;

    #[test]
    fn capacity_represents_byte_scale_memory_and_vram_pools() {
        let eight_gibibytes = 8_u64 * 1024 * 1024 * 1024;
        let capacity = ResourceCapacity::new(eight_gibibytes)
            .expect("eight GiB is a non-zero resource quantity");
        assert_eq!(capacity.get(), eight_gibibytes);
        assert!(ResourceCapacity::new(0).is_none());
    }
}
