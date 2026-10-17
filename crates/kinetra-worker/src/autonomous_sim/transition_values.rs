//! Bit-preserving bounded scalar/domain values for the offline transition codec.
use kinetra_core::{
    CancellationSupport, CapabilityAvailability, CapabilityEvidence, CapabilityId,
    CapabilityStatus, CapabilityUnavailableReason, ChildIdentityReservation, ChildRole,
    ClockDomain, ClockId, ClockKind, ConfigurationRevision, ExecutionEventPayload, ExecutionId,
    FrameId, Health, HealthStatus, IntentId, InvocationId, LifecycleState, OperatingMode,
    PlanStepIndex, PlanarPose, PrincipalId, SessionId, SkillDescriptor, SkillId,
    SkillRequirementLimit, SkillRevision, SkillRunIdentity, StateSourceId, StateVersion, Timestamp,
    WorldEntityClass, WorldEntityConfidence, WorldEntityGeometry, WorldEntityId, WorldEntityRecord,
    WorldEntitySelection, WorldSceneRevision,
};
use kinetra_runtime::{CapabilityRegistry, SkillRunLease};
use std::{error::Error, fmt, time::Duration};

#[derive(Debug)]
pub(super) enum CodecError {
    Bounds,
    Invalid(&'static str),
    Domain {
        field: &'static str,
        cause: Box<dyn Error + Send + Sync>,
    },
}
impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bounds => f.write_str("task transition codec bounds"),
            Self::Invalid(field) => write!(f, "task transition codec invalid {field}"),
            Self::Domain { field, cause } => write!(f, "task transition codec {field}: {cause}"),
        }
    }
}
impl Error for CodecError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Domain { cause, .. } => Some(cause.as_ref()),
            _ => None,
        }
    }
}
pub(super) fn domain<T, E: Error + Send + Sync + 'static>(
    field: &'static str,
    result: Result<T, E>,
) -> Result<T, CodecError> {
    result.map_err(|cause| CodecError::Domain {
        field,
        cause: Box::new(cause),
    })
}
pub(super) struct Writer(pub(super) Vec<u8>);
impl Writer {
    pub(super) fn new() -> Self {
        Self(Vec::new())
    }
    pub(super) fn byte(&mut self, v: u8) {
        self.0.push(v);
    }
    pub(super) fn short(&mut self, v: u16) {
        self.0.extend(v.to_be_bytes());
    }
    pub(super) fn number(&mut self, v: u64) {
        self.0.extend(v.to_be_bytes());
    }
    pub(super) fn id(&mut self, v: u128) {
        self.0.extend(v.to_be_bytes());
    }
    pub(super) fn size(&mut self, v: usize) -> Result<(), CodecError> {
        self.short(u16::try_from(v).map_err(|_| CodecError::Bounds)?);
        Ok(())
    }
    pub(super) fn bytes(&mut self, v: &[u8]) -> Result<(), CodecError> {
        self.size(v.len())?;
        self.0.extend(v);
        Ok(())
    }
    pub(super) fn time(&mut self, v: Timestamp) {
        self.byte(match v.domain().kind() {
            ClockKind::Monotonic => 0,
            ClockKind::Realtime => 1,
            ClockKind::Simulation => 2,
            ClockKind::External => 3,
        });
        self.id(v.domain().id().get());
        self.number(v.as_nanos());
    }
    pub(super) fn optional<T>(
        &mut self,
        v: Option<T>,
        write: impl FnOnce(&mut Self, T) -> Result<(), CodecError>,
    ) -> Result<(), CodecError> {
        self.byte(u8::from(v.is_some()));
        if let Some(v) = v {
            write(self, v)?;
        }
        Ok(())
    }
    pub(super) fn identity(&mut self, v: SkillRunIdentity) {
        self.id(v.invocation_id().as_u128());
        self.id(v.root_execution_id().as_u128());
        self.id(v.skill_id().as_u128());
        self.number(v.revision().get());
        self.id(v.principal_id().as_u128());
        self.id(v.session_id().as_u128());
        self.time(v.invoked_at());
        self.time(v.deadline());
    }
    pub(super) fn reservation(&mut self, v: ChildIdentityReservation) -> Result<(), CodecError> {
        self.size(v.step().get())?;
        self.byte(match v.role() {
            ChildRole::Primary => 0,
            ChildRole::Recovery => 1,
        });
        self.id(v.execution_id().as_u128());
        self.id(v.intent_id().as_u128());
        Ok(())
    }
    pub(super) fn descriptor(&mut self, v: &SkillDescriptor) -> Result<(), CodecError> {
        // The fixed record bound is checked before any unbounded copy.
        if v.required_capabilities().len() > 128 {
            return Err(CodecError::Bounds);
        }
        self.id(v.skill_id().as_u128());
        self.number(v.revision().get());
        self.byte(match v.cancellation_support() {
            CancellationSupport::Unsupported => 0,
            CancellationSupport::Supported => 1,
        });
        self.size(v.required_capabilities().len())?;
        for c in v.required_capabilities() {
            self.id(c.as_u128());
        }
        Ok(())
    }
    pub(super) fn lease(&mut self, v: SkillRunLease) {
        self.identity(v.identity());
        self.time(v.issued_at());
        self.time(v.valid_until());
        self.byte(u8::from(matches!(
            v.event(),
            ExecutionEventPayload::SkillRunLeaseRenewed { .. }
        )));
    }
    pub(super) fn availability(&mut self, v: CapabilityAvailability) -> Result<(), CodecError> {
        self.id(v.capability_id().as_u128());
        self.time(v.evaluated_at());
        self.byte(status(v.status()));
        self.optional(v.evidence(), |w, e| {
            w.byte(health(e.health().status()));
            w.time(e.health().observed_at());
            w.byte(lifecycle(e.lifecycle()));
            w.byte(mode(e.operating_mode()));
            w.optional(e.configuration_revision(), |w, c| {
                w.number(c.get());
                Ok(())
            })?;
            w.time(e.valid_until());
            Ok(())
        })
    }
    pub(super) fn selection(&mut self, v: WorldEntitySelection) {
        self.number(v.scene_revision().get());
        let r = v.record();
        self.id(r.entity_id().as_u128());
        self.byte(match r.class() {
            WorldEntityClass::Human => 0,
            WorldEntityClass::Object => 1,
            WorldEntityClass::Obstacle => 2,
            WorldEntityClass::Landmark => 3,
            WorldEntityClass::Unknown => 4,
        });
        let g = r.geometry();
        self.byte(match g {
            WorldEntityGeometry::Point { .. } => 0,
            WorldEntityGeometry::Box { .. } => 1,
        });
        let p = g.pose();
        self.id(p.frame().as_u128());
        self.number(p.x_meters().to_bits());
        self.number(p.y_meters().to_bits());
        self.number(p.heading_radians().to_bits());
        if let WorldEntityGeometry::Box {
            half_extent_x_meters,
            half_extent_y_meters,
            ..
        } = g
        {
            self.number(half_extent_x_meters.to_bits());
            self.number(half_extent_y_meters.to_bits());
        }
        self.number(r.confidence().get().to_bits());
        self.number(r.version().get());
        self.id(r.source().as_u128());
        self.time(r.observed_at());
        self.time(r.valid_until());
    }
}
pub(super) struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}
impl<'a> Reader<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }
    fn fixed<const N: usize>(&mut self) -> Result<[u8; N], CodecError> {
        let end = self.offset.checked_add(N).ok_or(CodecError::Bounds)?;
        let value = self
            .bytes
            .get(self.offset..end)
            .ok_or(CodecError::Invalid("truncated value"))?;
        self.offset = end;
        value.try_into().map_err(|_| CodecError::Bounds)
    }
    pub(super) fn byte(&mut self) -> Result<u8, CodecError> {
        Ok(self.fixed::<1>()?[0])
    }
    pub(super) fn short(&mut self) -> Result<u16, CodecError> {
        Ok(u16::from_be_bytes(self.fixed()?))
    }
    pub(super) fn number(&mut self) -> Result<u64, CodecError> {
        Ok(u64::from_be_bytes(self.fixed()?))
    }
    pub(super) fn id(&mut self) -> Result<u128, CodecError> {
        Ok(u128::from_be_bytes(self.fixed()?))
    }
    pub(super) fn size(&mut self) -> Result<usize, CodecError> {
        Ok(usize::from(self.short()?))
    }
    pub(super) fn bytes(&mut self) -> Result<&'a [u8], CodecError> {
        let n = self.size()?;
        let end = self.offset.checked_add(n).ok_or(CodecError::Bounds)?;
        let b = self
            .bytes
            .get(self.offset..end)
            .ok_or(CodecError::Invalid("truncated section"))?;
        self.offset = end;
        Ok(b)
    }
    pub(super) fn finish(&self) -> Result<(), CodecError> {
        if self.offset == self.bytes.len() {
            Ok(())
        } else {
            Err(CodecError::Invalid("trailing bytes"))
        }
    }
    pub(super) fn time(&mut self) -> Result<Timestamp, CodecError> {
        let kind = match self.byte()? {
            0 => ClockKind::Monotonic,
            1 => ClockKind::Realtime,
            2 => ClockKind::Simulation,
            3 => ClockKind::External,
            _ => return Err(CodecError::Invalid("clock kind")),
        };
        let clock = ClockId::new(self.id()?).ok_or(CodecError::Invalid("clock id"))?;
        Ok(Timestamp::from_nanos(
            ClockDomain::new(kind, clock),
            self.number()?,
        ))
    }
    pub(super) fn optional<T>(
        &mut self,
        read: impl FnOnce(&mut Self) -> Result<T, CodecError>,
    ) -> Result<Option<T>, CodecError> {
        match self.byte()? {
            0 => Ok(None),
            1 => read(self).map(Some),
            _ => Err(CodecError::Invalid("option tag")),
        }
    }
    pub(super) fn identity(&mut self) -> Result<SkillRunIdentity, CodecError> {
        Ok(SkillRunIdentity::new(
            InvocationId::from_u128(self.id()?),
            ExecutionId::from_u128(self.id()?),
            SkillId::from_u128(self.id()?),
            domain("skill revision", SkillRevision::new(self.number()?))?,
            PrincipalId::from_u128(self.id()?),
            SessionId::from_u128(self.id()?),
            self.time()?,
            self.time()?,
        ))
    }
    pub(super) fn reservation(&mut self) -> Result<ChildIdentityReservation, CodecError> {
        let step = PlanStepIndex::new(self.size()?);
        let role = match self.byte()? {
            0 => ChildRole::Primary,
            1 => ChildRole::Recovery,
            _ => return Err(CodecError::Invalid("child role")),
        };
        Ok(ChildIdentityReservation::new(
            step,
            role,
            ExecutionId::from_u128(self.id()?),
            IntentId::from_u128(self.id()?),
        ))
    }
    pub(super) fn descriptor(&mut self) -> Result<SkillDescriptor, CodecError> {
        let skill = SkillId::from_u128(self.id()?);
        let revision = domain("descriptor revision", SkillRevision::new(self.number()?))?;
        let cancel = match self.byte()? {
            0 => CancellationSupport::Unsupported,
            1 => CancellationSupport::Supported,
            _ => return Err(CodecError::Invalid("cancellation support")),
        };
        let n = self.size()?;
        if n > 128 {
            return Err(CodecError::Bounds);
        }
        let capabilities = (0..n)
            .map(|_| self.id().map(CapabilityId::from_u128))
            .collect::<Result<Vec<_>, _>>()?;
        domain(
            "descriptor",
            SkillDescriptor::new(
                skill,
                revision,
                &capabilities,
                domain("requirement limit", SkillRequirementLimit::new(128))?,
                cancel,
            ),
        )
    }
    pub(super) fn lease(&mut self) -> Result<SkillRunLease, CodecError> {
        let identity = self.identity()?;
        let issued = self.time()?;
        let until = self.time()?;
        match self.byte()? {
            0 => domain("lease", SkillRunLease::new(identity, issued, until)),
            1 => {
                // Rebuild only historical lease metadata through checked constructors;
                // no owner permission or new time is manufactured.
                let seed_until = domain("lease seed", issued.checked_add(Duration::from_nanos(1)))?;
                let mut lease = domain(
                    "lease seed",
                    SkillRunLease::new(identity, identity.invoked_at(), seed_until),
                )?;
                domain(
                    "lease renewal",
                    lease.renew(
                        identity.principal_id(),
                        identity.session_id(),
                        issued,
                        until,
                    ),
                )?;
                Ok(lease)
            }
            _ => Err(CodecError::Invalid("lease kind")),
        }
    }
    pub(super) fn availability(
        &mut self,
        registry: &CapabilityRegistry,
    ) -> Result<CapabilityAvailability, CodecError> {
        let capability = CapabilityId::from_u128(self.id()?);
        let evaluated = self.time()?;
        let claimed = self.byte()?;
        let evidence = self.optional(|r| {
            let health = Health::new(read_health(r.byte()?)?, r.time()?);
            let lifecycle = read_lifecycle(r.byte()?)?;
            let mode = read_mode(r.byte()?)?;
            let config = r.optional(|r| Ok(ConfigurationRevision::new(r.number()?)))?;
            domain(
                "capability evidence",
                CapabilityEvidence::new(health, lifecycle, mode, config, r.time()?),
            )
        })?;
        let value = match evidence {
            Some(e) => domain(
                "capability evaluation",
                registry.evaluate(capability, e, evaluated),
            )?,
            None => CapabilityAvailability::unknown(capability, evaluated),
        };
        if status(value.status()) != claimed {
            return Err(CodecError::Invalid("availability status"));
        }
        Ok(value)
    }
    pub(super) fn selection(&mut self) -> Result<WorldEntitySelection, CodecError> {
        let revision = WorldSceneRevision::new(self.number()?);
        let entity = WorldEntityId::from_u128(self.id()?);
        let class = match self.byte()? {
            0 => WorldEntityClass::Human,
            1 => WorldEntityClass::Object,
            2 => WorldEntityClass::Obstacle,
            3 => WorldEntityClass::Landmark,
            4 => WorldEntityClass::Unknown,
            _ => return Err(CodecError::Invalid("entity class")),
        };
        let geometry = self.byte()?;
        let frame = FrameId::from_u128(self.id()?);
        let pose = domain(
            "entity pose",
            PlanarPose::new(
                frame,
                f64::from_bits(self.number()?),
                f64::from_bits(self.number()?),
                f64::from_bits(self.number()?),
            ),
        )?;
        let geometry = match geometry {
            0 => WorldEntityGeometry::point(pose),
            1 => domain(
                "entity box",
                WorldEntityGeometry::planar_box(
                    pose,
                    f64::from_bits(self.number()?),
                    f64::from_bits(self.number()?),
                ),
            )?,
            _ => return Err(CodecError::Invalid("geometry kind")),
        };
        let confidence = domain(
            "entity confidence",
            WorldEntityConfidence::new(f64::from_bits(self.number()?)),
        )?;
        let version = StateVersion::new(self.number()?);
        let source = StateSourceId::from_u128(self.id()?);
        let record = domain(
            "entity record",
            WorldEntityRecord::new(
                entity,
                class,
                geometry,
                confidence,
                version,
                source,
                self.time()?,
                self.time()?,
            ),
        )?;
        Ok(WorldEntitySelection::new(record, revision))
    }
}
fn health(v: HealthStatus) -> u8 {
    match v {
        HealthStatus::Unknown => 0,
        HealthStatus::Healthy => 1,
        HealthStatus::Degraded => 2,
        HealthStatus::Unhealthy => 3,
    }
}
fn read_health(v: u8) -> Result<HealthStatus, CodecError> {
    match v {
        0 => Ok(HealthStatus::Unknown),
        1 => Ok(HealthStatus::Healthy),
        2 => Ok(HealthStatus::Degraded),
        3 => Ok(HealthStatus::Unhealthy),
        _ => Err(CodecError::Invalid("health")),
    }
}
fn lifecycle(v: LifecycleState) -> u8 {
    match v {
        LifecycleState::Created => 0,
        LifecycleState::Starting => 1,
        LifecycleState::Running => 2,
        LifecycleState::Degraded => 3,
        LifecycleState::Failed => 4,
        LifecycleState::Stopping => 5,
        LifecycleState::Stopped => 6,
    }
}
fn read_lifecycle(v: u8) -> Result<LifecycleState, CodecError> {
    match v {
        0 => Ok(LifecycleState::Created),
        1 => Ok(LifecycleState::Starting),
        2 => Ok(LifecycleState::Running),
        3 => Ok(LifecycleState::Degraded),
        4 => Ok(LifecycleState::Failed),
        5 => Ok(LifecycleState::Stopping),
        6 => Ok(LifecycleState::Stopped),
        _ => Err(CodecError::Invalid("lifecycle")),
    }
}
fn mode(v: OperatingMode) -> u8 {
    match v {
        OperatingMode::Manual => 0,
        OperatingMode::Assisted => 1,
        OperatingMode::Autonomous => 2,
        OperatingMode::Maintenance => 3,
        OperatingMode::EmergencyStopped => 4,
    }
}
fn read_mode(v: u8) -> Result<OperatingMode, CodecError> {
    match v {
        0 => Ok(OperatingMode::Manual),
        1 => Ok(OperatingMode::Assisted),
        2 => Ok(OperatingMode::Autonomous),
        3 => Ok(OperatingMode::Maintenance),
        4 => Ok(OperatingMode::EmergencyStopped),
        _ => Err(CodecError::Invalid("mode")),
    }
}
fn status(v: CapabilityStatus) -> u8 {
    match v {
        CapabilityStatus::Available => 0,
        CapabilityStatus::Unavailable(r) => match r {
            CapabilityUnavailableReason::UnknownCapability => 1,
            CapabilityUnavailableReason::UnhealthyDevice => 2,
            CapabilityUnavailableReason::InvalidLifecycleState => 3,
            CapabilityUnavailableReason::OperatingModeRestriction => 4,
            CapabilityUnavailableReason::MissingConfiguration => 5,
            CapabilityUnavailableReason::StaleEvidence => 6,
        },
    }
}
