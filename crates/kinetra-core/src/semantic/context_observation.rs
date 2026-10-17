//! Immutable observation assessments; no conversion, provider or device handle.
use super::ContextContractError;
use crate::{
    BulkDataDescriptor, CapabilityAvailability, CapabilityStatus, CapabilityUnavailableReason,
    FrameId, GripperObservation, JointObservation, LifecycleState, MotionObservation,
    OperatingMode, StateSnapshot, Timestamp, WorldEntityConfidence, WorldEntitySelection,
    WorldSceneRevision,
};

/// Time assessment at original context assembly; reading cannot refresh it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextTemporalStatus {
    /// Observation precedes assembly and has not reached exclusive expiry.
    Current,
    /// Assembly reached the original exclusive deadline.
    Expired,
    /// Incomparable original clock/epoch; never inferred fresh.
    UnknownClock,
    /// Original observation lies after assembly.
    Future,
}
impl ContextTemporalStatus {
    /// Classifies original metadata without translating clocks or changing timestamps.
    #[must_use]
    pub fn assess(observed: Timestamp, until: Timestamp, at: Timestamp) -> Self {
        if observed.domain() != at.domain() || until.domain() != at.domain() {
            Self::UnknownClock
        } else if observed.as_nanos() > at.as_nanos() {
            Self::Future
        } else if at.as_nanos() >= until.as_nanos() {
            Self::Expired
        } else {
            Self::Current
        }
    }
}
/// Frame assessment. No context operation transforms coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextFrameStatus {
    /// Original geometry already uses the commissioned control frame.
    SameFrame,
    /// A different frame requires independently recorded calibration/transform.
    UnknownTransform,
}
/// Confidence assessment retains the original numeric confidence separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextConfidenceStatus {
    /// Meets the independently selected threshold.
    Sufficient,
    /// Below the threshold; not silently removed or treated as reliable.
    Low,
}
/// Original scene revision assessment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextSceneStatus {
    /// Selection belongs to the trusted current scene revision.
    Matching,
    /// Selection belongs to a different scene; geometry remains historical.
    Changed,
}
/// One unchanged World selection plus all independent uncertainty dimensions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContextWorldEntity {
    selection: WorldEntitySelection,
    temporal: ContextTemporalStatus,
    frame: ContextFrameStatus,
    confidence: ContextConfidenceStatus,
    scene: ContextSceneStatus,
}
impl ContextWorldEntity {
    /// Retains original metadata, classifying rather than repairing uncertain data.
    /// # Errors
    /// Rejects reserved entity/source/frame/version identities.
    pub fn assess(
        selection: WorldEntitySelection,
        frame: FrameId,
        threshold: WorldEntityConfidence,
        revision: WorldSceneRevision,
        at: Timestamp,
    ) -> Result<Self, ContextContractError> {
        let r = selection.record();
        if r.entity_id().as_u128() == 0
            || r.source().as_u128() == 0
            || r.geometry().frame().as_u128() == 0
            || r.version().get() == 0
            || frame.as_u128() == 0
        {
            return Err(ContextContractError::InvalidIdentity);
        }
        Ok(Self {
            selection,
            temporal: ContextTemporalStatus::assess(r.observed_at(), r.valid_until(), at),
            frame: if r.geometry().frame() == frame {
                ContextFrameStatus::SameFrame
            } else {
                ContextFrameStatus::UnknownTransform
            },
            confidence: if r.confidence().get() >= threshold.get() {
                ContextConfidenceStatus::Sufficient
            } else {
                ContextConfidenceStatus::Low
            },
            scene: if selection.scene_revision() == revision {
                ContextSceneStatus::Matching
            } else {
                ContextSceneStatus::Changed
            },
        })
    }
    /// Original selection, never transformed or retimestamped.
    #[must_use]
    pub const fn selection(self) -> WorldEntitySelection {
        self.selection
    }
    /// Original time assessment.
    #[must_use]
    pub const fn temporal(self) -> ContextTemporalStatus {
        self.temporal
    }
    /// Explicit coordinate uncertainty.
    #[must_use]
    pub const fn frame(self) -> ContextFrameStatus {
        self.frame
    }
    /// Explicit confidence uncertainty.
    #[must_use]
    pub const fn confidence(self) -> ContextConfidenceStatus {
        self.confidence
    }
    /// Original scene assessment.
    #[must_use]
    pub const fn scene(self) -> ContextSceneStatus {
        self.scene
    }
    /// Whether every supplied observation dimension is usable at original assembly.
    /// This is not current authorization or permission to move.
    #[must_use]
    pub fn is_current(self) -> bool {
        self.temporal == ContextTemporalStatus::Current
            && self.frame == ContextFrameStatus::SameFrame
            && self.confidence == ContextConfidenceStatus::Sufficient
            && self.scene == ContextSceneStatus::Matching
    }
}
/// Bounded scalar robot feedback. No image/audio/tensor bytes are representable.
#[derive(Debug, Clone, PartialEq)]
pub enum ContextRobotState {
    /// Timestamped planar feedback.
    Motion(StateSnapshot<MotionObservation>),
    /// Timestamped single-joint feedback.
    Joint(StateSnapshot<JointObservation>),
    /// Timestamped gripper feedback.
    Gripper(StateSnapshot<GripperObservation>),
}
impl ContextRobotState {
    /// Preserves source/version/time and classifies freshness at original assembly.
    /// # Errors
    /// Rejects zero provenance or inconsistent observation metadata/frames.
    pub fn assess(&self, at: Timestamp) -> Result<ContextTemporalStatus, ContextContractError> {
        macro_rules! validate {
            ($s:expr) => {{
                let s = $s;
                if s.source().as_u128() == 0
                    || s.version().get() == 0
                    || s.state().device_id().as_u128() == 0
                    || s.state().observed_at() != s.observed_at()
                {
                    return Err(ContextContractError::InvalidIdentity);
                }
                ContextTemporalStatus::assess(s.observed_at(), s.valid_until(), at)
            }};
        }
        Ok(match self {
            Self::Motion(s) => {
                if s.state().pose().frame().as_u128() == 0
                    || s.state().velocity().frame().as_u128() == 0
                {
                    return Err(ContextContractError::InvalidIdentity);
                }
                validate!(s)
            }
            Self::Joint(s) => validate!(s),
            Self::Gripper(s) => validate!(s),
        })
    }
}
/// Configuration requirement for model-facing discovery; no device address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextConfigurationRequirement {
    /// Explicit local configuration is required.
    Required,
    /// Configuration is optional for this capability.
    Optional,
}
/// Capability assessment at original assembly, independent of authority and safety.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextCapabilityStatus {
    /// Local capability evidence was available at original assembly.
    Available,
    /// Local capability was unavailable for its original reason.
    Unavailable(CapabilityUnavailableReason),
    /// Original capability evidence has expired.
    Expired,
    /// Original evaluation clock cannot be compared.
    UnknownClock,
    /// Original evaluation is in the future.
    Future,
}
/// Device-free requirements and unchanged original availability evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextCapability {
    availability: CapabilityAvailability,
    lifecycle: LifecycleState,
    mode: OperatingMode,
    configuration: ContextConfigurationRequirement,
}
impl ContextCapability {
    /// Retains independently discovered requirements; proves no current authority.
    /// # Errors
    /// Rejects a reserved capability identity.
    pub fn new(
        availability: CapabilityAvailability,
        lifecycle: LifecycleState,
        mode: OperatingMode,
        configuration: ContextConfigurationRequirement,
    ) -> Result<Self, ContextContractError> {
        if availability.capability_id().as_u128() == 0 {
            return Err(ContextContractError::InvalidIdentity);
        }
        Ok(Self {
            availability,
            lifecycle,
            mode,
            configuration,
        })
    }
    /// Original timestamped evaluation and constraints; no actuator handle.
    #[must_use]
    pub const fn availability(self) -> CapabilityAvailability {
        self.availability
    }
    /// Required lifecycle.
    #[must_use]
    pub const fn required_lifecycle(self) -> LifecycleState {
        self.lifecycle
    }
    /// Required operating mode.
    #[must_use]
    pub const fn required_mode(self) -> OperatingMode {
        self.mode
    }
    /// Required local configuration.
    #[must_use]
    pub const fn configuration(self) -> ContextConfigurationRequirement {
        self.configuration
    }
    /// Conservative assessment without replacing original evaluation time.
    #[must_use]
    pub fn status_at(self, at: Timestamp) -> ContextCapabilityStatus {
        let a = self.availability;
        if a.evaluated_at().domain() != at.domain() {
            return ContextCapabilityStatus::UnknownClock;
        }
        if a.evaluated_at().as_nanos() > at.as_nanos() {
            return ContextCapabilityStatus::Future;
        }
        let Some(e) = a.evidence() else {
            return ContextCapabilityStatus::Unavailable(
                CapabilityUnavailableReason::UnknownCapability,
            );
        };
        if ContextTemporalStatus::assess(e.health().observed_at(), e.valid_until(), at)
            != ContextTemporalStatus::Current
        {
            return ContextCapabilityStatus::Expired;
        }
        match a.status() {
            CapabilityStatus::Unavailable(r) => ContextCapabilityStatus::Unavailable(r),
            CapabilityStatus::Available if e.lifecycle() != self.lifecycle => {
                ContextCapabilityStatus::Unavailable(
                    CapabilityUnavailableReason::InvalidLifecycleState,
                )
            }
            CapabilityStatus::Available if e.operating_mode() != self.mode => {
                ContextCapabilityStatus::Unavailable(
                    CapabilityUnavailableReason::OperatingModeRestriction,
                )
            }
            CapabilityStatus::Available
                if self.configuration == ContextConfigurationRequirement::Required
                    && e.configuration_revision().is_none() =>
            {
                ContextCapabilityStatus::Unavailable(
                    CapabilityUnavailableReason::MissingConfiguration,
                )
            }
            CapabilityStatus::Available => ContextCapabilityStatus::Available,
        }
    }
}
/// Bulk sensor metadata assessment; the payload stays behind its original handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextBulkReference {
    descriptor: BulkDataDescriptor,
    temporal: ContextTemporalStatus,
}
impl ContextBulkReference {
    /// Copies only bounded metadata, never the referenced bytes or declared length.
    /// # Errors
    /// Rejects reserved source/version identities.
    pub fn assess(
        descriptor: BulkDataDescriptor,
        at: Timestamp,
    ) -> Result<Self, ContextContractError> {
        if descriptor.source().as_u128() == 0 || descriptor.state_version().get() == 0 {
            return Err(ContextContractError::InvalidIdentity);
        }
        Ok(Self {
            descriptor,
            temporal: ContextTemporalStatus::assess(
                descriptor.observed_at(),
                descriptor.valid_until(),
                at,
            ),
        })
    }
    /// Original bounded descriptor, without payload access.
    #[must_use]
    pub const fn descriptor(self) -> BulkDataDescriptor {
        self.descriptor
    }
    /// Assessment at original assembly.
    #[must_use]
    pub const fn temporal(self) -> ContextTemporalStatus {
        self.temporal
    }
}
