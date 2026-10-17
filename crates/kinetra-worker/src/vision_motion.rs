//! Durable World preparation and exclusive finite simulation ownership.
//! Typed requests enter the trusted runtime; no device handle leaves this owner.
use crate::vision_bootstrap::{BootstrapError, VisionRequest, VisionResponse};
use kinetra_core::{
    CalibrationAcceptance, CalibrationAcceptanceChange, CancellationSupport, CapabilityDescriptor,
    CapabilityEvidence, CapabilityId, Device, DeviceId, EpisodeId, EventId, ExecutionId, IntentId,
    InvocationId, LifecycleState, MotionDevice, OperatingMode, PlanarPose, PolicyId, PrincipalId,
    SafetyRuleId, SessionId, Skill, SkillContext, SkillDescriptor, SkillId, SkillRequirementLimit,
    SkillRevision, StateVersion, Timestamp, WorldEntitySelection, WorldVisualPublication,
};
use kinetra_protocol::{
    CalibrationSourceArchive, VisualReplayTrustData, WorldMoveToInvocationRequest,
    WorldSourceArchive,
};
use kinetra_runtime::{
    AngularControllerConfig, BoundedEventRecorder, CapabilityRegistry, CausalReplay,
    EventBufferCapacity, LinearControllerConfig, MotionExecutionPhase, MotionSafetyRuntime,
    MotionVerificationConfig, MotionVerifier, MoveToPolicy, RegistryCapacity, VelocityLimitRule,
    VisualCalibrationSource, WorkspaceLimitRule, WorldEntityCatalog, WorldEntityCatalogError,
    WorldMotionExecutionOrchestrator, WorldMotionProfile, WorldMotionSkillBridge,
    WorldMotionSkillInvocation, WorldMotionSkillRequest, WorldMoveToSkill,
};
use kinetra_sim::SimMobileBase;
use std::{fs::File, path::Path, time::Duration};

#[path = "vision_execution.rs"]
mod execution;
#[cfg(test)]
pub(crate) use execution::WorldControlSignal;
pub(crate) use execution::{WorldControlInbox, WorldSessionScope};

#[path = "vision_agent_owner.rs"]
mod agent;
pub(crate) use agent::WorldAgentEvidence;

const WORLD_CAPABILITY: CapabilityId = CapabilityId::from_u128(0xfd50);
const WORLD_SKILL: SkillId = SkillId::from_u128(0xfd51);

/// Compiled World-only discovery surface; preparation determines when it is served.
pub(crate) fn capability_snapshot()
-> Result<kinetra_protocol::CapabilityManifestSnapshot, BootstrapError> {
    let capability = CapabilityDescriptor::new(
        WORLD_CAPABILITY,
        DeviceId::from_u128(0xfd01),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        false,
    );
    let skill = SkillDescriptor::new(
        WORLD_SKILL,
        SkillRevision::new(1).map_err(BootstrapError::contract)?,
        &[WORLD_CAPABILITY],
        SkillRequirementLimit::new(1).map_err(BootstrapError::contract)?,
        CancellationSupport::Supported,
    )
    .map_err(BootstrapError::contract)?;
    kinetra_protocol::CapabilityManifestSnapshot::new(&[capability], &[skill])
        .map_err(BootstrapError::contract)
}

#[derive(Clone, Copy)]
enum Preparation {
    Empty,
    AwaitingPersistence(WorldVisualPublication),
    Ready(WorldVisualPublication),
    Failed,
}

/// One finite frame; startup allocations never happen in an active control loop.
pub(crate) struct VisionWorldOwner {
    trust: VisualReplayTrustData,
    clock: kinetra_core::ClockId,
    admitted: Option<WorldMotionSkillRequest>,
    saved_session: Option<execution::SessionEvidenceScope>,
    catalog: WorldEntityCatalog<1>,
    source: BoundedEventRecorder,
    execution: WorldMotionExecutionOrchestrator,
    device: SimMobileBase,
    preparation: Preparation,
    capabilities: CapabilityRegistry,
    skill: WorldMoveToSkill,
}
impl VisionWorldOwner {
    /// Original independently configured identity; no device/model handle escapes.
    pub(crate) fn preparation_identity(
        &self,
    ) -> (kinetra_core::RuntimeId, kinetra_core::RuntimeGenerationId) {
        (self.trust.runtime, self.trust.generation)
    }
    pub(crate) fn new(
        trust: &VisualReplayTrustData,
        at: Timestamp,
    ) -> Result<Self, BootstrapError> {
        let body = crate::motion::BODY;
        let map = trust.control_frame;
        let [position, heading, linear, yaw] = trust.verification_tolerances;
        let mut execution = WorldMotionExecutionOrchestrator::new(
            EpisodeId::from_u128(0xfd10),
            EventBufferCapacity::new(execution::EVENT_CAPACITY)
                .map_err(BootstrapError::contract)?,
            EventId::from_u128(0xfd11),
            MoveToPolicy::new(
                PolicyId::from_u128(0xfd12),
                body,
                LinearControllerConfig::new(1.0, 1.0, 0.01).map_err(BootstrapError::contract)?,
                AngularControllerConfig::new(1.0, 1.0, 0.01).map_err(BootstrapError::contract)?,
            ),
            MotionSafetyRuntime::new(
                SafetyRuleId::from_u128(0xfd13),
                WorkspaceLimitRule::new(SafetyRuleId::from_u128(0xfd14), map, -5.0, 5.0, -5.0, 5.0)
                    .map_err(BootstrapError::contract)?,
                VelocityLimitRule::new(SafetyRuleId::from_u128(0xfd15), body, 0.25, 0.25, 0.25)
                    .map_err(BootstrapError::contract)?,
            ),
            MotionVerifier::new(
                MotionVerificationConfig::new(position, heading, linear, yaw)
                    .map_err(BootstrapError::contract)?,
            ),
            WorldMotionProfile::new(map, trust.minimum_confidence),
        );
        execution
            .bind_visual_calibration_source(
                VisualCalibrationSource::new(
                    trust.owner,
                    EpisodeId::from_u128(0xfd20),
                    ExecutionId::from_u128(0xfd21),
                    EventBufferCapacity::new(4).map_err(BootstrapError::contract)?,
                )
                .map_err(BootstrapError::contract)?,
            )
            .map_err(BootstrapError::contract)?;
        execution
            .accept_visual_calibration(
                CalibrationAcceptance::new(
                    trust.owner,
                    StateVersion::new(1),
                    at,
                    CalibrationAcceptanceChange::Accepted(trust.visual.calibration),
                )
                .map_err(BootstrapError::contract)?,
                at,
            )
            .map_err(BootstrapError::contract)?;
        let profile = WorldMotionProfile::new(map, trust.minimum_confidence);
        let mut capabilities =
            CapabilityRegistry::new(RegistryCapacity::new(1).map_err(BootstrapError::contract)?);
        capabilities
            .register(CapabilityDescriptor::new(
                WORLD_CAPABILITY,
                DeviceId::from_u128(0xfd01),
                LifecycleState::Running,
                OperatingMode::Autonomous,
                false,
            ))
            .map_err(BootstrapError::contract)?;
        let skill = WorldMoveToSkill::new(
            SkillDescriptor::new(
                WORLD_SKILL,
                SkillRevision::new(1).map_err(BootstrapError::contract)?,
                &[WORLD_CAPABILITY],
                SkillRequirementLimit::new(1).map_err(BootstrapError::contract)?,
                CancellationSupport::Supported,
            )
            .map_err(BootstrapError::contract)?,
            profile,
        );
        Ok(Self {
            trust: *trust,
            clock: at.domain().id(),
            admitted: None,
            saved_session: None,
            catalog: WorldEntityCatalog::new().map_err(BootstrapError::contract)?,
            source: BoundedEventRecorder::new(
                EpisodeId::from_u128(0xfd30),
                EventBufferCapacity::new(3).map_err(BootstrapError::contract)?,
            ),
            execution,
            device: SimMobileBase::new(
                DeviceId::from_u128(0xfd01),
                map,
                body,
                PlanarPose::new(map, 0.0, 0.0, 0.0).map_err(BootstrapError::contract)?,
                at,
            )
            .map_err(BootstrapError::contract)?,
            preparation: Preparation::Empty,
            capabilities,
            skill,
        })
    }

    /// Bounded metadata-only consumer; failure permanently suppresses this generation.
    pub(crate) fn publish(
        &mut self,
        request: &VisionRequest,
        response: &VisionResponse,
        at: Timestamp,
    ) -> Result<(), BootstrapError> {
        if !matches!(self.preparation, Preparation::Empty) {
            return Err(BootstrapError::FileEvidence);
        }
        self.preparation = Preparation::Failed;
        let bound = response
            .bind_world_result(request, &self.trust.visual, at, false)
            .map_err(BootstrapError::WorldCandidate)?;
        if bound.output().record().confidence().get() < self.trust.minimum_confidence.get() {
            return Err(BootstrapError::FileEvidence);
        }
        let publication = self
            .catalog
            .publish_visual_frame_with_full_recording(
                &bound,
                &self.trust.visual,
                [
                    EventId::from_u128(0xfd31),
                    EventId::from_u128(0xfd32),
                    EventId::from_u128(0xfd33),
                ],
                &mut self.source,
                at,
            )
            .map_err(BootstrapError::contract)?;
        self.execution
            .bind_visual_model_publication(publication, &self.trust.visual)
            .map_err(BootstrapError::contract)?;
        self.preparation = Preparation::AwaitingPersistence(publication);
        Ok(())
    }

    /// Blocking startup persistence only: never call from an active control loop.
    /// Actual sync/close and complete reopening precede the Ready transition.
    pub(crate) fn persist_startup(
        &mut self,
        directory: &Path,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<(), BootstrapError> {
        let Preparation::AwaitingPersistence(publication) = self.preparation else {
            return Err(BootstrapError::FileEvidence);
        };
        self.preparation = Preparation::Failed;
        let source = WorldSourceArchive::<3>::new(
            self.trust.runtime,
            self.trust.generation,
            self.source.events().copied().collect(),
            3,
        )
        .map_err(BootstrapError::contract)?;
        let calibration = self
            .execution
            .visual_calibration_source()
            .ok_or(BootstrapError::FileEvidence)?;
        let calibration = CalibrationSourceArchive::<4>::new(
            self.trust.runtime,
            self.trust.generation,
            self.trust.owner,
            calibration.events().copied().collect(),
            1,
        )
        .map_err(BootstrapError::contract)?;
        let mut file =
            File::create_new(directory.join("world-source.pb")).map_err(BootstrapError::Io)?;
        source
            .write_to(&mut file)
            .map_err(BootstrapError::contract)?;
        file.sync_all().map_err(BootstrapError::Io)?;
        drop(file);
        let mut file = File::create_new(directory.join("calibration-source.pb"))
            .map_err(BootstrapError::Io)?;
        calibration
            .write_to(&mut file)
            .map_err(BootstrapError::contract)?;
        file.sync_all().map_err(BootstrapError::Io)?;
        drop(file);
        File::open(directory)
            .and_then(|f| f.sync_all())
            .map_err(BootstrapError::Io)?;
        let reopened = WorldSourceArchive::<3>::read_from(
            &mut File::open(directory.join("world-source.pb")).map_err(BootstrapError::Io)?,
        )
        .map_err(BootstrapError::contract)?;
        let reopened_calibration = CalibrationSourceArchive::<4>::read_from(
            &mut File::open(directory.join("calibration-source.pb")).map_err(BootstrapError::Io)?,
            self.trust.owner,
        )
        .map_err(BootstrapError::contract)?;
        if reopened.events() != source.events()
            || reopened_calibration.events() != calibration.events()
            || reopened.runtime_id() != self.trust.runtime
            || reopened.generation() != self.trust.generation
            || reopened_calibration.runtime_id() != self.trust.runtime
            || reopened_calibration.generation() != self.trust.generation
        {
            return Err(BootstrapError::FileEvidence);
        }
        validate_reopened_sources(&self.trust, &reopened, &reopened_calibration, &publication)?;
        self.validate_at(&publication, now())?;
        self.preparation = Preparation::Ready(publication);
        Ok(())
    }

    /// Returns a fresh entity selection, not an intent, permit or actuator command.
    pub(crate) fn selected(
        &mut self,
        at: Timestamp,
    ) -> Result<WorldEntitySelection, BootstrapError> {
        let Preparation::Ready(publication) = self.preparation else {
            return Err(BootstrapError::FileEvidence);
        };
        if let Err(error) = self.validate_at(&publication, at) {
            self.preparation = Preparation::Failed;
            return Err(error);
        }
        Ok(publication.selection())
    }

    /// Resolves only the configured entity and proposes a typed World intent.
    /// Startup/application use only; this grants no authority and dispatches nothing.
    /// The trusted caller supplies causal identities and its actual decision time.
    pub(crate) fn propose_request(
        &mut self,
        request: WorldMoveToInvocationRequest,
        context: WorldCallContext,
    ) -> Result<WorldMotionSkillRequest, BootstrapError> {
        if request.entity() != self.trust.visual.entity {
            return Err(BootstrapError::contract(
                WorldEntityCatalogError::AbsentEntity(request.entity()),
            ));
        }
        let selected = self.selected(context.at)?;
        let deadline = context
            .at
            .checked_add(Duration::from_nanos(request.max_duration_nanos()))
            .map_err(BootstrapError::contract)?;
        let source_until = selected.record().valid_until();
        let calibration_until = self.trust.visual.calibration.spec().valid_until;
        let capability_until = if source_until.as_nanos() < calibration_until.as_nanos() {
            source_until
        } else {
            calibration_until
        };
        let availability = self
            .capabilities
            .evaluate(
                WORLD_CAPABILITY,
                CapabilityEvidence::new(
                    self.device.health(),
                    LifecycleState::Running,
                    OperatingMode::Autonomous,
                    None,
                    capability_until,
                )
                .map_err(BootstrapError::contract)?,
                context.at,
            )
            .map_err(BootstrapError::contract)?;
        let skill_context = SkillContext::new(
            context.invocation,
            context.execution,
            context.intent,
            WORLD_SKILL,
            self.skill.descriptor().revision(),
            context.principal,
            context.session,
            WORLD_CAPABILITY,
            context.at,
            deadline,
            availability,
        )
        .map_err(BootstrapError::contract)?;
        let proposal = self
            .skill
            .propose(&WorldMotionSkillInvocation::new(selected), skill_context)
            .map_err(BootstrapError::contract)?;
        WorldMotionSkillBridge::bridge(
            proposal,
            &self.capabilities,
            WorldMotionProfile::new(self.trust.control_frame, self.trust.minimum_confidence),
            context.at,
        )
        .map_err(BootstrapError::contract)
    }

    fn validate_at(
        &mut self,
        publication: &WorldVisualPublication,
        at: Timestamp,
    ) -> Result<(), BootstrapError> {
        self.catalog
            .validate_selection(
                publication.projection().record(),
                publication.selection().scene_revision(),
                at,
            )
            .map_err(BootstrapError::contract)?;
        let calibration = self
            .execution
            .visual_calibration_source()
            .ok_or(BootstrapError::FileEvidence)?;
        let acceptance = calibration
            .history()
            .at(at)
            .map_err(BootstrapError::contract)?
            .ok_or(BootstrapError::FileEvidence)?;
        if acceptance.change()
            != CalibrationAcceptanceChange::Accepted(self.trust.visual.calibration)
            || at.as_nanos() >= self.trust.visual.calibration.spec().valid_until.as_nanos()
            || self.execution.phase() != MotionExecutionPhase::Ready
            || self.execution.events().count() != 0
        {
            return Err(BootstrapError::FileEvidence);
        }
        self.device
            .advance_to(at)
            .map_err(BootstrapError::contract)?;
        if !self
            .device
            .observe()
            .map_err(BootstrapError::contract)?
            .velocity()
            .is_stationary()
        {
            return Err(BootstrapError::FileEvidence);
        }
        Ok(())
    }
}

/// Startup-only independent reconstruction against the supplied trust profile.
/// This verifies source metadata, not native rerun or physical execution.
pub(crate) fn validate_reopened_sources(
    trust: &VisualReplayTrustData,
    world: &WorldSourceArchive<3>,
    calibration: &CalibrationSourceArchive<4>,
    expected: &WorldVisualPublication,
) -> Result<(), BootstrapError> {
    if world.runtime_id() != trust.runtime
        || world.generation() != trust.generation
        || calibration.runtime_id() != trust.runtime
        || calibration.generation() != trust.generation
        || world.events().len() != 3
        || calibration.events().len() != 1
    {
        return Err(BootstrapError::FileEvidence);
    }
    let reconstructed =
        CausalReplay::replay_visual_world_source_catalog::<1>(world.events(), None, &trust.visual)
            .map_err(BootstrapError::contract)?;
    let selected = expected.selection();
    let record = selected.record();
    if reconstructed.frames_committed() != 1
        || reconstructed.invalidations_applied() != 0
        || reconstructed.events_replayed() != 3
        || reconstructed.catalog().len() != 1
        || reconstructed.catalog().scene_revision() != selected.scene_revision()
        || reconstructed.catalog().get(record.entity_id()) != Some(record)
        || record.confidence().get() < trust.minimum_confidence.get()
        || expected.projection().calibration().spec().target_frame != trust.control_frame
        || !world.events().iter().any(|event| {
            matches!(
                event.payload_ref(),
                kinetra_core::ExecutionEventPayload::WorldVisualPublicationBound { publication }
                    if publication == expected
            )
        })
    {
        return Err(BootstrapError::FileEvidence);
    }
    let acceptance = calibration
        .history()
        .at(expected.published_at())
        .map_err(BootstrapError::contract)?
        .ok_or(BootstrapError::FileEvidence)?;
    if acceptance.owner() != trust.owner
        || acceptance.change() != CalibrationAcceptanceChange::Accepted(trust.visual.calibration)
        || acceptance.change()
            != CalibrationAcceptanceChange::Accepted(expected.projection().calibration())
    {
        return Err(BootstrapError::FileEvidence);
    }
    // A historical acceptance timestamp cannot make a later record available
    // retroactively to a publication that has already happened.
    expected
        .published_at()
        .checked_duration_since(calibration.events()[0].recorded_at())
        .map_err(BootstrapError::contract)?;
    Ok(())
}

/// Caller-established scope, never credentials, permission or an actuator handle.
#[derive(Clone, Copy)]
pub(crate) struct WorldCallContext {
    pub(crate) invocation: InvocationId,
    pub(crate) execution: ExecutionId,
    pub(crate) intent: IntentId,
    pub(crate) principal: PrincipalId,
    pub(crate) session: SessionId,
    pub(crate) at: Timestamp,
}
