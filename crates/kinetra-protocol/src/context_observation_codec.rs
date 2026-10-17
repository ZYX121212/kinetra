//! Scalar feedback, device-free discovery and metadata-only sensor DTOs.
use super::{Error, Time};
use crate::{evidence, evidence_enum as enums, gripper_evidence, wire};
use kinetra_core::{
    BulkDataDescriptor, BulkDataDigest, BulkDataHandle, BulkDataKind, BulkDataSchemaRevision,
    BulkDataShape, CapabilityAvailability, CapabilityEvidence, CapabilityId, CapabilityStatus,
    CapabilityUnavailableReason, ConfigurationRevision, ContextCapability,
    ContextConfigurationRequirement, ContextRobotState, DeviceId, DeviceObservation, FrameId,
    Health, JointAngle, JointCurrent, JointObservation, JointVelocity, StateSnapshot,
    StateSourceId, StateVersion,
};
use prost::Message;
use serde::{Deserialize, Serialize};
fn invalid<T>(_: T) -> Error {
    Error::Invalid
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Robot {
    kind: u8,
    observation: Vec<u8>,
    joint: Option<[u64; 3]>,
    device: Option<[u8; 16]>,
    version: u64,
    source: [u8; 16],
    observed: Time,
    until: Time,
}
impl From<&ContextRobotState> for Robot {
    fn from(r: &ContextRobotState) -> Self {
        macro_rules! common {
            ($s:expr,$kind:expr,$observation:expr,$joint:expr,$device:expr) => {
                Self {
                    kind: $kind,
                    observation: $observation,
                    joint: $joint,
                    device: $device,
                    version: $s.version().get(),
                    source: $s.source().as_u128().to_be_bytes(),
                    observed: $s.observed_at().into(),
                    until: $s.valid_until().into(),
                }
            };
        }
        match r {
            ContextRobotState::Motion(s) => common!(
                s,
                0,
                evidence::encode_observation(*s.state()).encode_to_vec(),
                None,
                None
            ),
            ContextRobotState::Joint(s) => common!(
                s,
                1,
                Vec::new(),
                Some([
                    s.state().position().radians().to_bits(),
                    s.state().velocity().radians_per_second().to_bits(),
                    s.state().current().amperes().to_bits()
                ]),
                Some(s.state().device_id().as_u128().to_be_bytes())
            ),
            ContextRobotState::Gripper(s) => common!(
                s,
                2,
                gripper_evidence::encode_gripper_observation(*s.state()).encode_to_vec(),
                None,
                None
            ),
        }
    }
}
impl Robot {
    pub(super) fn domain(self) -> Result<ContextRobotState, Error> {
        let observed = self.observed.domain()?;
        let until = self.until.domain()?;
        let source = StateSourceId::from_u128(u128::from_be_bytes(self.source));
        let version = StateVersion::new(self.version);
        macro_rules! snapshot {
            ($value:expr,$kind:ident) => {
                ContextRobotState::$kind(
                    StateSnapshot::new($value, version, source, observed, until)
                        .map_err(invalid)?,
                )
            };
        }
        Ok(match self.kind {
            0 if self.joint.is_none() && self.device.is_none() => snapshot!(
                evidence::decode_observation(
                    wire::MotionObservation::decode(self.observation.as_slice())
                        .map_err(invalid)?
                )
                .map_err(invalid)?,
                Motion
            ),
            1 if self.observation.is_empty() => {
                let [position, velocity, current] = self.joint.ok_or(Error::Invalid)?;
                let device =
                    DeviceId::from_u128(u128::from_be_bytes(self.device.ok_or(Error::Invalid)?));
                snapshot!(
                    JointObservation::new(
                        device,
                        observed,
                        JointAngle::new(f64::from_bits(position)).map_err(invalid)?,
                        JointVelocity::new(f64::from_bits(velocity)).map_err(invalid)?,
                        JointCurrent::new(f64::from_bits(current)).map_err(invalid)?
                    ),
                    Joint
                )
            }
            2 if self.joint.is_none() && self.device.is_none() => snapshot!(
                gripper_evidence::decode_gripper_observation(
                    wire::GripperObservation::decode(self.observation.as_slice())
                        .map_err(invalid)?
                )
                .map_err(invalid)?,
                Gripper
            ),
            _ => return Err(Error::Invalid),
        })
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LocalEvidence {
    health: i32,
    health_at: Time,
    lifecycle: i32,
    mode: i32,
    configuration: Option<u64>,
    until: Time,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Capability {
    id: [u8; 16],
    at: Time,
    status: u8,
    evidence: Option<LocalEvidence>,
    lifecycle: i32,
    mode: i32,
    configuration: bool,
}
fn status_code(status: CapabilityStatus) -> u8 {
    match status {
        CapabilityStatus::Available => 0,
        CapabilityStatus::Unavailable(reason) => match reason {
            CapabilityUnavailableReason::UnknownCapability => 1,
            CapabilityUnavailableReason::UnhealthyDevice => 2,
            CapabilityUnavailableReason::InvalidLifecycleState => 3,
            CapabilityUnavailableReason::OperatingModeRestriction => 4,
            CapabilityUnavailableReason::MissingConfiguration => 5,
            CapabilityUnavailableReason::StaleEvidence => 6,
        },
    }
}
fn status_domain(code: u8) -> Result<CapabilityStatus, Error> {
    Ok(match code {
        0 => CapabilityStatus::Available,
        1 => CapabilityStatus::Unavailable(CapabilityUnavailableReason::UnknownCapability),
        2 => CapabilityStatus::Unavailable(CapabilityUnavailableReason::UnhealthyDevice),
        3 => CapabilityStatus::Unavailable(CapabilityUnavailableReason::InvalidLifecycleState),
        4 => CapabilityStatus::Unavailable(CapabilityUnavailableReason::OperatingModeRestriction),
        5 => CapabilityStatus::Unavailable(CapabilityUnavailableReason::MissingConfiguration),
        6 => CapabilityStatus::Unavailable(CapabilityUnavailableReason::StaleEvidence),
        _ => return Err(Error::Invalid),
    })
}
impl From<ContextCapability> for Capability {
    fn from(c: ContextCapability) -> Self {
        let a = c.availability();
        Self {
            id: a.capability_id().as_u128().to_be_bytes(),
            at: a.evaluated_at().into(),
            status: status_code(a.status()),
            evidence: a.evidence().map(|e| LocalEvidence {
                health: enums::encode_health(e.health().status()) as i32,
                health_at: e.health().observed_at().into(),
                lifecycle: enums::encode_lifecycle(e.lifecycle()) as i32,
                mode: enums::encode_mode(e.operating_mode()) as i32,
                configuration: e.configuration_revision().map(ConfigurationRevision::get),
                until: e.valid_until().into(),
            }),
            lifecycle: enums::encode_lifecycle(c.required_lifecycle()) as i32,
            mode: enums::encode_mode(c.required_mode()) as i32,
            configuration: c.configuration() == ContextConfigurationRequirement::Required,
        }
    }
}
impl Capability {
    pub(super) fn domain(self) -> Result<ContextCapability, Error> {
        let evidence = self
            .evidence
            .map(|e| {
                CapabilityEvidence::new(
                    Health::new(
                        enums::decode_health(e.health).map_err(invalid)?,
                        e.health_at.domain()?,
                    ),
                    enums::decode_lifecycle(e.lifecycle).map_err(invalid)?,
                    enums::decode_mode(e.mode).map_err(invalid)?,
                    e.configuration.map(ConfigurationRevision::new),
                    e.until.domain()?,
                )
                .map_err(invalid)
            })
            .transpose()?;
        let availability = CapabilityAvailability::from_recorded(
            CapabilityId::from_u128(u128::from_be_bytes(self.id)),
            self.at.domain()?,
            evidence,
            status_domain(self.status)?,
        )
        .map_err(invalid)?;
        Ok(ContextCapability::new(
            availability,
            enums::decode_lifecycle(self.lifecycle).map_err(invalid)?,
            enums::decode_mode(self.mode).map_err(invalid)?,
            if self.configuration {
                ContextConfigurationRequirement::Required
            } else {
                ContextConfigurationRequirement::Optional
            },
        )?)
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Bulk {
    slot: u32,
    generation: u64,
    kind: u8,
    schema: u32,
    length: u64,
    rank: u8,
    dimensions: [u32; 4],
    source: [u8; 16],
    observed: Time,
    until: Time,
    version: u64,
    digest: [u8; 32],
    frame: Option<[u8; 16]>,
}
impl From<BulkDataDescriptor> for Bulk {
    fn from(d: BulkDataDescriptor) -> Self {
        Self {
            slot: d.handle().slot_index(),
            generation: d.handle().generation(),
            kind: match d.kind() {
                BulkDataKind::Image => 0,
                BulkDataKind::PointCloud => 1,
                BulkDataKind::Audio => 2,
                BulkDataKind::Tensor => 3,
            },
            schema: d.schema_revision().get(),
            length: d.byte_length(),
            rank: d.shape().rank(),
            dimensions: d.shape().dimensions(),
            source: d.source().as_u128().to_be_bytes(),
            observed: d.observed_at().into(),
            until: d.valid_until().into(),
            version: d.state_version().get(),
            digest: *d.digest().as_bytes(),
            frame: d.frame_id().map(|f| f.as_u128().to_be_bytes()),
        }
    }
}
impl Bulk {
    pub(super) fn domain(self) -> Result<BulkDataDescriptor, Error> {
        BulkDataDescriptor::new(
            BulkDataHandle::new(self.slot, self.generation).map_err(invalid)?,
            match self.kind {
                0 => BulkDataKind::Image,
                1 => BulkDataKind::PointCloud,
                2 => BulkDataKind::Audio,
                3 => BulkDataKind::Tensor,
                _ => return Err(Error::Invalid),
            },
            BulkDataSchemaRevision::new(self.schema).map_err(invalid)?,
            self.length,
            BulkDataShape::new(self.rank, self.dimensions).map_err(invalid)?,
            StateSourceId::from_u128(u128::from_be_bytes(self.source)),
            self.observed.domain()?,
            self.until.domain()?,
            StateVersion::new(self.version),
            BulkDataDigest::from_bytes(self.digest),
            self.frame
                .map(|f| FrameId::from_u128(u128::from_be_bytes(f))),
        )
        .map_err(invalid)
    }
}
