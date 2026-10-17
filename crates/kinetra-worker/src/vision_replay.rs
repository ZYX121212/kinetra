//! Read-only reproduction of a finite archived visual task, never a live source.
use super::{BootstrapError, known_answer, read_profile, resources};
use kinetra_onnx::{OnnxVisionConfig, OnnxVisionProbabilities};
use kinetra_protocol::VisualReplayTrustData;
use std::{error::Error, fmt, fs::File, path::PathBuf, time::Instant};

/// Offline frozen-task reproduction; creates no device, World publisher or endpoint.
pub(crate) fn replay_files(
    arguments: impl Iterator<Item = String>,
) -> Result<kinetra_runtime::ReplayPhase, BootstrapError> {
    use kinetra_core::{ModelInferenceBackend, Timestamp};
    let paths: Vec<_> = arguments.take(5).map(PathBuf::from).collect();
    if paths.len() != 4 || paths.iter().any(|path| !path.is_absolute()) {
        return Err(BootstrapError::contract(OfflineReplayRejection::Arguments));
    }
    let trust = read_profile(&mut File::open(&paths[0]).map_err(BootstrapError::Io)?)?;
    let requirements = trust.visual.model.requirements();
    if requirements.cpu_resource().is_some()
        || requirements.memory_resource().is_some()
        || requirements.execution_resource().is_some()
    {
        return Err(BootstrapError::Configuration);
    }
    let root = &paths[3];
    let (publication, phase) = replay_publication(root, &trust)?;
    let directory = root.join("attempts/attempt-0");
    let result = replay_attempt(&directory, &trust, &publication)?;
    let spec = result.spec();
    let origin = Instant::now();
    let clock = kinetra_core::ClockId::new(0xfb20).expect("offline reservation clock");
    let now = || crate::app::control_timestamp(origin, clock);
    let residency = resources::ResidencyOwner::acquire(requirements, now())?;
    let outcome = (|| {
        let recording = kinetra_onnx::OnnxVisionRecording::read_publication_files(
            &publication,
            &trust.visual,
            spec.captured_at
                .ok_or_else(|| BootstrapError::contract(OfflineReplayRejection::Attempt))?,
            &directory,
        )
        .map_err(BootstrapError::contract)?;
        let expected = OnnxVisionProbabilities::read_from(
            &mut File::open(directory.join("output.f32le")).map_err(BootstrapError::Io)?,
            spec.output_digest
                .ok_or_else(|| BootstrapError::contract(OfflineReplayRejection::Attempt))?,
        )
        .map_err(BootstrapError::contract)?;
        residency.authorize(now())?;
        // The reviewed loader can panic on a missing dynamic-library path.
        // Refuse missing/non-file configuration before calling its global ABI.
        let library = std::fs::metadata(&paths[1]).map_err(BootstrapError::Io)?;
        if !library.is_file() || library.len() == 0 {
            return Err(BootstrapError::Configuration);
        }
        let known = known_answer()?;
        let config = OnnxVisionConfig::new(
            paths[1].clone(),
            paths[2].clone(),
            trust.visual.model.backend_id(),
            requirements.execution_target_id(),
            trust.visual.producer,
            known,
        )
        .map_err(BootstrapError::contract)?;
        // Frozen logical replay context only. These stamps never establish live
        // readiness, latency, authority or new publication freshness.
        let zero = Timestamp::from_nanos(spec.request.requested_at().domain(), 0);
        let mut backend =
            kinetra_onnx::OnnxVisionBackend::new(config, recording, zero, spec.request.deadline())
                .map_err(BootstrapError::Native)?;
        let rerun = (|| {
            backend
                .load(trust.visual.model)
                .map_err(BootstrapError::Native)?;
            backend
                .validate(trust.visual.model, zero, spec.request.deadline())
                .map_err(BootstrapError::Native)?;
            residency.authorize(now())?;
            backend
                .replay_recorded(&publication, &trust.visual, &expected)
                .map_err(BootstrapError::contract)?;
            Ok(())
        })();
        let unloaded = backend.unload().map_err(BootstrapError::Native);
        drop(backend);
        combine_replay(rerun, unloaded)
    })();
    combine_replay(outcome, residency.release())?;
    Ok(phase)
}

fn replay_attempt(
    directory: &std::path::Path,
    trust: &VisualReplayTrustData,
    publication: &kinetra_core::WorldVisualPublication,
) -> Result<kinetra_protocol::VisualAttemptArchive, BootstrapError> {
    use kinetra_protocol::{VisualAttemptArchive, VisualAttemptOutcome};
    let result = VisualAttemptArchive::read_from(
        &mut File::open(directory.join("result.pb")).map_err(BootstrapError::Io)?,
    )
    .map_err(BootstrapError::contract)?;
    let input = VisualAttemptArchive::read_from(
        &mut File::open(directory.join("input.pb")).map_err(BootstrapError::Io)?,
    )
    .map_err(BootstrapError::contract)?;
    let request = VisualAttemptArchive::read_from(
        &mut File::open(directory.join("request.pb")).map_err(BootstrapError::Io)?,
    )
    .map_err(BootstrapError::contract)?;
    let mut pending = input.spec().clone();
    pending.captured_at = None;
    if request.spec() != &pending
        || pending.native_completed_at.is_some()
        || pending.output_digest.is_some()
    {
        return Err(BootstrapError::contract(OfflineReplayRejection::Attempt));
    }
    let spec = result.spec();
    let original = input.spec();
    let VisualAttemptOutcome::Candidate(candidate) = &spec.outcome else {
        return Err(BootstrapError::contract(OfflineReplayRejection::Attempt));
    };
    if spec.configured != *trust
        || original.configured != *trust
        || original.request != spec.request
        || original.preparation != spec.preparation
        || original.requested_calibration != spec.requested_calibration
        || original.fields != spec.fields
        || original.leases != spec.leases
        || original.attempted_at != spec.attempted_at
        || original.captured_at != spec.captured_at
        || original.outcome != VisualAttemptOutcome::Pending
        || publication.input() != spec.request
        || publication.projection() != **candidate
        || Some(publication.completed_at()) != spec.native_completed_at
        || publication.artifact() != trust.visual.model.artifact_digest()
        || publication.fields() != spec.fields
    {
        return Err(BootstrapError::contract(OfflineReplayRejection::Attempt));
    }
    Ok(result)
}

fn replay_publication(
    root: &std::path::Path,
    trust: &VisualReplayTrustData,
) -> Result<
    (
        kinetra_core::WorldVisualPublication,
        kinetra_runtime::ReplayPhase,
    ),
    BootstrapError,
> {
    use kinetra_core::ExecutionEventPayload;
    use kinetra_protocol::VisualEpisodeArchive;
    use kinetra_runtime::{
        CalibrationSourceHistory, CausalReplay, MotionVerificationConfig, MotionVerifier,
        WorldMotionProfile, WorldReplayConfig, WorldSourceHistory,
    };
    let archive = VisualEpisodeArchive::<4096, 3, 4, 1>::read_from(
        &mut File::open(root.join("visual-episode.pb")).map_err(BootstrapError::Io)?,
        trust.owner,
    )
    .map_err(BootstrapError::contract)?;
    let physical = archive.world().execution();
    if physical.runtime_id() != trust.runtime || physical.generation() != trust.generation {
        return Err(BootstrapError::contract(OfflineReplayRejection::Identity));
    }
    let [position, heading, linear, yaw] = trust.verification_tolerances;
    let summary = CausalReplay::replay_world_with_visual_sources::<64>(
        physical.execution_id(),
        physical.events(),
        None,
        WorldSourceHistory::new(archive.world().source().events(), 3, None)
            .map_err(BootstrapError::contract)?,
        &CalibrationSourceHistory::new(archive.calibration().events(), 1, None, trust.owner)
            .map_err(BootstrapError::contract)?,
        WorldReplayConfig::new(
            WorldMotionProfile::new(trust.control_frame, trust.minimum_confidence),
            MotionVerifier::new(
                MotionVerificationConfig::new(position, heading, linear, yaw)
                    .map_err(BootstrapError::contract)?,
            ),
        )
        .with_visual_publication(trust.visual),
    )
    .map_err(BootstrapError::contract)?;
    if !matches!(
        summary.phase(),
        kinetra_runtime::ReplayPhase::Completed | kinetra_runtime::ReplayPhase::Terminal
    ) {
        return Err(BootstrapError::contract(
            OfflineReplayRejection::Publication,
        ));
    }
    let mut publications = physical
        .events()
        .iter()
        .filter_map(|event| match event.payload() {
            ExecutionEventPayload::WorldVisualPublicationBound { publication } => Some(publication),
            _ => None,
        });
    let publication = publications
        .next()
        .ok_or_else(|| BootstrapError::contract(OfflineReplayRejection::Publication))?;
    if publications.next().is_some() {
        return Err(BootstrapError::contract(
            OfflineReplayRejection::Publication,
        ));
    }
    Ok((publication, summary.phase()))
}

fn combine_replay(
    primary: Result<(), BootstrapError>,
    cleanup: Result<(), BootstrapError>,
) -> Result<(), BootstrapError> {
    match (primary, cleanup) {
        (Err(primary), Err(cleanup)) => Err(BootstrapError::Cleanup {
            primary: Box::new(primary),
            cleanup: Box::new(cleanup),
        }),
        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
        (Ok(()), Ok(())) => Ok(()),
    }
}
#[derive(Debug)]
enum OfflineReplayRejection {
    Arguments,
    Identity,
    Publication,
    Attempt,
}
impl fmt::Display for OfflineReplayRejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if matches!(self, Self::Arguments) {
            f.write_str("--vision-sim-replay requires exactly four absolute paths: independent trust, runtime library, frozen model, original recording directory (Arguments)")
        } else {
            write!(f, "offline visual replay rejected: {self:?}")
        }
    }
}
impl Error for OfflineReplayRejection {}
