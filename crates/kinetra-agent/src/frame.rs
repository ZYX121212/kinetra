//! Bounded public Agent framing and offline visual-archive identity readers.
//!
//! This module deliberately reuses `kinetra-protocol`'s framing contract. It
//! does not authenticate peers, own sockets, or enter the actuator path; a
//! transport adapter supplies those responsibilities around this codec.

#[path = "context_query_frame.rs"]
mod context_frame;
#[path = "memory_query_frame.rs"]
mod memory_frame;
use std::{
    error::Error,
    fmt,
    io::{Read, Write},
};

use crate::state_wire::{
    AgentStateWireError, decode_agent_state_rejected, decode_agent_state_request,
    decode_agent_state_response, encode_agent_state_rejected, encode_agent_state_request,
    encode_agent_state_response,
};
use crate::{AgentStateRejected, AgentStateRequest, AgentStateResponse};
use kinetra_core::{CorrelationId, RuntimeGenerationId, RuntimeId};
use kinetra_protocol::{
    AgentCapabilityRequest, AgentCapabilitySnapshot, AgentInvocationAccepted,
    AgentInvocationProgress, AgentInvocationReceipt, AgentInvocationRejected,
    AgentInvocationRequest, AgentProtocolError, AgentSessionAccepted, AgentSessionHeartbeat,
    AgentSessionOpen, AgentSessionRejected, FrameIoError, FrameReader, FrameWriter, Header,
    MessageKind, ProtocolSequence, decode_agent_capability_request,
    decode_agent_capability_snapshot, decode_agent_invocation, decode_agent_invocation_accepted,
    decode_agent_invocation_progress, decode_agent_invocation_receipt,
    decode_agent_invocation_rejected, decode_agent_session_accepted,
    decode_agent_session_heartbeat, decode_agent_session_open, decode_agent_session_rejected,
    encode_agent_capability_request, encode_agent_capability_snapshot, encode_agent_invocation,
    encode_agent_invocation_accepted, encode_agent_invocation_progress,
    encode_agent_invocation_receipt, encode_agent_invocation_rejected,
    encode_agent_session_accepted, encode_agent_session_heartbeat, encode_agent_session_open,
    encode_agent_session_rejected,
};

/// Failure to read an offline visual archive under independently configured identity.
#[derive(Debug)]
pub enum VisualEpisodeReadError {
    /// Trusted calibration owner identity must be nonzero.
    MissingOwner,
    /// Bounded archive integrity, shape or owner validation failed.
    Archive(kinetra_protocol::EpisodeArchiveError),
    /// Bounded output metadata or exact episode/publication association failed.
    Output(kinetra_protocol::VisualModelOutputArchiveError),
    /// Independent World/calibration source or physical causal replay failed.
    Replay(kinetra_runtime::CalibrationHistoryReplayError),
    /// The archive belongs to another runtime; the claim is not authenticated here.
    Runtime {
        /// Independently configured runtime identity.
        expected: RuntimeId,
        /// Unauthenticated identity claimed by the archive.
        claimed: RuntimeId,
    },
    /// The archive belongs to another generation of the configured runtime.
    Generation {
        /// Independently configured runtime generation.
        expected: RuntimeGenerationId,
        /// Generation claimed by the archive.
        claimed: RuntimeGenerationId,
    },
}
impl fmt::Display for VisualEpisodeReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingOwner => f.write_str("trusted calibration owner must be nonzero"),
            Self::Archive(error) => write!(f, "visual archive: {error}"),
            Self::Output(error) => write!(f, "visual output binding: {error}"),
            Self::Replay(error) => write!(f, "visual replay: {error}"),
            Self::Runtime { expected, claimed } => write!(
                f,
                "visual archive runtime {claimed} differs from configured {expected}"
            ),
            Self::Generation { expected, claimed } => write!(
                f,
                "visual archive generation {claimed} differs from configured {expected}"
            ),
        }
    }
}
impl Error for VisualEpisodeReadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Archive(error) => Some(error),
            Self::Output(error) => Some(error),
            Self::Replay(error) => Some(error),
            _ => None,
        }
    }
}

/// Independent immutable World, visual interpretation and physical verifier limits.
///
/// Construct this from reviewed configuration outside the archive being checked.
/// It cannot opt out of visual publication and calibration validation. This is
/// replay configuration, never actuator authority or model/backend ownership.
#[derive(Debug, Clone, Copy)]
pub struct VisualEpisodeReplayProfile {
    config: kinetra_runtime::WorldReplayConfig,
}
impl VisualEpisodeReplayProfile {
    /// Binds validated World/physical limits and the independently reviewed visual profile.
    #[must_use]
    pub const fn new(
        world: kinetra_runtime::WorldMotionProfile,
        verifier: kinetra_runtime::MotionVerifier,
        visual: kinetra_core::VisualPublicationProfile,
    ) -> Self {
        Self {
            config: kinetra_runtime::WorldReplayConfig::new(world, verifier)
                .with_visual_publication(visual),
        }
    }
}

/// Invalid independent visual replay configuration; no archive has been read.
#[derive(Debug)]
pub enum VisualEpisodeTrustError {
    /// Bounded file/format/domain conversion failed.
    Codec(kinetra_protocol::VisualReplayTrustError),
    /// Required model, producer, field, owner or resource identity is absent.
    MissingIdentity,
    /// Image and calibration roles name the same field.
    DuplicateFields,
    /// Reviewed calibration output does not match the configured control frame.
    FrameMismatch,
    /// Physical verification tolerances are non-finite or negative.
    Verification(kinetra_runtime::MotionVerificationConfigError),
}
impl fmt::Display for VisualEpisodeTrustError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Codec(error) => write!(f, "visual replay trust file: {error}"),
            Self::MissingIdentity => f.write_str("visual replay trust identity is missing"),
            Self::DuplicateFields => f.write_str("image and calibration fields must differ"),
            Self::FrameMismatch => f.write_str("calibration target differs from control frame"),
            Self::Verification(error) => write!(f, "visual replay verification limits: {error}"),
        }
    }
}
impl Error for VisualEpisodeTrustError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Codec(error) => Some(error),
            Self::Verification(error) => Some(error),
            _ => None,
        }
    }
}

/// Immutable replay configuration validated independently before artifact reading.
///
/// Read this from a reviewed source separate from the episode. Its bytes are not
/// authenticated here; the composition owner establishes their trust. It contains
/// no device/backend handle, executable model, authority or networking. File I/O
/// and replay belong outside control and async executor threads.
#[derive(Debug, Clone, Copy)]
pub struct VisualEpisodeTrust {
    data: kinetra_protocol::VisualReplayTrustData,
    reader: VisualEpisodeReader,
    profile: VisualEpisodeReplayProfile,
}
impl VisualEpisodeTrust {
    /// Checks identities, field roles, frame agreement and physical limits.
    /// # Errors
    /// Returns a typed configuration failure before any episode processing.
    pub fn new(
        data: kinetra_protocol::VisualReplayTrustData,
    ) -> Result<Self, VisualEpisodeTrustError> {
        let visual = data.visual;
        let model = visual.model;
        let resources = model.requirements();
        if [
            data.owner.as_u128(),
            data.control_frame.as_u128(),
            visual.entity.as_u128(),
            visual.producer.as_u128(),
            visual.fields[0].as_u128(),
            visual.fields[1].as_u128(),
            visual.camera_source.as_u128(),
            visual.preparer_source.as_u128(),
            model.model_id().as_u128(),
            model.backend_id().as_u128(),
            model.policy_id().as_u128(),
            model.fallback().policy_id().as_u128(),
            resources.execution_target_id().as_u128(),
        ]
        .contains(&0)
            || [
                resources.cpu_resource(),
                resources.memory_resource(),
                resources.execution_resource(),
            ]
            .into_iter()
            .flatten()
            .any(|r| r.resource_id().as_u128() == 0)
            || model
                .artifact_digest()
                .as_bytes()
                .iter()
                .all(|byte| *byte == 0)
        {
            return Err(VisualEpisodeTrustError::MissingIdentity);
        }
        if visual.fields[0] == visual.fields[1] {
            return Err(VisualEpisodeTrustError::DuplicateFields);
        }
        if visual.calibration.spec().target_frame != data.control_frame {
            return Err(VisualEpisodeTrustError::FrameMismatch);
        }
        let [position, heading, linear, yaw] = data.verification_tolerances;
        let limits = kinetra_runtime::MotionVerificationConfig::new(position, heading, linear, yaw)
            .map_err(VisualEpisodeTrustError::Verification)?;
        // All reader preconditions were checked above; still preserve a typed failure.
        let reader = VisualEpisodeReader::new(data.runtime, data.generation, data.owner)
            .map_err(|_| VisualEpisodeTrustError::MissingIdentity)?;
        let profile = VisualEpisodeReplayProfile::new(
            kinetra_runtime::WorldMotionProfile::new(data.control_frame, data.minimum_confidence),
            kinetra_runtime::MotionVerifier::new(limits),
            visual,
        );
        Ok(Self {
            data,
            reader,
            profile,
        })
    }
    /// Decodes the independently supplied bounded configuration and validates it.
    /// # Errors
    /// Returns file/format/domain or cross-profile configuration failure.
    pub fn decode(bytes: &[u8]) -> Result<Self, VisualEpisodeTrustError> {
        Self::new(
            kinetra_protocol::decode_visual_replay_trust(bytes)
                .map_err(VisualEpisodeTrustError::Codec)?,
        )
    }
    /// Reads at most 8 KiB plus one oversize probe, then validates configuration.
    /// # Errors
    /// Preserves bounded I/O, format and named domain/configuration failure.
    pub fn read_from(reader: &mut impl Read) -> Result<Self, VisualEpisodeTrustError> {
        Self::new(
            kinetra_protocol::read_visual_replay_trust(reader)
                .map_err(VisualEpisodeTrustError::Codec)?,
        )
    }
    /// Writes and flushes validated config without claiming durability/authentication.
    /// # Errors
    /// Returns bounds or caller-supplied writer failure.
    pub fn write_to(&self, writer: &mut impl Write) -> Result<(), VisualEpisodeTrustError> {
        kinetra_protocol::write_visual_replay_trust(&self.data, writer)
            .map_err(VisualEpisodeTrustError::Codec)
    }
    /// Returns the identity-bound archive reader; reading alone proves no outcome.
    #[must_use]
    pub const fn reader(&self) -> VisualEpisodeReader {
        self.reader
    }
    /// Returns the immutable independent profile required by joint replay.
    #[must_use]
    pub const fn profile(&self) -> VisualEpisodeReplayProfile {
        self.profile
    }
}

/// Independently reviewed identity of one finite visual model owner.
/// This profile requires its complete initial-load/unload pair, not an upgrade history.
#[derive(Debug, Clone, Copy)]
pub struct VisualDeploymentExpectation {
    episode: kinetra_core::EpisodeId,
    resource: kinetra_core::ModelResourceRequirement,
}
impl VisualDeploymentExpectation {
    /// Constructs trusted deployment scope before reading any deployment artifact.
    /// # Errors
    /// Rejects missing episode or coordinator identity.
    pub fn new(
        episode: kinetra_core::EpisodeId,
        resource: kinetra_core::ModelResourceRequirement,
    ) -> Result<Self, VisualDeploymentReplayError> {
        if episode.as_u128() == 0 || resource.resource_id().as_u128() == 0 {
            return Err(VisualDeploymentReplayError::Identity);
        }
        Ok(Self { episode, resource })
    }
}
/// Failure to join original perception use to a complete finite deployment history.
#[derive(Debug)]
pub enum VisualDeploymentReplayError {
    /// Original independently configured visual/physical replay failed.
    Visual(VisualEpisodeReadError),
    /// Deployment generation, episode or coordinator contradicts trusted scope.
    Identity,
    /// History is not the exact committed initial-load/unload pair.
    History,
    /// Original candidate configuration differs from independent trust.
    Attempt,
    /// Candidate does not exactly match every bound physical publication.
    Publication,
    /// Model was not selected throughout its original use interval.
    Interval(kinetra_core::ModelDeploymentUseError),
    /// Physical skill invocation precedes recorded model retirement.
    ControlBeforeRetirement,
}
impl fmt::Display for VisualDeploymentReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "visual deployment replay rejected: {self:?}")
    }
}
impl Error for VisualDeploymentReplayError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Visual(e) => Some(e),
            Self::Interval(e) => Some(e),
            _ => None,
        }
    }
}
impl VisualEpisodeTrust {
    /// Replays visual/physical evidence and attributes its one original candidate
    /// to a complete independently scoped model deployment. No model/device runs.
    /// Requires an already footer-validated journal; raw-output hash checks,
    /// native rerun, authentication and live health are separate evidence.
    /// All publications must belong to this exact attempt. The finite owner must
    /// retire before physical skill invocation; no upgrade/fallback is inferred.
    /// # Errors
    /// Rejects original causal replay failure, foreign scope, incomplete lifecycle,
    /// changed original candidate, overlap/inactive revision or early physical work.
    pub fn replay_with_deployment<
        const CAPACITY: usize,
        const E: usize,
        const S: usize,
        const C: usize,
        const D: usize,
        const M: usize,
    >(
        &self,
        archive: &kinetra_protocol::VisualEpisodeArchive<E, S, C, D>,
        attempt: &kinetra_protocol::VisualAttemptArchive,
        journal: &kinetra_protocol::ModelDeploymentJournal<M>,
        expected: VisualDeploymentExpectation,
    ) -> Result<kinetra_runtime::ReplaySummary, VisualDeploymentReplayError> {
        use VisualDeploymentReplayError as R;
        use kinetra_core::{
            ExecutionEventKind, ExecutionEventPayload, ModelDeploymentAction,
            ModelDeploymentOutcome,
        };
        let summary = self
            .reader
            .replay::<CAPACITY, E, S, C, D>(archive, &self.profile)
            .map_err(R::Visual)?;
        let physical = archive.world().execution();
        let history = journal.history();
        if journal.generation() != self.data.generation
            || journal.episode_id() != expected.episode
            || [
                physical.episode_id(),
                archive.world().source().episode_id(),
                archive.calibration().episode_id(),
            ]
            .contains(&expected.episode)
            || history.resource() != expected.resource
            || history.model_id() != self.data.visual.model.model_id()
        {
            return Err(R::Identity);
        }
        let receipts = history.receipts();
        let revision = self.data.visual.model.revision();
        if receipts.len() != 2
            || receipts[0].action() != (ModelDeploymentAction::InitialLoad { target: revision })
            || receipts[1].action() != (ModelDeploymentAction::UnloadActive { target: revision })
            || receipts
                .iter()
                .any(|r| r.outcome() != ModelDeploymentOutcome::Committed)
            || history.snapshot().active().is_some()
            || history.snapshot().rollback().is_some()
        {
            return Err(R::History);
        }
        let spec = attempt.spec();
        let kinetra_protocol::VisualAttemptOutcome::Candidate(candidate) = &spec.outcome else {
            return Err(R::Attempt);
        };
        if spec.configured != self.data {
            return Err(R::Attempt);
        }
        let mut bound = false;
        for event in physical.events() {
            if let ExecutionEventPayload::WorldVisualPublicationBound { publication } =
                event.payload()
            {
                bound = true;
                if publication.input() != spec.request
                    || publication.projection() != **candidate
                    || Some(publication.completed_at()) != spec.native_completed_at
                    || publication.artifact() != self.data.visual.model.artifact_digest()
                    || publication.fields() != spec.fields
                {
                    return Err(R::Publication);
                }
            }
            if event.kind() == ExecutionEventKind::SkillInvoked
                && event
                    .evidence_at()
                    .checked_duration_since(receipts[1].completed_at())
                    .is_err()
            {
                return Err(R::ControlBeforeRetirement);
            }
        }
        if !bound {
            return Err(R::Publication);
        }
        history
            .validate_active_interval(
                spec.request.model_id(),
                spec.request.model_revision(),
                spec.request.requested_at(),
                spec.native_completed_at.ok_or(R::Attempt)?,
            )
            .map_err(R::Interval)?;
        Ok(summary)
    }
}

/// Offline SDK reader for a bounded physical/World/calibration archive.
///
/// Expected identities come from the composition owner's trusted configuration,
/// never the artifact being read. This validates structure/identity only: use
/// runtime joint replay with independent profiles before claiming an outcome.
/// Call outside control/async executor paths; this owns no socket or device.
#[derive(Debug, Clone, Copy)]
pub struct VisualEpisodeReader {
    runtime: RuntimeId,
    generation: RuntimeGenerationId,
    owner: kinetra_core::StateSourceId,
}
impl VisualEpisodeReader {
    /// Configures expected runtime/generation and independently trusted owner.
    /// # Errors
    /// Rejects a zero owner. Runtime/generation are validated domain newtypes.
    pub fn new(
        runtime: RuntimeId,
        generation: RuntimeGenerationId,
        owner: kinetra_core::StateSourceId,
    ) -> Result<Self, VisualEpisodeReadError> {
        if owner.as_u128() == 0 {
            return Err(VisualEpisodeReadError::MissingOwner);
        }
        Ok(Self {
            runtime,
            generation,
            owner,
        })
    }
    /// Reads bounded bytes and validates every member against configured identity.
    /// # Errors
    /// Returns bounded I/O/decoding/owner failure or exact runtime/generation mismatch.
    pub fn read<const E: usize, const S: usize, const C: usize, const D: usize>(
        &self,
        reader: &mut impl Read,
    ) -> Result<kinetra_protocol::VisualEpisodeArchive<E, S, C, D>, VisualEpisodeReadError> {
        let archive = kinetra_protocol::VisualEpisodeArchive::read_from(reader, self.owner)
            .map_err(VisualEpisodeReadError::Archive)?;
        self.validate_identity(&archive)?;
        Ok(archive)
    }
    /// Decodes already captured bytes without deriving trusted identity from them.
    /// # Errors
    /// Returns bounded decoding/owner failure or exact runtime/generation mismatch.
    pub fn decode<const E: usize, const S: usize, const C: usize, const D: usize>(
        &self,
        bytes: &[u8],
    ) -> Result<kinetra_protocol::VisualEpisodeArchive<E, S, C, D>, VisualEpisodeReadError> {
        let archive = kinetra_protocol::VisualEpisodeArchive::decode(bytes, self.owner)
            .map_err(VisualEpisodeReadError::Archive)?;
        self.validate_identity(&archive)?;
        Ok(archive)
    }
    /// Validates configured identity and independently supplied profiles before replay.
    ///
    /// This joins World, calibration and physical outcome through the existing
    /// runtime validator. It does not infer trust from the artifact, refresh time,
    /// rerun sensor/model data, or attribute optional model deployment history;
    /// those retain their separate qualification contracts. Call outside control.
    /// # Errors
    /// Rejects foreign runtime/generation/owner, malformed source and contradictory
    /// publication, motion, calibration, Stop or measured outcome evidence.
    pub fn replay<
        const CAPACITY: usize,
        const E: usize,
        const S: usize,
        const C: usize,
        const D: usize,
    >(
        &self,
        archive: &kinetra_protocol::VisualEpisodeArchive<E, S, C, D>,
        profile: &VisualEpisodeReplayProfile,
    ) -> Result<kinetra_runtime::ReplaySummary, VisualEpisodeReadError> {
        self.validate_identity(archive)?;
        let physical = archive.world().execution();
        let world = archive.world().source();
        let calibration = archive.calibration();
        let world = kinetra_runtime::WorldSourceHistory::new(
            world.events(),
            world.events().len() as u64,
            None,
        )
        .map_err(|error| {
            VisualEpisodeReadError::Replay(kinetra_runtime::CalibrationHistoryReplayError::World(
                error,
            ))
        })?;
        let calibration = kinetra_runtime::CalibrationSourceHistory::new(
            calibration.events(),
            calibration.events().len() as u64,
            None,
            self.owner,
        )
        .map_err(VisualEpisodeReadError::Replay)?;
        kinetra_runtime::CausalReplay::replay_world_with_visual_sources::<CAPACITY>(
            physical.execution_id(),
            physical.events(),
            None,
            world,
            &calibration,
            profile.config,
        )
        .map_err(VisualEpisodeReadError::Replay)
    }
    /// Joint-replays independently configured evidence before reading output metadata.
    /// Returns physical replay and exact output/episode binding as separate evidence.
    /// Raw-output hash validation and model rerun still belong to an offline adapter;
    /// this neither executes a model/device nor claims output authenticity/freshness.
    /// # Errors
    /// Rejects identity/profile/causal failure before output I/O, then bounded metadata
    /// or a foreign output episode/publication with its original nested cause.
    pub fn read_output<
        const CAPACITY: usize,
        const E: usize,
        const S: usize,
        const C: usize,
        const D: usize,
    >(
        &self,
        archive: &kinetra_protocol::VisualEpisodeArchive<E, S, C, D>,
        profile: &VisualEpisodeReplayProfile,
        reader: &mut impl Read,
    ) -> Result<VisualEpisodeOutputBinding, VisualEpisodeReadError> {
        let replay = self.replay::<CAPACITY, E, S, C, D>(archive, profile)?;
        let metadata = kinetra_protocol::VisualModelOutputArchive::read_from(reader)
            .map_err(VisualEpisodeReadError::Output)?;
        metadata
            .validate_episode(archive.world().execution())
            .map_err(VisualEpisodeReadError::Output)?;
        Ok(VisualEpisodeOutputBinding { replay, metadata })
    }
    fn validate_identity<const E: usize, const S: usize, const C: usize, const D: usize>(
        &self,
        archive: &kinetra_protocol::VisualEpisodeArchive<E, S, C, D>,
    ) -> Result<(), VisualEpisodeReadError> {
        let physical = archive.world().execution();
        if physical.runtime_id() != self.runtime {
            return Err(VisualEpisodeReadError::Runtime {
                expected: self.runtime,
                claimed: physical.runtime_id(),
            });
        }
        if physical.generation() != self.generation {
            return Err(VisualEpisodeReadError::Generation {
                expected: self.generation,
                claimed: physical.generation(),
            });
        }
        Ok(())
    }
}

/// Physical replay and external model-output binding, with distinct validation scope.
/// It contains no raw bytes, model/backend/device handles or live authority.
#[derive(Debug, Clone, Copy)]
pub struct VisualEpisodeOutputBinding {
    replay: kinetra_runtime::ReplaySummary,
    metadata: kinetra_protocol::VisualModelOutputArchive,
}
impl VisualEpisodeOutputBinding {
    /// Returns the separately established physical replay, including task termination.
    #[must_use]
    pub const fn replay(&self) -> kinetra_runtime::ReplaySummary {
        self.replay
    }
    /// Borrows the exact original publication and recorded external output digest.
    /// This metadata still requires raw hash validation and actual model rerun.
    #[must_use]
    pub const fn metadata(&self) -> &kinetra_protocol::VisualModelOutputArchive {
        &self.metadata
    }
}

/// Maximum preallocated publication-output metadata slots per visual recorder.
pub const MAX_VISUAL_OUTPUT_RECORDS: usize = 64;
/// Failure of bounded visual-output metadata capture or complete episode sealing.
#[derive(Debug)]
pub enum VisualOutputRecordingError {
    /// Capacity must be in 1..=64.
    Capacity,
    /// No metadata slot remains; loss is latched and sealing will fail.
    Full,
    /// Reused inference/execution identity has conflicting publication/output; loss is latched.
    Conflict,
    /// No publication output was captured or prior valid metadata was lost.
    Incomplete,
    /// A publication in physical evidence has no exact retained output metadata.
    MissingOutput,
    /// Publication differs from independently configured profile.
    Profile(kinetra_core::VisionContractError),
    /// Retained metadata cannot be bound to the selected complete physical archive.
    Archive(kinetra_protocol::VisualModelOutputArchiveError),
}
impl fmt::Display for VisualOutputRecordingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Capacity => f.write_str("visual output recording capacity must be in 1..=64"),
            Self::Full => f.write_str("visual output recording capacity exhausted"),
            Self::Conflict => {
                f.write_str("visual output inference identity was reused with conflicting evidence")
            }
            Self::Incomplete => f.write_str("visual output metadata recording is incomplete"),
            Self::MissingOutput => {
                f.write_str("physical publication has no retained output metadata")
            }
            Self::Profile(e) => write!(f, "visual output recording profile: {e}"),
            Self::Archive(e) => write!(f, "visual output recording episode: {e}"),
        }
    }
}
impl Error for VisualOutputRecordingError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Profile(e) => Some(e),
            Self::Archive(e) => Some(e),
            _ => None,
        }
    }
}
/// Preallocated, bounded producer metadata recorder; no raw data or file I/O.
/// Construct outside control. Record runs bounded work over at most 64 slots,
/// but model/native work and disk retention still run outside control. This records
/// accepted publications, not every failed/unpublished inference or raw capture time.
#[derive(Debug)]
pub struct VisualOutputRecorder {
    profile: kinetra_core::VisualPublicationProfile,
    slots: Box<
        [Option<(
            kinetra_core::WorldVisualPublication,
            kinetra_core::BulkDataDigest,
        )>],
    >,
    count: usize,
    lost: bool,
}
impl VisualOutputRecorder {
    /// Freezes independent visual configuration and allocates bounded empty slots.
    /// # Errors
    /// Rejects zero or more than 64 slots before allocation.
    pub fn new(
        profile: &kinetra_core::VisualPublicationProfile,
        capacity: usize,
    ) -> Result<Self, VisualOutputRecordingError> {
        if !(1..=MAX_VISUAL_OUTPUT_RECORDS).contains(&capacity) {
            return Err(VisualOutputRecordingError::Capacity);
        }
        Ok(Self {
            profile: *profile,
            slots: vec![None; capacity].into_boxed_slice(),
            count: 0,
            lost: false,
        })
    }
    /// Records exact publication/digest without allocation or I/O.
    /// Identical repeat is idempotent. Conflicting causal identity or exhausted
    /// capacity latches loss; no later seal can silently present the retained prefix.
    /// Invalid independent-profile input does not change previously valid recording.
    /// # Errors
    /// Rejects profile substitution, conflicting identity or full storage.
    pub fn record(
        &mut self,
        publication: &kinetra_core::WorldVisualPublication,
        output: kinetra_core::BulkDataDigest,
    ) -> Result<(), VisualOutputRecordingError> {
        publication
            .validate_profile(&self.profile)
            .map_err(VisualOutputRecordingError::Profile)?;
        for (previous, digest) in self.slots[..self.count].iter().flatten() {
            if previous.input().inference_id() == publication.input().inference_id()
                && previous.input().execution_id() == publication.input().execution_id()
            {
                if previous == publication && *digest == output {
                    return Ok(());
                }
                self.lost = true;
                return Err(VisualOutputRecordingError::Conflict);
            }
        }
        if self.count == self.slots.len() {
            self.lost = true;
            return Err(VisualOutputRecordingError::Full);
        }
        self.slots[self.count] = Some((*publication, output));
        self.count += 1;
        Ok(())
    }
    /// Borrows the number of retained metadata records; raw storage remains separate.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.count
    }
    /// Reports whether no metadata was captured; no complete recording is implied.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }
    /// Binds all retained outputs after complete physical evidence exists.
    /// Requires exact coverage of every physical visual publication, rejects lost
    /// metadata or an entry absent from that episode. Allocates only up to 64
    /// metadata records outside control, and performs no I/O/model execution.
    /// # Errors
    /// Rejects incomplete coverage, prior loss or foreign episode/publication.
    pub fn seal<const E: usize, const D: usize>(
        &self,
        archive: &kinetra_protocol::EpisodeArchive<E, D>,
    ) -> Result<VisualEpisodeOutputSet, VisualOutputRecordingError> {
        if self.lost || self.is_empty() {
            return Err(VisualOutputRecordingError::Incomplete);
        }
        for event in archive.events() {
            if let kinetra_core::ExecutionEventPayload::WorldVisualPublicationBound {
                publication,
            } = event.payload()
            {
                if !self.slots[..self.count]
                    .iter()
                    .flatten()
                    .any(|(record, _)| *record == publication)
                {
                    return Err(VisualOutputRecordingError::MissingOutput);
                }
            }
        }
        let mut metadata = Vec::with_capacity(self.count);
        for (publication, digest) in self.slots[..self.count].iter().flatten() {
            metadata.push(
                kinetra_protocol::VisualModelOutputArchive::new(archive, publication, *digest)
                    .map_err(VisualOutputRecordingError::Archive)?,
            );
        }
        Ok(VisualEpisodeOutputSet {
            metadata: metadata.into_boxed_slice(),
        })
    }
}
/// Immutable bounded metadata set associated with exact physical publications.
/// Completeness covers accepted physical publications only, not raw disk persistence,
/// unpublished inference attempts, model rerun or authenticated physical outcomes.
#[derive(Debug)]
pub struct VisualEpisodeOutputSet {
    metadata: Box<[kinetra_protocol::VisualModelOutputArchive]>,
}
impl VisualEpisodeOutputSet {
    /// Returns bounded retained metadata in producer capture order.
    #[must_use]
    pub fn iter(
        &self,
    ) -> impl ExactSizeIterator<Item = &kinetra_protocol::VisualModelOutputArchive> {
        self.metadata.iter()
    }
    /// Returns the number of exact episode-associated outputs.
    #[must_use]
    pub fn len(&self) -> usize {
        self.metadata.len()
    }
    /// Returns whether the set is empty; successful sealing normally excludes this.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.metadata.is_empty()
    }
}

/// One strictly typed public Agent message carried by a fixed protocol frame.
#[derive(Debug, Clone, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "one bounded immutable World selection stays inline without per-frame boxing"
)]
pub enum AgentFrame {
    /// Session-opening request.
    SessionOpen(AgentSessionOpen),
    /// Session acceptance response.
    SessionAccepted(AgentSessionAccepted),
    /// Session-opening rejection response.
    SessionRejected(AgentSessionRejected),
    /// Capability discovery request.
    CapabilityRequest(AgentCapabilityRequest),
    /// Capability discovery response with its session binding.
    CapabilitySnapshot {
        /// Session receiving the snapshot.
        session_id: kinetra_core::SessionId,
        /// Bounded semantic snapshot.
        snapshot: AgentCapabilitySnapshot,
    },
    /// Lease heartbeat.
    SessionHeartbeat(AgentSessionHeartbeat),
    /// Typed skill invocation request.
    InvokeSkill(AgentInvocationRequest),
    /// Invocation acceptance response.
    InvocationAccepted(AgentInvocationAccepted),
    /// Invocation admission rejection response.
    InvocationRejected(AgentInvocationRejected),
    /// Invocation progress response.
    InvocationProgress(AgentInvocationProgress),
    /// Invocation terminal receipt response.
    InvocationReceipt(AgentInvocationReceipt),
    /// Bounded semantic state request.
    StateRequest(AgentStateRequest),
    /// Bounded semantic state response.
    StateResponse(AgentStateResponse),
    /// Deterministic semantic state-read rejection.
    StateRejected(AgentStateRejected),
    /// Independently versioned readonly Memory query, no scope/profile selection.
    MemoryQuery(kinetra_protocol::AgentMemoryQueryRequest),
    /// Bounded historical response; never current-state or authority evidence.
    MemoryResponse(Box<kinetra_protocol::AgentMemoryQueryResponse>),
    /// Explicit original-cause refusal, including already-burned charges.
    MemoryRejected(kinetra_protocol::AgentMemoryQueryRejected),
    /// Original-task Context request with no caller-selected scope or profile.
    ContextQuery(kinetra_protocol::AgentContextQueryRequest),
    /// Complete bounded original context assertion; future delivery needs a fresh check.
    ContextResponse(Box<kinetra_protocol::AgentContextQueryResponse>),
    /// Explicit Context refusal preserving cause and any burned query charge.
    ContextRejected(kinetra_protocol::AgentContextQueryRejected),
}

impl AgentFrame {
    pub(crate) fn kind(&self) -> MessageKind {
        match self {
            Self::SessionOpen(_) => MessageKind::AgentSessionOpen,
            Self::SessionAccepted(_) => MessageKind::AgentSessionAccepted,
            Self::SessionRejected(_) => MessageKind::AgentSessionRejected,
            Self::CapabilityRequest(_) => MessageKind::AgentCapabilityRequest,
            Self::CapabilitySnapshot { .. } => MessageKind::AgentCapabilitySnapshot,
            Self::SessionHeartbeat(_) => MessageKind::AgentSessionHeartbeat,
            Self::InvokeSkill(_) => MessageKind::AgentInvokeSkill,
            Self::InvocationAccepted(_) => MessageKind::AgentInvocationAccepted,
            Self::InvocationRejected(_) => MessageKind::AgentInvocationRejected,
            Self::InvocationProgress(_) => MessageKind::AgentInvocationProgress,
            Self::InvocationReceipt(_) => MessageKind::AgentInvocationReceipt,
            Self::StateRequest(_) => MessageKind::AgentStateRequest,
            Self::StateResponse(_) => MessageKind::AgentStateResponse,
            Self::StateRejected(_) => MessageKind::AgentStateRejected,
            Self::MemoryQuery(_) => MessageKind::AgentMemoryQuery,
            Self::MemoryResponse(_) => MessageKind::AgentMemoryResponse,
            Self::MemoryRejected(_) => MessageKind::AgentMemoryRejected,
            Self::ContextQuery(_) => MessageKind::AgentContextQuery,
            Self::ContextResponse(_) => MessageKind::AgentContextResponse,
            Self::ContextRejected(_) => MessageKind::AgentContextRejected,
        }
    }
}

/// A decoded Agent frame together with its causal transport metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentFrameEnvelope {
    correlation_id: CorrelationId,
    frame: AgentFrame,
    sequence: ProtocolSequence,
}

impl AgentFrameEnvelope {
    fn new(header: Header, frame: AgentFrame) -> Self {
        Self {
            correlation_id: header.correlation_id(),
            frame,
            sequence: header.sequence(),
        }
    }

    /// Returns the fixed-header causal correlation identity.
    #[must_use]
    pub const fn correlation_id(&self) -> CorrelationId {
        self.correlation_id
    }

    /// Returns the strictly advancing transport sequence.
    #[must_use]
    pub const fn sequence(&self) -> ProtocolSequence {
        self.sequence
    }

    /// Returns the strictly converted Agent message.
    #[must_use]
    pub fn frame(&self) -> &AgentFrame {
        &self.frame
    }

    /// Consumes the envelope and returns its typed message.
    #[must_use]
    pub fn into_frame(self) -> AgentFrame {
        self.frame
    }
}

/// Error raised while framing or strictly converting one Agent message.
#[derive(Debug)]
pub enum AgentFrameError {
    /// Fixed-header, bounded-I/O, or Protobuf failure.
    Io(FrameIoError),
    /// Strict public Agent DTO validation failure.
    Protocol(AgentProtocolError),
    /// Strict bounded Agent state projection validation failure.
    State(AgentStateWireError),
    /// Strict independently versioned bounded Memory read validation failed.
    Memory(kinetra_protocol::AgentMemoryWireError),
    /// Strict bounded independently versioned Context read validation failed.
    Context(kinetra_protocol::AgentContextWireError),
}

impl fmt::Display for AgentFrameError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "Agent frame I/O failed: {error}"),
            Self::Protocol(error) => write!(formatter, "Agent frame validation failed: {error}"),
            Self::State(error) => write!(formatter, "Agent state frame validation failed: {error}"),
            Self::Memory(error) => {
                write!(formatter, "Agent memory frame validation failed: {error}")
            }
            Self::Context(error) => {
                write!(formatter, "Agent context frame validation failed: {error}")
            }
        }
    }
}

impl Error for AgentFrameError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Protocol(error) => Some(error),
            Self::State(error) => Some(error),
            Self::Memory(error) => Some(error),
            Self::Context(error) => Some(error),
        }
    }
}

impl From<FrameIoError> for AgentFrameError {
    fn from(error: FrameIoError) -> Self {
        Self::Io(error)
    }
}

impl From<AgentProtocolError> for AgentFrameError {
    fn from(error: AgentProtocolError) -> Self {
        Self::Protocol(error)
    }
}

/// Reusable reader for bounded public Agent frames.
pub struct AgentFrameReader {
    reader: FrameReader,
}

impl AgentFrameReader {
    /// Creates a reader bound to one runtime/generation identity pair.
    #[must_use]
    pub fn new(runtime_id: RuntimeId, generation_id: RuntimeGenerationId) -> Self {
        Self {
            reader: FrameReader::new(runtime_id, generation_id),
        }
    }

    /// Takes ownership of a commissioned protocol reader without resetting its
    /// runtime, generation, expected sequence or reusable bounded body buffer.
    /// Use after private handshake/discovery on the same protocol direction.
    /// This does not authenticate peers or recover a failed transport.
    #[must_use]
    pub const fn from_protocol_reader(reader: FrameReader) -> Self {
        Self { reader }
    }

    /// Returns the same reader with its current identity and next sequence.
    /// Later private evidence/ACK messages remain in the original direction.
    /// Ownership is moved, never cloned; no sequence is recreated from a header.
    #[must_use]
    pub fn into_protocol_reader(self) -> FrameReader {
        self.reader
    }

    /// Reads one frame, validating its fixed header before body conversion.
    ///
    /// # Errors
    ///
    /// Returns [`AgentFrameError`] for any framing, size, ordering, or DTO
    /// validation failure. A malformed frame must terminate the transport
    /// rather than being retried with a different schema.
    pub fn read(&mut self, source: &mut impl Read) -> Result<AgentFrameEnvelope, AgentFrameError> {
        let (header, wire) = self.reader.read_with(source, |header, bytes| {
            let frame = match header.kind() {
                MessageKind::AgentSessionOpen => {
                    WireAgentFrame::SessionOpen(kinetra_protocol::decode_body(bytes)?)
                }
                MessageKind::AgentSessionAccepted => {
                    WireAgentFrame::SessionAccepted(kinetra_protocol::decode_body(bytes)?)
                }
                MessageKind::AgentSessionRejected => {
                    WireAgentFrame::SessionRejected(kinetra_protocol::decode_body(bytes)?)
                }
                MessageKind::AgentCapabilityRequest => {
                    WireAgentFrame::CapabilityRequest(kinetra_protocol::decode_body(bytes)?)
                }
                MessageKind::AgentCapabilitySnapshot => {
                    WireAgentFrame::CapabilitySnapshot(kinetra_protocol::decode_body(bytes)?)
                }
                MessageKind::AgentSessionHeartbeat => {
                    WireAgentFrame::SessionHeartbeat(kinetra_protocol::decode_body(bytes)?)
                }
                MessageKind::AgentInvokeSkill => {
                    WireAgentFrame::InvokeSkill(kinetra_protocol::decode_body(bytes)?)
                }
                MessageKind::AgentInvocationAccepted => {
                    WireAgentFrame::InvocationAccepted(kinetra_protocol::decode_body(bytes)?)
                }
                MessageKind::AgentInvocationRejected => {
                    WireAgentFrame::InvocationRejected(kinetra_protocol::decode_body(bytes)?)
                }
                MessageKind::AgentInvocationProgress => {
                    WireAgentFrame::InvocationProgress(kinetra_protocol::decode_body(bytes)?)
                }
                MessageKind::AgentInvocationReceipt => {
                    WireAgentFrame::InvocationReceipt(kinetra_protocol::decode_body(bytes)?)
                }
                MessageKind::AgentStateRequest => {
                    WireAgentFrame::StateRequest(kinetra_protocol::decode_body(bytes)?)
                }
                MessageKind::AgentStateResponse => {
                    WireAgentFrame::StateResponse(kinetra_protocol::decode_body(bytes)?)
                }
                MessageKind::AgentStateRejected => {
                    WireAgentFrame::StateRejected(kinetra_protocol::decode_body(bytes)?)
                }
                kind @ (MessageKind::AgentMemoryQuery
                | MessageKind::AgentMemoryResponse
                | MessageKind::AgentMemoryRejected) => {
                    WireAgentFrame::Memory(memory_frame::decode(kind, bytes))
                }
                kind @ (MessageKind::AgentContextQuery
                | MessageKind::AgentContextResponse
                | MessageKind::AgentContextRejected) => {
                    WireAgentFrame::Context(context_frame::decode(kind, bytes))
                }
                actual => {
                    return Err(FrameIoError::UnexpectedKind {
                        expected: MessageKind::AgentSessionOpen,
                        actual,
                    });
                }
            };
            Ok((header, frame))
        })?;
        let frame = wire.into_frame().map_err(|error| match error {
            WireAgentFrameError::Protocol(error) => AgentFrameError::Protocol(error),
            WireAgentFrameError::State(error) => AgentFrameError::State(error),
            WireAgentFrameError::Memory(error) => AgentFrameError::Memory(error),
            WireAgentFrameError::Context(error) => AgentFrameError::Context(error),
        })?;
        frame.validate_causal_id(header.correlation_id())?;
        Ok(AgentFrameEnvelope::new(header, frame))
    }
}

/// Reusable writer for bounded public Agent frames.
pub struct AgentFrameWriter {
    writer: FrameWriter,
}

impl AgentFrameWriter {
    /// Creates a writer bound to one runtime/generation identity pair.
    #[must_use]
    pub fn new(runtime_id: RuntimeId, generation_id: RuntimeGenerationId) -> Self {
        Self {
            writer: FrameWriter::new(runtime_id, generation_id),
        }
    }

    /// Takes ownership of a commissioned protocol writer, preserving its exact
    /// runtime, generation, next sequence and reusable bounded body buffer.
    /// No new stream, identity, sequence or authority is created.
    #[must_use]
    pub const fn from_protocol_writer(writer: FrameWriter) -> Self {
        Self { writer }
    }

    /// Returns the same writer after public messages for subsequent private
    /// evidence/ACK messages in the original direction. No sequence is reset.
    #[must_use]
    pub fn into_protocol_writer(self) -> FrameWriter {
        self.writer
    }

    /// Encodes one strictly typed Agent frame with the supplied correlation.
    ///
    /// # Errors
    ///
    /// Returns [`AgentFrameError::Io`] when the fixed body bound or output
    /// stream rejects the frame.
    pub fn write(
        &mut self,
        target: &mut impl Write,
        correlation_id: CorrelationId,
        frame: &AgentFrame,
    ) -> Result<Header, AgentFrameError> {
        frame.validate_causal_id(correlation_id)?;
        let header = match frame {
            AgentFrame::SessionOpen(value) => self.writer.write(
                target,
                frame.kind(),
                correlation_id,
                &encode_agent_session_open(value),
            )?,
            AgentFrame::SessionAccepted(value) => self.writer.write(
                target,
                frame.kind(),
                correlation_id,
                &encode_agent_session_accepted(*value),
            )?,
            AgentFrame::SessionRejected(value) => self.writer.write(
                target,
                frame.kind(),
                correlation_id,
                &encode_agent_session_rejected(*value),
            )?,
            AgentFrame::CapabilityRequest(value) => self.writer.write(
                target,
                frame.kind(),
                correlation_id,
                &encode_agent_capability_request(*value),
            )?,
            AgentFrame::CapabilitySnapshot {
                session_id,
                snapshot,
            } => self.writer.write(
                target,
                frame.kind(),
                correlation_id,
                &encode_agent_capability_snapshot(*session_id, snapshot),
            )?,
            AgentFrame::SessionHeartbeat(value) => self.writer.write(
                target,
                frame.kind(),
                correlation_id,
                &encode_agent_session_heartbeat(*value),
            )?,
            AgentFrame::InvokeSkill(value) => self.writer.write(
                target,
                frame.kind(),
                correlation_id,
                &encode_agent_invocation(*value),
            )?,
            AgentFrame::InvocationAccepted(value) => self.writer.write(
                target,
                frame.kind(),
                correlation_id,
                &encode_agent_invocation_accepted(*value),
            )?,
            AgentFrame::InvocationRejected(value) => self.writer.write(
                target,
                frame.kind(),
                correlation_id,
                &encode_agent_invocation_rejected(*value),
            )?,
            AgentFrame::InvocationProgress(value) => self.writer.write(
                target,
                frame.kind(),
                correlation_id,
                &encode_agent_invocation_progress(*value),
            )?,
            AgentFrame::InvocationReceipt(value) => self.writer.write(
                target,
                frame.kind(),
                correlation_id,
                &encode_agent_invocation_receipt(*value),
            )?,
            AgentFrame::StateRequest(value) => self.writer.write(
                target,
                frame.kind(),
                correlation_id,
                &encode_agent_state_request(*value),
            )?,
            AgentFrame::StateResponse(value) => self.writer.write(
                target,
                frame.kind(),
                correlation_id,
                &encode_agent_state_response(value),
            )?,
            AgentFrame::StateRejected(value) => self.writer.write(
                target,
                frame.kind(),
                correlation_id,
                &encode_agent_state_rejected(*value),
            )?,
            AgentFrame::MemoryQuery(_)
            | AgentFrame::MemoryResponse(_)
            | AgentFrame::MemoryRejected(_)
            | AgentFrame::ContextQuery(_)
            | AgentFrame::ContextResponse(_)
            | AgentFrame::ContextRejected(_) => {
                context_frame::write_query(&mut self.writer, target, correlation_id, frame)?
            }
        };
        Ok(header)
    }
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests {
    use std::io::Cursor;

    use crate::{
        AgentGripperState, AgentState, AgentStateQuery, AgentStateRejected, AgentStateRequest,
        AgentStateResponse, AgentWorldScene,
    };
    use kinetra_core::{
        CancellationSupport, CapabilityDescriptor, CapabilityId, ClockDomain, CorrelationId,
        DeviceId, ExecutionId, FrameId, GripperForce, GripperObservation, GripperVelocity,
        GripperWidth, InvocationId, LifecycleState, OperatingMode, PlanarPose, PrincipalId,
        SessionId, SkillDescriptor, SkillId, SkillProgressVersion, SkillRevision, SkillRunOutcome,
        StateFieldId, StateSnapshot, StateSourceId, StateVersion, Timestamp,
    };
    use kinetra_protocol::{
        AgentCapabilityRequest, AgentCapabilitySnapshot, AgentInvocationArguments,
        AgentInvocationPhase, AgentInvocationProgress, AgentInvocationReceipt,
        AgentInvocationRejected, AgentRejectionCode, AgentSessionAccepted, AgentSessionOpen,
        AgentSessionRejected, CapabilityManifestSnapshot, FrameWriter, MessageKind,
        decode_agent_capability_snapshot, encode_agent_capability_snapshot,
        encode_agent_invocation,
    };

    use super::*;

    fn runtime() -> RuntimeId {
        RuntimeId::new(1).expect("runtime")
    }

    fn generation() -> RuntimeGenerationId {
        RuntimeGenerationId::new(2).expect("generation")
    }
    const SESSION: SessionId = SessionId::from_u128(3);
    const PRINCIPAL: PrincipalId = PrincipalId::from_u128(4);
    const CAPABILITY: CapabilityId = CapabilityId::from_u128(5);
    const DEVICE: DeviceId = DeviceId::from_u128(6);
    const SKILL: SkillId = SkillId::from_u128(7);
    const INVOCATION: InvocationId = InvocationId::from_u128(8);

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::monotonic(9).expect("clock"), nanos)
    }

    #[test]
    fn protocol_handoff_preserves_sequence_identity_and_correlation_both_ways() {
        let correlation = CorrelationId::new(88).expect("correlation");
        let private = kinetra_protocol::wire::DiscoveryRequest::default();
        let public = AgentFrame::CapabilityRequest(
            AgentCapabilityRequest::new(SESSION).expect("capability request"),
        );
        let mut bytes = Vec::new();
        let mut writer = FrameWriter::new(runtime(), generation());
        let first = writer
            .write(
                &mut bytes,
                MessageKind::DiscoveryRequest,
                correlation,
                &private,
            )
            .expect("private first");
        let mut writer = AgentFrameWriter::from_protocol_writer(writer);
        let second = writer
            .write(&mut bytes, correlation, &public)
            .expect("public second");
        let mut writer = writer.into_protocol_writer();
        let third = writer
            .write(
                &mut bytes,
                MessageKind::DiscoveryRequest,
                correlation,
                &private,
            )
            .expect("private third");
        let fourth = AgentFrameWriter::from_protocol_writer(writer)
            .write(&mut bytes, correlation, &public)
            .expect("public fourth");
        for (index, header) in [first, second, third, fourth].iter().enumerate() {
            assert_eq!(header.sequence().get(), index as u64 + 1);
            assert_eq!(header.runtime_id(), runtime());
            assert_eq!(header.generation_id(), generation());
            assert_eq!(header.correlation_id(), correlation);
        }
        let mut cursor = Cursor::new(bytes);
        let mut reader = FrameReader::new(runtime(), generation());
        assert_eq!(
            reader
                .read::<kinetra_protocol::wire::DiscoveryRequest>(
                    &mut cursor,
                    MessageKind::DiscoveryRequest
                )
                .expect("private first")
                .header
                .sequence()
                .get(),
            1
        );
        let mut reader = AgentFrameReader::from_protocol_reader(reader);
        let second = reader.read(&mut cursor).expect("public second");
        assert_eq!(second.sequence().get(), 2);
        assert_eq!(second.correlation_id(), correlation);
        assert_eq!(second.frame(), &public);
        let mut reader = reader.into_protocol_reader();
        assert_eq!(
            reader
                .read::<kinetra_protocol::wire::DiscoveryRequest>(
                    &mut cursor,
                    MessageKind::DiscoveryRequest
                )
                .expect("private third")
                .header
                .sequence()
                .get(),
            3
        );
        let fourth = AgentFrameReader::from_protocol_reader(reader)
            .read(&mut cursor)
            .expect("public fourth");
        assert_eq!(fourth.sequence().get(), 4);
        assert_eq!(fourth.correlation_id(), correlation);
        assert_eq!(fourth.frame(), &public);
    }

    #[test]
    fn protocol_handoff_refuses_replay_and_foreign_commissioned_identity() {
        for (runtime_id, generation_id, expected) in [
            (
                runtime(),
                generation(),
                kinetra_protocol::HeaderError::Sequence {
                    expected: 2,
                    actual: 1,
                },
            ),
            (
                RuntimeId::new(99).expect("foreign runtime"),
                generation(),
                kinetra_protocol::HeaderError::RuntimeMismatch,
            ),
            (
                runtime(),
                RuntimeGenerationId::new(99).expect("foreign generation"),
                kinetra_protocol::HeaderError::GenerationMismatch,
            ),
        ] {
            let correlation = CorrelationId::new(88).expect("correlation");
            let mut bytes = Vec::new();
            FrameWriter::new(runtime(), generation())
                .write(
                    &mut bytes,
                    MessageKind::DiscoveryRequest,
                    correlation,
                    &kinetra_protocol::wire::DiscoveryRequest::default(),
                )
                .expect("private first");
            AgentFrameWriter::new(runtime_id, generation_id)
                .write(
                    &mut bytes,
                    correlation,
                    &AgentFrame::CapabilityRequest(
                        AgentCapabilityRequest::new(SESSION).expect("capability request"),
                    ),
                )
                .expect("foreign or replayed public frame");
            let mut cursor = Cursor::new(bytes);
            let mut reader = FrameReader::new(runtime(), generation());
            reader
                .read::<kinetra_protocol::wire::DiscoveryRequest>(
                    &mut cursor,
                    MessageKind::DiscoveryRequest,
                )
                .expect("private first");
            let error = AgentFrameReader::from_protocol_reader(reader)
                .read(&mut cursor)
                .expect_err("commissioned context must survive transfer");
            assert!(
                matches!(error, AgentFrameError::Io(FrameIoError::Header(actual)) if actual == expected)
            );
        }
    }

    fn snapshot() -> AgentCapabilitySnapshot {
        let capability = CapabilityDescriptor::new(
            CAPABILITY,
            DEVICE,
            LifecycleState::Running,
            OperatingMode::Autonomous,
            false,
        );
        let skill = SkillDescriptor::new(
            SKILL,
            SkillRevision::new(1).expect("revision"),
            &[CAPABILITY],
            kinetra_core::SkillRequirementLimit::new(1).expect("limit"),
            CancellationSupport::Supported,
        )
        .expect("skill");
        let manifest = CapabilityManifestSnapshot::new(&[capability], &[skill]).expect("manifest");
        AgentCapabilitySnapshot::from_manifest(&manifest)
    }

    fn gripper_state_response() -> AgentStateResponse {
        let state = AgentGripperState::new(
            StateFieldId::from_u128(13),
            StateSnapshot::with_ttl(
                GripperObservation::new(
                    DEVICE,
                    time(8),
                    GripperWidth::new(18.0).expect("width"),
                    GripperForce::new(2.0).expect("force"),
                    GripperVelocity::new(0.0).expect("velocity"),
                    true,
                ),
                StateVersion::new(2),
                StateSourceId::from_u128(14),
                time(8),
                std::time::Duration::from_nanos(100),
            )
            .expect("gripper snapshot"),
            time(9),
        )
        .expect("gripper state");
        AgentStateResponse::new(
            SESSION,
            AgentStateQuery::GripperState,
            time(9),
            AgentState::GripperState(Box::new(state)),
        )
        .expect("state response")
    }

    fn world_state_response() -> AgentStateResponse {
        AgentStateResponse::new(
            SESSION,
            AgentStateQuery::WorldScene,
            time(9),
            AgentState::WorldScene(
                AgentWorldScene::new(kinetra_core::WorldSceneRevision::new(1), time(9), &[])
                    .expect("empty scene"),
            ),
        )
        .expect("state response")
    }

    fn frames() -> Vec<AgentFrame> {
        let snapshot = snapshot();
        vec![
            AgentFrame::SessionOpen(
                AgentSessionOpen::new(PRINCIPAL, &[7; 16], time(1), time(20)).expect("open"),
            ),
            AgentFrame::SessionAccepted(
                AgentSessionAccepted::new(SESSION, time(2), time(20), snapshot.digest())
                    .expect("accepted"),
            ),
            AgentFrame::CapabilityRequest(
                AgentCapabilityRequest::new(SESSION).expect("capability request"),
            ),
            AgentFrame::CapabilitySnapshot {
                session_id: SESSION,
                snapshot,
            },
            AgentFrame::SessionHeartbeat(
                AgentSessionHeartbeat::new(SESSION, time(3), time(30)).expect("heartbeat"),
            ),
            AgentFrame::InvokeSkill(
                AgentInvocationRequest::new(
                    SESSION,
                    INVOCATION,
                    CorrelationId::new(10).expect("correlation"),
                    SKILL,
                    SkillRevision::new(1).expect("revision"),
                    time(4),
                    time(19),
                    AgentInvocationArguments::MotionMoveTo(
                        PlanarPose::new(FrameId::from_u128(11), 1.0, 2.0, 0.1).expect("pose"),
                    ),
                )
                .expect("invocation"),
            ),
            AgentFrame::InvocationAccepted(
                AgentInvocationAccepted::new(
                    SESSION,
                    INVOCATION,
                    ExecutionId::from_u128(12),
                    time(5),
                )
                .expect("accepted"),
            ),
            AgentFrame::SessionRejected(AgentSessionRejected::new(AgentRejectionCode::Busy)),
            AgentFrame::InvocationProgress(
                AgentInvocationProgress::new(
                    SESSION,
                    INVOCATION,
                    ExecutionId::from_u128(12),
                    SkillProgressVersion::INITIAL,
                    time(6),
                    AgentInvocationPhase::Ready,
                )
                .expect("progress"),
            ),
            AgentFrame::InvocationRejected(
                AgentInvocationRejected::new(
                    SESSION,
                    INVOCATION,
                    AgentRejectionCode::Busy,
                    time(6),
                )
                .expect("rejection"),
            ),
            AgentFrame::InvocationReceipt(
                AgentInvocationReceipt::new(
                    SESSION,
                    INVOCATION,
                    ExecutionId::from_u128(12),
                    SkillRunOutcome::Succeeded,
                    time(7),
                    1,
                )
                .expect("receipt"),
            ),
            AgentFrame::StateRequest(
                AgentStateRequest::new(SESSION, AgentStateQuery::RobotKinematics, time(8))
                    .expect("state request"),
            ),
            AgentFrame::StateResponse(world_state_response()),
            AgentFrame::StateResponse(gripper_state_response()),
            AgentFrame::StateRejected(
                AgentStateRejected::new(SESSION, AgentRejectionCode::Expired, time(10))
                    .expect("state rejection"),
            ),
        ]
    }

    #[test]
    fn agent_frames_round_trip_with_fixed_identity_and_sequences() {
        let expected = frames();
        let mut writer = AgentFrameWriter::new(runtime(), generation());
        let mut bytes = Vec::new();
        for (index, frame) in expected.iter().enumerate() {
            let correlation = match frame {
                AgentFrame::InvokeSkill(request) => request.correlation_id(),
                _ => CorrelationId::new(100 + index as u128).expect("correlation"),
            };
            writer
                .write(&mut bytes, correlation, frame)
                .expect("frame write");
        }

        let mut reader = AgentFrameReader::new(runtime(), generation());
        let mut source = Cursor::new(bytes);
        let mut actual = Vec::with_capacity(expected.len());
        for (index, frame) in expected.iter().enumerate() {
            let envelope = reader.read(&mut source).expect("frame read");
            let expected_correlation = match frame {
                AgentFrame::InvokeSkill(request) => request.correlation_id(),
                _ => CorrelationId::new(100 + index as u128).expect("correlation"),
            };
            assert_eq!(envelope.correlation_id(), expected_correlation);
            assert_eq!(envelope.sequence().get(), index as u64 + 1);
            actual.push(envelope.into_frame());
        }
        assert_eq!(actual, expected);
    }

    #[test]
    fn agent_frame_reader_rejects_private_message_kinds() {
        let mut writer = kinetra_protocol::FrameWriter::new(runtime(), generation());
        let mut bytes = Vec::new();
        writer
            .write(
                &mut bytes,
                kinetra_protocol::MessageKind::DiscoveryRequest,
                CorrelationId::new(100).expect("correlation"),
                &kinetra_protocol::wire::DiscoveryRequest {},
            )
            .expect("private frame");
        let mut reader = AgentFrameReader::new(runtime(), generation());
        assert!(matches!(
            reader.read(&mut Cursor::new(bytes)),
            Err(AgentFrameError::Io(FrameIoError::UnexpectedKind { .. }))
        ));
    }

    #[test]
    fn agent_snapshot_decoder_rejects_digest_shape_and_requirement_substitution() {
        let mut body = encode_agent_capability_snapshot(SESSION, &snapshot());
        body.capability_digest = vec![0; 31];
        assert!(matches!(
            decode_agent_capability_snapshot(body),
            Err(kinetra_protocol::AgentProtocolError::DigestLength(31))
        ));

        let mut body = encode_agent_capability_snapshot(SESSION, &snapshot());
        body.skills[0].required_capability_ids[0] = vec![0; 16];
        assert!(matches!(
            decode_agent_capability_snapshot(body),
            Err(kinetra_protocol::AgentProtocolError::ZeroIdentifier(
                "capability_id"
            ))
        ));
    }

    #[test]
    fn agent_frame_writer_rejects_correlation_substitution() {
        let Some(request) = frames().into_iter().find_map(|frame| match frame {
            AgentFrame::InvokeSkill(request) => Some(request),
            _ => None,
        }) else {
            panic!("test frame set includes an invocation");
        };
        let mut writer = AgentFrameWriter::new(runtime(), generation());
        let result = writer.write(
            &mut Cursor::new(Vec::new()),
            CorrelationId::new(99).expect("correlation"),
            &AgentFrame::InvokeSkill(request),
        );
        assert!(matches!(
            result,
            Err(AgentFrameError::Protocol(
                kinetra_protocol::AgentProtocolError::CorrelationMismatch { .. }
            ))
        ));
    }

    #[test]
    fn agent_frame_reader_rejects_correlation_substitution() {
        let Some(request) = frames().into_iter().find_map(|frame| match frame {
            AgentFrame::InvokeSkill(request) => Some(request),
            _ => None,
        }) else {
            panic!("test frame set includes an invocation");
        };
        let mut bytes = Vec::new();
        let mut private_writer = FrameWriter::new(runtime(), generation());
        private_writer
            .write(
                &mut bytes,
                MessageKind::AgentInvokeSkill,
                CorrelationId::new(99).expect("correlation"),
                &encode_agent_invocation(request),
            )
            .expect("private writer emits a valid frame");
        let mut reader = AgentFrameReader::new(runtime(), generation());
        assert!(matches!(
            reader.read(&mut Cursor::new(bytes)),
            Err(AgentFrameError::Protocol(
                kinetra_protocol::AgentProtocolError::CorrelationMismatch { .. }
            ))
        ));
    }
}

enum WireAgentFrame {
    SessionOpen(kinetra_protocol::agent_wire::OpenSession),
    SessionAccepted(kinetra_protocol::agent_wire::SessionAccepted),
    SessionRejected(kinetra_protocol::agent_wire::SessionRejected),
    CapabilityRequest(kinetra_protocol::agent_wire::CapabilityRequest),
    CapabilitySnapshot(kinetra_protocol::agent_wire::CapabilitySnapshot),
    SessionHeartbeat(kinetra_protocol::agent_wire::SessionHeartbeat),
    InvokeSkill(kinetra_protocol::agent_wire::InvokeSkill),
    InvocationAccepted(kinetra_protocol::agent_wire::InvocationAccepted),
    InvocationRejected(kinetra_protocol::agent_wire::InvocationRejected),
    InvocationProgress(kinetra_protocol::agent_wire::InvocationProgress),
    InvocationReceipt(kinetra_protocol::agent_wire::InvocationReceipt),
    StateRequest(kinetra_protocol::agent_wire::StateRequest),
    StateResponse(kinetra_protocol::agent_wire::StateResponse),
    StateRejected(kinetra_protocol::agent_wire::StateRejected),
    Memory(memory_frame::MemoryWireFrame),
    Context(context_frame::ContextWireFrame),
}

enum WireAgentFrameError {
    Protocol(AgentProtocolError),
    State(AgentStateWireError),
    Memory(kinetra_protocol::AgentMemoryWireError),
    Context(kinetra_protocol::AgentContextWireError),
}

impl WireAgentFrame {
    fn into_frame(self) -> Result<AgentFrame, WireAgentFrameError> {
        match self {
            Self::Memory(value) => value.0.map_err(WireAgentFrameError::Memory),
            Self::Context(value) => value.0.map_err(WireAgentFrameError::Context),
            Self::SessionOpen(value) => Ok(AgentFrame::SessionOpen(
                decode_agent_session_open(value).map_err(WireAgentFrameError::Protocol)?,
            )),
            Self::SessionAccepted(value) => Ok(AgentFrame::SessionAccepted(
                decode_agent_session_accepted(value).map_err(WireAgentFrameError::Protocol)?,
            )),
            Self::SessionRejected(value) => Ok(AgentFrame::SessionRejected(
                decode_agent_session_rejected(value).map_err(WireAgentFrameError::Protocol)?,
            )),
            Self::CapabilityRequest(value) => Ok(AgentFrame::CapabilityRequest(
                decode_agent_capability_request(&value).map_err(WireAgentFrameError::Protocol)?,
            )),
            Self::CapabilitySnapshot(value) => {
                let (session_id, snapshot) = decode_agent_capability_snapshot(value)
                    .map_err(WireAgentFrameError::Protocol)?;
                Ok(AgentFrame::CapabilitySnapshot {
                    session_id,
                    snapshot,
                })
            }
            Self::SessionHeartbeat(value) => Ok(AgentFrame::SessionHeartbeat(
                decode_agent_session_heartbeat(value).map_err(WireAgentFrameError::Protocol)?,
            )),
            Self::InvokeSkill(value) => Ok(AgentFrame::InvokeSkill(
                decode_agent_invocation(value).map_err(WireAgentFrameError::Protocol)?,
            )),
            Self::InvocationAccepted(value) => Ok(AgentFrame::InvocationAccepted(
                decode_agent_invocation_accepted(value).map_err(WireAgentFrameError::Protocol)?,
            )),
            Self::InvocationRejected(value) => Ok(AgentFrame::InvocationRejected(
                decode_agent_invocation_rejected(value).map_err(WireAgentFrameError::Protocol)?,
            )),
            Self::InvocationProgress(value) => Ok(AgentFrame::InvocationProgress(
                decode_agent_invocation_progress(value).map_err(WireAgentFrameError::Protocol)?,
            )),
            Self::InvocationReceipt(value) => Ok(AgentFrame::InvocationReceipt(
                decode_agent_invocation_receipt(value).map_err(WireAgentFrameError::Protocol)?,
            )),
            Self::StateRequest(value) => Ok(AgentFrame::StateRequest(
                decode_agent_state_request(value).map_err(WireAgentFrameError::State)?,
            )),
            Self::StateResponse(value) => Ok(AgentFrame::StateResponse(
                decode_agent_state_response(value).map_err(WireAgentFrameError::State)?,
            )),
            Self::StateRejected(value) => Ok(AgentFrame::StateRejected(
                decode_agent_state_rejected(value).map_err(WireAgentFrameError::State)?,
            )),
        }
    }
}
