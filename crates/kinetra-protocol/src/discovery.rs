//! Strict conversion for the semantic capability/skill discovery surface.

use std::{error::Error, fmt};

use kinetra_core::{
    CancellationSupport, CapabilityDescriptor, CapabilityId, DeviceId, LifecycleState,
    OperatingMode, SkillDescriptor, SkillId, SkillRequirementLimit, SkillRevision,
};

use crate::{
    CapabilityManifestError, CapabilityManifestSnapshot, MAX_CAPABILITY_MANIFEST_REQUIREMENTS, wire,
};

/// Converts a validated manifest into the post-handshake discovery body.
#[must_use]
pub fn encode_discovery_snapshot(snapshot: &CapabilityManifestSnapshot) -> wire::DiscoverySnapshot {
    wire::DiscoverySnapshot {
        capability_digest: snapshot.digest().into_bytes().to_vec(),
        capabilities: snapshot
            .capabilities()
            .iter()
            .copied()
            .map(encode_capability)
            .collect(),
        skills: snapshot.skills().iter().map(encode_skill).collect(),
    }
}

/// Validates and reconstructs a semantic discovery body received from a peer.
///
/// The digest is recomputed from the descriptors, so a peer cannot advertise a
/// compact identity that differs from the explicit capability surface.
///
/// # Errors
///
/// Returns [`DiscoveryError`] when any field is malformed, out of bounds, or
/// inconsistent with the canonical manifest digest.
pub fn decode_discovery_snapshot(
    body: &wire::DiscoverySnapshot,
) -> Result<CapabilityManifestSnapshot, DiscoveryError> {
    if body.capability_digest.len() != 32 {
        return Err(DiscoveryError::DigestLength(body.capability_digest.len()));
    }
    if body.capabilities.len() > crate::MAX_CAPABILITY_MANIFEST_CAPABILITIES {
        return Err(DiscoveryError::TooManyCapabilities(body.capabilities.len()));
    }
    if body.skills.len() > crate::MAX_CAPABILITY_MANIFEST_SKILLS {
        return Err(DiscoveryError::TooManySkills(body.skills.len()));
    }
    let capabilities = body
        .capabilities
        .iter()
        .enumerate()
        .map(|(index, descriptor)| decode_capability(index, descriptor))
        .collect::<Result<Vec<_>, _>>()?;
    let skills = body
        .skills
        .iter()
        .enumerate()
        .map(|(index, descriptor)| decode_skill(index, descriptor))
        .collect::<Result<Vec<_>, _>>()?;
    let snapshot = CapabilityManifestSnapshot::new(&capabilities, &skills)
        .map_err(DiscoveryError::Manifest)?;
    let mut digest = [0_u8; 32];
    digest.copy_from_slice(&body.capability_digest);
    if snapshot.digest().into_bytes() != digest {
        return Err(DiscoveryError::DigestMismatch);
    }
    Ok(snapshot)
}

fn encode_capability(descriptor: CapabilityDescriptor) -> wire::CapabilityDescriptor {
    wire::CapabilityDescriptor {
        capability_id: descriptor.capability_id().as_u128().to_be_bytes().to_vec(),
        device_id: descriptor.device_id().as_u128().to_be_bytes().to_vec(),
        required_lifecycle: encode_lifecycle(descriptor.required_lifecycle()) as i32,
        required_mode: encode_mode(descriptor.required_mode()) as i32,
        requires_configuration: descriptor.requires_configuration(),
    }
}

fn encode_skill(descriptor: &SkillDescriptor) -> wire::SkillDescriptor {
    wire::SkillDescriptor {
        skill_id: descriptor.skill_id().as_u128().to_be_bytes().to_vec(),
        revision: descriptor.revision().get(),
        required_capability_ids: descriptor
            .required_capabilities()
            .iter()
            .map(|id| id.as_u128().to_be_bytes().to_vec())
            .collect(),
        cancellation_supported: descriptor.cancellation_support() == CancellationSupport::Supported,
    }
}

fn decode_capability(
    index: usize,
    descriptor: &wire::CapabilityDescriptor,
) -> Result<CapabilityDescriptor, DiscoveryError> {
    let capability_id = decode_id::<CapabilityId>(
        &descriptor.capability_id,
        DiscoveryError::CapabilityIdLength { index, actual: 0 },
    )?;
    let device_id = decode_id::<DeviceId>(
        &descriptor.device_id,
        DiscoveryError::DeviceIdLength { index, actual: 0 },
    )?;
    let required_lifecycle = decode_lifecycle(descriptor.required_lifecycle)
        .map_err(|()| DiscoveryError::InvalidLifecycle { index })?;
    let required_mode = decode_mode(descriptor.required_mode)
        .map_err(|()| DiscoveryError::InvalidMode { index })?;
    Ok(CapabilityDescriptor::new(
        capability_id,
        device_id,
        required_lifecycle,
        required_mode,
        descriptor.requires_configuration,
    ))
}

fn decode_skill(
    index: usize,
    descriptor: &wire::SkillDescriptor,
) -> Result<SkillDescriptor, DiscoveryError> {
    let skill_id = decode_id::<SkillId>(
        &descriptor.skill_id,
        DiscoveryError::SkillIdLength { index, actual: 0 },
    )?;
    let revision = SkillRevision::new(descriptor.revision)
        .map_err(|_| DiscoveryError::ZeroSkillRevision { index })?;
    if descriptor.required_capability_ids.len() > MAX_CAPABILITY_MANIFEST_REQUIREMENTS {
        return Err(DiscoveryError::TooManyRequirements {
            index,
            actual: descriptor.required_capability_ids.len(),
        });
    }
    let mut requirements = Vec::with_capacity(descriptor.required_capability_ids.len());
    for (requirement_index, bytes) in descriptor.required_capability_ids.iter().enumerate() {
        if bytes.len() != 16 {
            return Err(DiscoveryError::RequirementIdLength {
                index,
                requirement_index,
                actual: bytes.len(),
            });
        }
        let mut value = [0_u8; 16];
        value.copy_from_slice(bytes);
        requirements.push(CapabilityId::from_u128(u128::from_be_bytes(value)));
    }
    let limit = SkillRequirementLimit::new(MAX_CAPABILITY_MANIFEST_REQUIREMENTS)
        .expect("compiled discovery requirement bound is non-zero");
    SkillDescriptor::new(
        skill_id,
        revision,
        &requirements,
        limit,
        if descriptor.cancellation_supported {
            CancellationSupport::Supported
        } else {
            CancellationSupport::Unsupported
        },
    )
    .map_err(|error| DiscoveryError::SkillDescriptor { index, error })
}

trait DiscoveryId: Sized {
    fn from_u128(value: u128) -> Self;
}

impl DiscoveryId for CapabilityId {
    fn from_u128(value: u128) -> Self {
        Self::from_u128(value)
    }
}

impl DiscoveryId for DeviceId {
    fn from_u128(value: u128) -> Self {
        Self::from_u128(value)
    }
}

impl DiscoveryId for SkillId {
    fn from_u128(value: u128) -> Self {
        Self::from_u128(value)
    }
}

fn decode_id<T: DiscoveryId>(bytes: &[u8], error: DiscoveryError) -> Result<T, DiscoveryError> {
    if bytes.len() != 16 {
        return Err(error.with_actual(bytes.len()));
    }
    let mut value = [0_u8; 16];
    value.copy_from_slice(bytes);
    Ok(T::from_u128(u128::from_be_bytes(value)))
}

impl DiscoveryError {
    fn with_actual(self, actual: usize) -> Self {
        match self {
            Self::CapabilityIdLength { index, .. } => Self::CapabilityIdLength { index, actual },
            Self::DeviceIdLength { index, .. } => Self::DeviceIdLength { index, actual },
            Self::SkillIdLength { index, .. } => Self::SkillIdLength { index, actual },
            other => other,
        }
    }
}

/// Invalid semantic discovery data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscoveryError {
    /// Digest is not exactly 32 bytes.
    DigestLength(usize),
    /// Capability count exceeds the compiled bound.
    TooManyCapabilities(usize),
    /// Skill count exceeds the compiled bound.
    TooManySkills(usize),
    /// One capability identity is malformed.
    CapabilityIdLength {
        /// Descriptor index.
        index: usize,
        /// Received byte length.
        actual: usize,
    },
    /// One device identity is malformed.
    DeviceIdLength {
        /// Descriptor index.
        index: usize,
        /// Received byte length.
        actual: usize,
    },
    /// One skill identity is malformed.
    SkillIdLength {
        /// Descriptor index.
        index: usize,
        /// Received byte length.
        actual: usize,
    },
    /// One required capability identity is malformed.
    RequirementIdLength {
        /// Skill descriptor index.
        index: usize,
        /// Requirement index within the skill.
        requirement_index: usize,
        /// Received byte length.
        actual: usize,
    },
    /// One skill declares more required capabilities than the compiled bound.
    TooManyRequirements {
        /// Skill descriptor index.
        index: usize,
        /// Received requirement count.
        actual: usize,
    },
    /// One lifecycle enum value is unknown or unspecified.
    InvalidLifecycle {
        /// Descriptor index.
        index: usize,
    },
    /// One operating mode enum value is unknown or unspecified.
    InvalidMode {
        /// Descriptor index.
        index: usize,
    },
    /// A skill revision was zero.
    ZeroSkillRevision {
        /// Descriptor index.
        index: usize,
    },
    /// One skill descriptor failed domain validation.
    SkillDescriptor {
        /// Descriptor index.
        index: usize,
        /// Domain validation failure.
        error: kinetra_core::SkillDescriptorError,
    },
    /// The descriptor set failed canonical manifest validation.
    Manifest(CapabilityManifestError),
    /// The explicit descriptor set does not match its declared digest.
    DigestMismatch,
}

impl fmt::Display for DiscoveryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid capability discovery snapshot: {self:?}")
    }
}

impl Error for DiscoveryError {}

fn encode_lifecycle(value: LifecycleState) -> wire::LifecycleState {
    match value {
        LifecycleState::Created => wire::LifecycleState::Created,
        LifecycleState::Starting => wire::LifecycleState::Starting,
        LifecycleState::Running => wire::LifecycleState::Running,
        LifecycleState::Degraded => wire::LifecycleState::Degraded,
        LifecycleState::Failed => wire::LifecycleState::Failed,
        LifecycleState::Stopping => wire::LifecycleState::Stopping,
        LifecycleState::Stopped => wire::LifecycleState::Stopped,
    }
}

fn decode_lifecycle(value: i32) -> Result<LifecycleState, ()> {
    match wire::LifecycleState::try_from(value).map_err(|_| ())? {
        wire::LifecycleState::Created => Ok(LifecycleState::Created),
        wire::LifecycleState::Starting => Ok(LifecycleState::Starting),
        wire::LifecycleState::Running => Ok(LifecycleState::Running),
        wire::LifecycleState::Degraded => Ok(LifecycleState::Degraded),
        wire::LifecycleState::Failed => Ok(LifecycleState::Failed),
        wire::LifecycleState::Stopping => Ok(LifecycleState::Stopping),
        wire::LifecycleState::Stopped => Ok(LifecycleState::Stopped),
        wire::LifecycleState::Unspecified => Err(()),
    }
}

fn encode_mode(value: OperatingMode) -> wire::OperatingMode {
    match value {
        OperatingMode::Manual => wire::OperatingMode::Manual,
        OperatingMode::Assisted => wire::OperatingMode::Assisted,
        OperatingMode::Autonomous => wire::OperatingMode::Autonomous,
        OperatingMode::Maintenance => wire::OperatingMode::Maintenance,
        OperatingMode::EmergencyStopped => wire::OperatingMode::EmergencyStopped,
    }
}

fn decode_mode(value: i32) -> Result<OperatingMode, ()> {
    match wire::OperatingMode::try_from(value).map_err(|_| ())? {
        wire::OperatingMode::Manual => Ok(OperatingMode::Manual),
        wire::OperatingMode::Assisted => Ok(OperatingMode::Assisted),
        wire::OperatingMode::Autonomous => Ok(OperatingMode::Autonomous),
        wire::OperatingMode::Maintenance => Ok(OperatingMode::Maintenance),
        wire::OperatingMode::EmergencyStopped => Ok(OperatingMode::EmergencyStopped),
        wire::OperatingMode::Unspecified => Err(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> CapabilityManifestSnapshot {
        let capability = CapabilityDescriptor::new(
            CapabilityId::from_u128(4),
            DeviceId::from_u128(3),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            true,
        );
        let skill = SkillDescriptor::new(
            SkillId::from_u128(5),
            SkillRevision::new(1).expect("non-zero revision"),
            &[capability.capability_id()],
            SkillRequirementLimit::new(1).expect("non-zero requirement limit"),
            CancellationSupport::Supported,
        )
        .expect("valid skill");
        CapabilityManifestSnapshot::new(&[capability], &[skill]).expect("valid snapshot")
    }

    #[test]
    fn discovery_snapshot_round_trips_canonical_semantics() {
        let snapshot = fixture();
        let body = encode_discovery_snapshot(&snapshot);
        let decoded = decode_discovery_snapshot(&body).expect("round trip");

        assert_eq!(decoded, snapshot);
        assert_eq!(
            decoded.capabilities()[0].device_id(),
            DeviceId::from_u128(3)
        );
        assert_eq!(
            decoded.skills()[0].required_capabilities(),
            &[CapabilityId::from_u128(4)]
        );
    }

    #[test]
    fn discovery_snapshot_rejects_digest_substitution() {
        let snapshot = fixture();
        let mut body = encode_discovery_snapshot(&snapshot);
        body.capabilities[0].required_mode = wire::OperatingMode::Assisted as i32;

        assert_eq!(
            decode_discovery_snapshot(&body),
            Err(DiscoveryError::DigestMismatch)
        );
    }

    #[test]
    fn discovery_snapshot_rejects_malformed_identity_before_manifest() {
        let snapshot = fixture();
        let mut body = encode_discovery_snapshot(&snapshot);
        body.skills[0].skill_id.pop();

        assert!(matches!(
            decode_discovery_snapshot(&body),
            Err(DiscoveryError::SkillIdLength {
                index: 0,
                actual: 15
            })
        ));
    }
}
