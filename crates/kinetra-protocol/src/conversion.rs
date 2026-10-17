use std::{error::Error, fmt};

use kinetra_core::{
    CancellationSupport, CapabilityDescriptor, CapabilityId, LifecycleState, OperatingMode,
    SkillDescriptor, SkillId,
};
use sha2::{Digest, Sha256};

/// Maximum UTF-8 byte length of a role or build identifier.
pub const MAX_LABEL_LEN: usize = 128;

/// Maximum capability descriptors in one V1 worker capability manifest.
pub const MAX_CAPABILITY_MANIFEST_CAPABILITIES: usize = 64;
/// Maximum skill descriptors in one V1 worker capability manifest.
pub const MAX_CAPABILITY_MANIFEST_SKILLS: usize = 64;
/// Maximum required capabilities encoded for one V1 skill descriptor.
pub const MAX_CAPABILITY_MANIFEST_REQUIREMENTS: usize = 16;

/// SHA-256 identity of one canonical worker capability manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CapabilityDigest([u8; 32]);

impl CapabilityDigest {
    /// Wraps an exact 256-bit digest received from a trusted configuration or wire boundary.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Returns the exact digest bytes.
    #[must_use]
    pub const fn into_bytes(self) -> [u8; 32] {
        self.0
    }
}

/// Validated, deterministically ordered identity for a worker's exposed semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapabilityManifest {
    digest: CapabilityDigest,
}

/// Bounded, canonical capability and skill descriptors suitable for discovery.
///
/// The snapshot is deliberately separate from [`CapabilityManifest`]: the
/// digest is the compact identity used during the handshake, while this value
/// is the explicit semantic surface an Agent may inspect after the handshake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityManifestSnapshot {
    capabilities: Box<[CapabilityDescriptor]>,
    digest: CapabilityDigest,
    skills: Box<[SkillDescriptor]>,
}

impl CapabilityManifestSnapshot {
    /// Validates and stores a deterministic, bounded discovery snapshot.
    ///
    /// # Errors
    ///
    /// Returns [`CapabilityManifestError`] when the descriptor set is not a
    /// coherent bounded manifest.
    pub fn new(
        capabilities: &[CapabilityDescriptor],
        skills: &[SkillDescriptor],
    ) -> Result<Self, CapabilityManifestError> {
        let manifest = CapabilityManifest::new(capabilities, skills)?;
        let mut capabilities = capabilities.to_vec();
        capabilities.sort_unstable_by_key(|descriptor| descriptor.capability_id());
        let mut skills = skills.to_vec();
        skills.sort_unstable_by_key(SkillDescriptor::skill_id);
        Ok(Self {
            capabilities: capabilities.into_boxed_slice(),
            digest: manifest.digest,
            skills: skills.into_boxed_slice(),
        })
    }

    /// Returns the canonical manifest digest.
    #[must_use]
    pub const fn digest(&self) -> CapabilityDigest {
        self.digest
    }

    /// Returns capabilities in canonical identity order.
    #[must_use]
    pub fn capabilities(&self) -> &[CapabilityDescriptor] {
        &self.capabilities
    }

    /// Returns skills in canonical identity order.
    #[must_use]
    pub fn skills(&self) -> &[SkillDescriptor] {
        &self.skills
    }
}

impl CapabilityManifest {
    /// Validates and hashes bounded capability and skill descriptors.
    ///
    /// Input order does not affect the digest. Duplicate identities, excessive
    /// counts, excessive skill requirements, and unknown skill dependencies are
    /// rejected before an identity is produced.
    ///
    /// # Errors
    ///
    /// Returns [`CapabilityManifestError`] when the descriptor set is not a
    /// bounded, internally coherent discovery snapshot.
    pub fn new(
        capabilities: &[CapabilityDescriptor],
        skills: &[SkillDescriptor],
    ) -> Result<Self, CapabilityManifestError> {
        if capabilities.len() > MAX_CAPABILITY_MANIFEST_CAPABILITIES {
            return Err(CapabilityManifestError::TooManyCapabilities {
                actual: capabilities.len(),
                maximum: MAX_CAPABILITY_MANIFEST_CAPABILITIES,
            });
        }
        if skills.len() > MAX_CAPABILITY_MANIFEST_SKILLS {
            return Err(CapabilityManifestError::TooManySkills {
                actual: skills.len(),
                maximum: MAX_CAPABILITY_MANIFEST_SKILLS,
            });
        }
        for skill in skills {
            if skill.required_capabilities().len() > MAX_CAPABILITY_MANIFEST_REQUIREMENTS {
                return Err(CapabilityManifestError::TooManyRequirements {
                    skill_id: skill.skill_id(),
                    actual: skill.required_capabilities().len(),
                    maximum: MAX_CAPABILITY_MANIFEST_REQUIREMENTS,
                });
            }
        }
        let mut capabilities = capabilities.to_vec();
        capabilities.sort_unstable_by_key(|descriptor| descriptor.capability_id());
        if let Some(duplicate) = capabilities.windows(2).find_map(|pair| {
            (pair[0].capability_id() == pair[1].capability_id()).then_some(pair[0].capability_id())
        }) {
            return Err(CapabilityManifestError::DuplicateCapability(duplicate));
        }
        let mut skills = skills.to_vec();
        skills.sort_unstable_by_key(SkillDescriptor::skill_id);
        if let Some(duplicate) = skills.windows(2).find_map(|pair| {
            (pair[0].skill_id() == pair[1].skill_id()).then_some(pair[0].skill_id())
        }) {
            return Err(CapabilityManifestError::DuplicateSkill(duplicate));
        }
        for skill in &skills {
            if let Some(unknown) = skill
                .required_capabilities()
                .iter()
                .copied()
                .find(|required| {
                    capabilities
                        .binary_search_by_key(required, |descriptor| descriptor.capability_id())
                        .is_err()
                })
            {
                return Err(CapabilityManifestError::UnknownCapabilityDependency {
                    skill_id: skill.skill_id(),
                    capability_id: unknown,
                });
            }
        }
        Ok(Self {
            digest: hash_capability_manifest(&capabilities, &skills),
        })
    }

    /// Returns the canonical V1 capability-manifest digest.
    #[must_use]
    pub const fn digest(self) -> CapabilityDigest {
        self.digest
    }
}

/// Invalid bounded canonical capability manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapabilityManifestError {
    /// The snapshot contains too many capability descriptors.
    TooManyCapabilities {
        /// Submitted descriptor count.
        actual: usize,
        /// Compiled V1 maximum.
        maximum: usize,
    },
    /// The snapshot contains too many skill descriptors.
    TooManySkills {
        /// Submitted descriptor count.
        actual: usize,
        /// Compiled V1 maximum.
        maximum: usize,
    },
    /// The same capability identity occurs more than once.
    DuplicateCapability(CapabilityId),
    /// The same skill identity occurs more than once.
    DuplicateSkill(SkillId),
    /// One skill declares too many capability requirements.
    TooManyRequirements {
        /// Skill whose requirements exceeded the bound.
        skill_id: SkillId,
        /// Submitted requirement count.
        actual: usize,
        /// Compiled V1 maximum.
        maximum: usize,
    },
    /// A skill depends on a capability absent from the same snapshot.
    UnknownCapabilityDependency {
        /// Skill containing the invalid dependency.
        skill_id: SkillId,
        /// Missing capability identity.
        capability_id: CapabilityId,
    },
}

impl fmt::Display for CapabilityManifestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid capability manifest: {self:?}")
    }
}

impl Error for CapabilityManifestError {}

/// Canonical, explicitly ordered handshake configuration manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandshakeManifest {
    role: String,
    build: String,
    invocation_budget: u16,
    event_capacity: u16,
}

impl HandshakeManifest {
    /// Validates a bounded handshake manifest.
    ///
    /// # Errors
    ///
    /// Rejects empty/oversized labels, zero capacities, or a capacity product
    /// above the supplied compiled evidence maximum.
    pub fn new(
        role: impl Into<String>,
        build: impl Into<String>,
        invocation_budget: u16,
        event_capacity: u16,
        compiled_evidence_max: usize,
    ) -> Result<Self, ManifestError> {
        let role = role.into();
        let build = build.into();
        validate_label(&role)?;
        validate_label(&build)?;
        if invocation_budget == 0 || event_capacity == 0 {
            return Err(ManifestError::ZeroCapacity);
        }
        let total = usize::from(invocation_budget)
            .checked_mul(usize::from(event_capacity))
            .ok_or(ManifestError::CapacityOverflow)?;
        if total > compiled_evidence_max {
            return Err(ManifestError::EvidenceCapacity {
                requested: total,
                maximum: compiled_evidence_max,
            });
        }
        Ok(Self {
            role,
            build,
            invocation_budget,
            event_capacity,
        })
    }

    /// Returns SHA-256 over the canonical V1 manifest, never Protobuf bytes.
    #[must_use]
    pub fn digest(&self) -> [u8; 32] {
        let mut digest = Sha256::new();
        digest.update(b"kinetra-handshake-manifest-v1\0");
        update_length_prefixed(&mut digest, self.role.as_bytes());
        update_length_prefixed(&mut digest, self.build.as_bytes());
        digest.update(self.invocation_budget.to_be_bytes());
        digest.update(self.event_capacity.to_be_bytes());
        digest.finalize().into()
    }

    /// Returns the bounded runtime role.
    #[must_use]
    pub fn role(&self) -> &str {
        &self.role
    }

    /// Returns the bounded worker build identifier.
    #[must_use]
    pub fn build(&self) -> &str {
        &self.build
    }

    /// Returns the finite generation invocation budget.
    #[must_use]
    pub const fn invocation_budget(&self) -> u16 {
        self.invocation_budget
    }

    /// Returns the per-invocation evidence capacity.
    #[must_use]
    pub const fn event_capacity(&self) -> u16 {
        self.event_capacity
    }
}

/// Invalid bounded canonical manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestError {
    /// A role or build label was empty.
    EmptyLabel,
    /// A role or build label exceeded its byte bound.
    LabelTooLong(usize),
    /// Invocation or event capacity was zero.
    ZeroCapacity,
    /// Capacity multiplication overflowed.
    CapacityOverflow,
    /// Requested evidence storage exceeded the compiled maximum.
    EvidenceCapacity {
        /// Checked invocation-budget and event-capacity product.
        requested: usize,
        /// Compiled parent evidence-store maximum.
        maximum: usize,
    },
}

impl fmt::Display for ManifestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid handshake manifest: {self:?}")
    }
}

impl Error for ManifestError {}

fn validate_label(value: &str) -> Result<(), ManifestError> {
    if value.is_empty() {
        return Err(ManifestError::EmptyLabel);
    }
    if value.len() > MAX_LABEL_LEN {
        return Err(ManifestError::LabelTooLong(value.len()));
    }
    Ok(())
}

fn update_length_prefixed(digest: &mut Sha256, value: &[u8]) {
    digest.update(
        u32::try_from(value.len())
            .expect("bounded label length")
            .to_be_bytes(),
    );
    digest.update(value);
}

fn hash_capability_manifest(
    capabilities: &[CapabilityDescriptor],
    skills: &[SkillDescriptor],
) -> CapabilityDigest {
    let mut digest = Sha256::new();
    digest.update(b"kinetra-capability-manifest-v1\0");
    digest.update(
        u16::try_from(capabilities.len())
            .expect("validated capability count fits u16")
            .to_be_bytes(),
    );
    for descriptor in capabilities {
        digest.update(descriptor.capability_id().as_u128().to_be_bytes());
        digest.update(descriptor.device_id().as_u128().to_be_bytes());
        digest.update([lifecycle_tag(descriptor.required_lifecycle())]);
        digest.update([operating_mode_tag(descriptor.required_mode())]);
        digest.update([u8::from(descriptor.requires_configuration())]);
    }
    digest.update(
        u16::try_from(skills.len())
            .expect("validated skill count fits u16")
            .to_be_bytes(),
    );
    for descriptor in skills {
        digest.update(descriptor.skill_id().as_u128().to_be_bytes());
        digest.update(descriptor.revision().get().to_be_bytes());
        digest.update([cancellation_tag(descriptor.cancellation_support())]);
        digest.update(
            u16::try_from(descriptor.required_capabilities().len())
                .expect("validated requirement count fits u16")
                .to_be_bytes(),
        );
        for capability_id in descriptor.required_capabilities() {
            digest.update(capability_id.as_u128().to_be_bytes());
        }
    }
    CapabilityDigest::from_bytes(digest.finalize().into())
}

const fn lifecycle_tag(state: LifecycleState) -> u8 {
    match state {
        LifecycleState::Created => 1,
        LifecycleState::Starting => 2,
        LifecycleState::Running => 3,
        LifecycleState::Degraded => 4,
        LifecycleState::Failed => 5,
        LifecycleState::Stopping => 6,
        LifecycleState::Stopped => 7,
    }
}

const fn operating_mode_tag(mode: OperatingMode) -> u8 {
    match mode {
        OperatingMode::Manual => 1,
        OperatingMode::Assisted => 2,
        OperatingMode::Autonomous => 3,
        OperatingMode::Maintenance => 4,
        OperatingMode::EmergencyStopped => 5,
    }
}

const fn cancellation_tag(support: CancellationSupport) -> u8 {
    match support {
        CancellationSupport::Unsupported => 1,
        CancellationSupport::Supported => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_core::{DeviceId, SkillRequirementLimit, SkillRevision};

    fn capability(id: u128, device: u128) -> CapabilityDescriptor {
        CapabilityDescriptor::new(
            CapabilityId::from_u128(id),
            DeviceId::from_u128(device),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            true,
        )
    }

    fn skill(id: u128, requirements: &[CapabilityId]) -> SkillDescriptor {
        SkillDescriptor::new(
            SkillId::from_u128(id),
            SkillRevision::new(1).expect("non-zero fixture revision"),
            requirements,
            SkillRequirementLimit::new(requirements.len().max(1))
                .expect("non-zero fixture requirement limit"),
            CancellationSupport::Supported,
        )
        .expect("bounded fixture skill")
    }

    #[test]
    fn capability_manifest_is_order_independent_and_semantically_sensitive() {
        let first = capability(1, 11);
        let second = capability(2, 12);
        let first_skill = skill(3, &[first.capability_id()]);
        let second_skill = skill(4, &[second.capability_id()]);
        let canonical = CapabilityManifest::new(
            &[first, second],
            &[first_skill.clone(), second_skill.clone()],
        )
        .expect("canonical manifest")
        .digest();
        let reordered = CapabilityManifest::new(&[second, first], &[second_skill, first_skill])
            .expect("reordered manifest")
            .digest();
        let changed = CapabilityManifest::new(
            &[
                first,
                CapabilityDescriptor::new(
                    second.capability_id(),
                    second.device_id(),
                    LifecycleState::Running,
                    OperatingMode::Assisted,
                    true,
                ),
            ],
            &[
                skill(3, &[first.capability_id()]),
                skill(4, &[second.capability_id()]),
            ],
        )
        .expect("changed manifest")
        .digest();

        assert_eq!(canonical, reordered);
        assert_ne!(canonical, changed);
    }

    #[test]
    fn deterministic_worker_capability_manifest_has_a_known_canonical_digest() {
        let capability = capability(4, 3);
        let digest =
            CapabilityManifest::new(&[capability], &[skill(5, &[capability.capability_id()])])
                .expect("deterministic worker capability manifest")
                .digest();

        assert_eq!(
            digest.into_bytes(),
            [
                0xaf, 0x25, 0xcb, 0x16, 0x18, 0xc8, 0xf9, 0xc3, 0x93, 0xd1, 0x13, 0xe1, 0x1e, 0xbc,
                0x5a, 0xff, 0x58, 0x08, 0x5f, 0xd8, 0xa3, 0xfc, 0x97, 0x2f, 0x05, 0x4f, 0x4a, 0x62,
                0x44, 0x80, 0xea, 0x40,
            ]
        );
    }

    #[test]
    fn capability_manifest_rejects_duplicate_and_unknown_identity() {
        let descriptor = capability(1, 11);
        assert_eq!(
            CapabilityManifest::new(&[descriptor, descriptor], &[]),
            Err(CapabilityManifestError::DuplicateCapability(
                descriptor.capability_id()
            ))
        );
        let missing = CapabilityId::from_u128(99);
        assert_eq!(
            CapabilityManifest::new(&[descriptor], &[skill(3, &[missing])]),
            Err(CapabilityManifestError::UnknownCapabilityDependency {
                skill_id: SkillId::from_u128(3),
                capability_id: missing,
            })
        );
        let duplicate_skill = skill(3, &[descriptor.capability_id()]);
        assert_eq!(
            CapabilityManifest::new(&[descriptor], &[duplicate_skill.clone(), duplicate_skill]),
            Err(CapabilityManifestError::DuplicateSkill(SkillId::from_u128(
                3
            )))
        );
    }

    #[test]
    fn capability_manifest_enforces_exact_collection_bounds() {
        let exact: Vec<_> = (0..MAX_CAPABILITY_MANIFEST_CAPABILITIES)
            .map(|index| {
                capability(
                    u128::try_from(index + 1).expect("bounded index"),
                    u128::try_from(index + 101).expect("bounded index"),
                )
            })
            .collect();
        assert!(CapabilityManifest::new(&exact, &[]).is_ok());
        let mut oversized = exact;
        oversized.push(capability(1000, 2000));
        assert_eq!(
            CapabilityManifest::new(&oversized, &[]),
            Err(CapabilityManifestError::TooManyCapabilities {
                actual: MAX_CAPABILITY_MANIFEST_CAPABILITIES + 1,
                maximum: MAX_CAPABILITY_MANIFEST_CAPABILITIES,
            })
        );

        let only_capability = capability(1, 11);
        let exact_skills: Vec<_> = (0..MAX_CAPABILITY_MANIFEST_SKILLS)
            .map(|index| {
                skill(
                    u128::try_from(index + 1).expect("bounded index"),
                    &[only_capability.capability_id()],
                )
            })
            .collect();
        assert!(CapabilityManifest::new(&[only_capability], &exact_skills).is_ok());
        let mut oversized_skills = exact_skills;
        oversized_skills.push(skill(1000, &[only_capability.capability_id()]));
        assert_eq!(
            CapabilityManifest::new(&[only_capability], &oversized_skills),
            Err(CapabilityManifestError::TooManySkills {
                actual: MAX_CAPABILITY_MANIFEST_SKILLS + 1,
                maximum: MAX_CAPABILITY_MANIFEST_SKILLS,
            })
        );

        let requirement_capabilities: Vec<_> = (0..=MAX_CAPABILITY_MANIFEST_REQUIREMENTS)
            .map(|index| {
                capability(
                    u128::try_from(index + 1).expect("bounded index"),
                    u128::try_from(index + 101).expect("bounded index"),
                )
            })
            .collect();
        let requirement_ids: Vec<_> = requirement_capabilities
            .iter()
            .map(|descriptor| descriptor.capability_id())
            .collect();
        assert!(
            CapabilityManifest::new(
                &requirement_capabilities[..MAX_CAPABILITY_MANIFEST_REQUIREMENTS],
                &[skill(
                    2000,
                    &requirement_ids[..MAX_CAPABILITY_MANIFEST_REQUIREMENTS]
                )],
            )
            .is_ok()
        );
        assert_eq!(
            CapabilityManifest::new(&requirement_capabilities, &[skill(2000, &requirement_ids)],),
            Err(CapabilityManifestError::TooManyRequirements {
                skill_id: SkillId::from_u128(2000),
                actual: MAX_CAPABILITY_MANIFEST_REQUIREMENTS + 1,
                maximum: MAX_CAPABILITY_MANIFEST_REQUIREMENTS,
            })
        );
    }

    #[test]
    fn evidence_product_is_checked_against_compiled_store() {
        assert_eq!(
            HandshakeManifest::new("role", "build", 2, 4, 7),
            Err(ManifestError::EvidenceCapacity {
                requested: 8,
                maximum: 7,
            })
        );
    }

    #[test]
    fn evidence_product_accepts_the_exact_compiled_limit() {
        let maximum = usize::from(u16::MAX) * usize::from(u16::MAX);
        let manifest = HandshakeManifest::new("role", "build", u16::MAX, u16::MAX, maximum)
            .expect("exact compiled evidence limit");

        assert_eq!(manifest.invocation_budget(), u16::MAX);
        assert_eq!(manifest.event_capacity(), u16::MAX);
    }

    #[test]
    fn either_zero_capacity_is_rejected_before_manifest_creation() {
        for (invocations, events) in [(0, 1), (1, 0), (0, 0)] {
            assert_eq!(
                HandshakeManifest::new("role", "build", invocations, events, 1),
                Err(ManifestError::ZeroCapacity)
            );
        }
    }

    #[test]
    fn canonical_digest_changes_when_a_bound_field_changes() {
        let first = HandshakeManifest::new("role", "build", 1, 4, 4)
            .expect("manifest")
            .digest();
        let second = HandshakeManifest::new("role", "build", 1, 5, 5)
            .expect("manifest")
            .digest();
        assert_ne!(first, second);
    }
}
