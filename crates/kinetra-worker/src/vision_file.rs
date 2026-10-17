//! One finite frozen file check with private, durable World preparation.
//! An explicit Run mode admits a local simulation intent after native retirement.
//! Simulation geometry is explicitly selected from a reviewed template; its new
//! version/epoch is saved alongside the unchanged template, never called camera
//! calibration. Acquisition and preparation occur after native startup validation.
use super::{VisionRequest, VisionTask};
use crate::vision_bootstrap::{BootstrapError, Configuration, KNOWN_RGB, read_profile};
use kinetra_core::{
    BulkDataHandle, BulkDataNamespace, BulkDataPoolGeneration, ClockId, ExecutionId, InferenceId,
    ModelBackendFailure, ModelBackendFailureCode, ModelResourceLeaseSet, PlanarImageCalibration,
    RuntimeGenerationId, StateVersion, Timestamp,
};
use kinetra_onnx::{
    OnnxVisionCaptureSpec, OnnxVisionCapturedFrame, OnnxVisionProbabilities, OnnxVisionReader,
    VisionInputRoles,
};
use kinetra_protocol::{VisualAttemptArchive, VisualReplayTrustData, write_visual_replay_trust};
use std::{
    fs::File,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

type Frame = OnnxVisionCapturedFrame<Box<dyn FnMut() -> Timestamp + Send>>;
struct FileReader(Option<Frame>);
impl OnnxVisionReader for FileReader {
    fn read_into(
        &mut self,
        reference: kinetra_core::BulkDataTransportReference,
        target: &mut [u8],
    ) -> Result<usize, ModelBackendFailure> {
        self.0
            .as_mut()
            .ok_or_else(|| ModelBackendFailure::new(ModelBackendFailureCode::InvalidOutput))?
            .read_into(reference, target)
    }
}

/// Explicit application mode; the existing checker never grants motion authority.
#[derive(Clone, Copy)]
pub(in crate::vision_bootstrap) enum FileMode {
    Check,
    Run,
    Session,
}

impl FileMode {
    /// Choose identities before creating files, model threads or control owners.
    /// Fixed check metadata is historical; actual runs use the reviewed OS source.
    fn identity(
        self,
        template: &VisualReplayTrustData,
        source: &mut impl kinetra_platform::process::IdentitySource,
    ) -> Result<(ClockId, RuntimeGenerationId), BootstrapError> {
        match self {
            Self::Check => Ok((
                ClockId::new(1).expect("finite nonactuating check epoch"),
                template.generation,
            )),
            Self::Session => Err(BootstrapError::FileArguments),
            Self::Run => {
                let identity = kinetra_platform::process::FreshProcessIdentity::sample(
                    template.runtime,
                    source,
                )
                .map_err(BootstrapError::contract)?;
                if identity.generation_id == template.generation {
                    return Err(BootstrapError::FileEvidence);
                }
                Ok((identity.parent_clock_id, identity.generation_id))
            }
        }
    }
}

/// Finite application entry. Model and file work finish before control starts.
pub(in crate::vision_bootstrap) fn check(
    arguments: impl Iterator<Item = String>,
    mode: FileMode,
) -> Result<(), BootstrapError> {
    let mut prepared = prepare(arguments, mode, None)?;
    complete_world(
        &mut prepared.world,
        &prepared.selected,
        &prepared.root,
        mode,
        || crate::app::control_timestamp(prepared.origin, prepared.clock),
    )
}

/// Native work and durable source handoff complete before the control session.
pub(in crate::vision_bootstrap) struct PreparedFile {
    pub(in crate::vision_bootstrap) world: crate::vision_motion::VisionWorldOwner,
    pub(in crate::vision_bootstrap) selected: VisualReplayTrustData,
    pub(in crate::vision_bootstrap) root: PathBuf,
    pub(in crate::vision_bootstrap) origin: Instant,
    pub(in crate::vision_bootstrap) clock: ClockId,
}
pub(in crate::vision_bootstrap) fn prepare(
    arguments: impl Iterator<Item = String>,
    mode: FileMode,
    endpoint_identity: Option<(ClockId, RuntimeGenerationId, Instant)>,
) -> Result<PreparedFile, BootstrapError> {
    let (mut config, rgb, root) = parse(arguments)?;
    let template = read_profile(&mut File::open(&config.trust).map_err(BootstrapError::Io)?)?;
    // This input checker does not allocate named resources. Never fabricate leases.
    let requirements = template.visual.model.requirements();
    if requirements.cpu_resource().is_some()
        || requirements.memory_resource().is_some()
        || requirements.execution_resource().is_some()
    {
        return Err(BootstrapError::Configuration);
    }
    let (clock, generation, origin) = match endpoint_identity {
        Some(identity)
            if matches!(mode, FileMode::Session) && identity.1 != template.generation =>
        {
            identity
        }
        Some(_) => return Err(BootstrapError::FileArguments),
        None => {
            let (clock, generation) =
                mode.identity(&template, &mut kinetra_platform::process::OsIdentitySource)?;
            (clock, generation, Instant::now())
        }
    };
    let selected = prepare_configuration(
        &mut config,
        &template,
        &root,
        origin,
        clock,
        mode,
        generation,
    )?;
    let mut world = crate::vision_motion::VisionWorldOwner::new(
        &selected,
        crate::app::control_timestamp(origin, clock),
    )?;
    let (mut task, request) =
        VisionTask::start_prepared(config, FileReader(None), origin, clock, move |owner| {
            capture_input(owner, &rgb, &selected)
        })?;
    let result = (|| {
        let mut client = task.take_client()?;
        client
            .try_submit(&request)
            .map_err(BootstrapError::Exchange)?;
        let until = Instant::now() + Duration::from_secs(3);
        loop {
            if let Some((paired, response)) = client
                .try_take_response()
                .map_err(BootstrapError::Exchange)?
            {
                if paired != request {
                    return Err(BootstrapError::FileEvidence);
                }
                response
                    .bind_world_result(
                        &request,
                        &selected.visual,
                        crate::app::control_timestamp(origin, clock),
                        false,
                    )
                    .map_err(|error| BootstrapError::contract(CandidateFailure(error)))?;
                world.publish(
                    &paired,
                    &response,
                    crate::app::control_timestamp(origin, clock),
                )?;
                return Ok(response);
            }
            if Instant::now() >= until {
                return Err(BootstrapError::FileTimeout);
            }
            thread::sleep(Duration::from_millis(1));
        }
    })();
    task.cancel();
    let journal = match (result, task.finish()) {
        (Err(primary), Err(cleanup)) => {
            return Err(BootstrapError::Cleanup {
                primary: Box::new(primary),
                cleanup: Box::new(cleanup),
            });
        }
        (Err(error), Ok(_)) | (Ok(_), Err(error)) => return Err(error),
        (Ok(response), Ok(journal)) => {
            verify_files(&root, &selected, &request, &response, &journal)?;
            journal
        }
    };
    if journal.records().len() != 1 {
        return Err(BootstrapError::FileEvidence);
    }
    Ok(PreparedFile {
        world,
        selected,
        root,
        origin,
        clock,
    })
}

fn complete_world(
    world: &mut crate::vision_motion::VisionWorldOwner,
    selected: &VisualReplayTrustData,
    root: &std::path::Path,
    mode: FileMode,
    mut now: impl FnMut() -> Timestamp,
) -> Result<(), BootstrapError> {
    world.persist_startup(root, &mut now)?;
    let request = kinetra_protocol::WorldMoveToInvocationRequest::new(
        selected.visual.entity,
        match mode {
            FileMode::Check => kinetra_protocol::MIN_WORLD_DURATION_NANOS,
            FileMode::Run => 4_000_000_000,
            FileMode::Session => return Err(BootstrapError::FileArguments),
        },
    )
    .map_err(BootstrapError::contract)?;
    let proposal = world.propose_request(
        request,
        crate::vision_motion::WorldCallContext {
            invocation: kinetra_core::InvocationId::from_u128(0xfd60),
            execution: ExecutionId::from_u128(0xfd61),
            intent: kinetra_core::IntentId::from_u128(0xfd62),
            principal: kinetra_core::PrincipalId::from_u128(0xfd63),
            session: kinetra_core::SessionId::from_u128(0xfd64),
            at: now(),
        },
    )?;
    if proposal
        .proposal()
        .intent()
        .selection()
        .record()
        .entity_id()
        != request.entity()
    {
        return Err(BootstrapError::FileEvidence);
    }
    if matches!(mode, FileMode::Run) {
        let outcome = world.run_local(&proposal, &mut now, || {
            thread::sleep(Duration::from_millis(10));
        });
        // Retain a terminal failure as well as success. Incomplete control evidence
        // never becomes a complete archive or a successful command result.
        let archive = world.persist_execution(root);
        match (outcome, archive) {
            (Err(primary), Err(cleanup)) => {
                return Err(BootstrapError::Cleanup {
                    primary: Box::new(primary),
                    cleanup: Box::new(cleanup),
                });
            }
            (Err(error), Ok(())) | (Ok(()), Err(error)) => return Err(error),
            (Ok(()), Ok(())) => {}
        }
    }
    Ok(())
}

fn save_trust(path: &std::path::Path, trust: &VisualReplayTrustData) -> Result<(), BootstrapError> {
    let mut file = File::create_new(path).map_err(BootstrapError::Io)?;
    write_visual_replay_trust(trust, &mut file).map_err(BootstrapError::contract)?;
    file.sync_all().map_err(BootstrapError::Io)?;
    drop(file);
    Ok(())
}

fn parse(
    mut arguments: impl Iterator<Item = String>,
) -> Result<(Configuration, PathBuf, PathBuf), BootstrapError> {
    let mut path = || {
        arguments
            .next()
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or(BootstrapError::FileArguments)
    };
    let config = Configuration {
        trust: path()?,
        library: path()?,
        artifact: path()?,
        recording: None,
    };
    let rgb = path()?;
    let root = path()?;
    if arguments.next().is_some() || root.parent().is_none() {
        return Err(BootstrapError::FileArguments);
    }
    Ok((config, rgb, root))
}

#[derive(Debug)]
struct CandidateFailure(crate::vision_bootstrap::recording::VisionRunFailure);
impl std::fmt::Display for CandidateFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "visual file candidate rejected: {:?}", self.0)
    }
}
impl std::error::Error for CandidateFailure {}

fn prepare_configuration(
    config: &mut Configuration,
    template: &VisualReplayTrustData,
    root: &std::path::Path,
    origin: Instant,
    clock: ClockId,
    mode: FileMode,
    generation: RuntimeGenerationId,
) -> Result<VisualReplayTrustData, BootstrapError> {
    let mut selected = *template;
    selected.generation = generation;
    let mut calibration = template.visual.calibration.spec();
    calibration.version = calibration
        .version
        .checked_next()
        .map_err(BootstrapError::contract)?;
    calibration.observed_at = crate::app::control_timestamp(origin, clock);
    calibration.valid_until = calibration
        .observed_at
        .checked_add(Duration::from_secs(60))
        .map_err(BootstrapError::contract)?;
    selected.visual.calibration =
        PlanarImageCalibration::new(calibration).map_err(BootstrapError::contract)?;
    std::fs::create_dir(root).map_err(BootstrapError::Io)?;
    save_trust(&root.join("template.pb"), template)?;
    config.trust = root.join("simulation.pb");
    save_trust(&config.trust, &selected)?;
    // Explicit mode marker is durable before any input/native candidate is used.
    let mut marker = File::create_new(root.join("mode")).map_err(BootstrapError::Io)?;
    std::io::Write::write_all(
        &mut marker,
        match mode {
            FileMode::Check => b"simulation-file-check-v1\nexecution=unavailable\n".as_slice(),
            FileMode::Run => b"simulation-run-v1\nexecution=local-simulation\n".as_slice(),
            FileMode::Session => {
                b"simulation-session-v1\nexecution=private-session-simulation\n".as_slice()
            }
        },
    )
    .map_err(BootstrapError::Io)?;
    marker.sync_all().map_err(BootstrapError::Io)?;
    drop(marker);
    File::open(root)
        .and_then(|f| f.sync_all())
        .map_err(BootstrapError::Io)?;
    File::open(root.parent().ok_or(BootstrapError::FileArguments)?)
        .and_then(|f| f.sync_all())
        .map_err(BootstrapError::Io)?;
    config.recording = Some(root.join("attempts"));
    Ok(selected)
}

fn capture_input(
    owner: &mut crate::vision_bootstrap::VisionSession<FileReader>,
    rgb: &std::path::Path,
    selected: &VisualReplayTrustData,
) -> Result<VisionRequest, BootstrapError> {
    let origin = owner.origin;
    let clock = owner.clock;
    let spec = OnnxVisionCaptureSpec {
        namespace: BulkDataNamespace::new(1).expect("finite owned namespace"),
        generation: selected.generation,
        pool: BulkDataPoolGeneration::new(1).expect("finite owned pool"),
        handles: [
            BulkDataHandle::new(0, 1).expect("image"),
            BulkDataHandle::new(1, 1).expect("tensor"),
        ],
        version: StateVersion::new(1),
        roles: VisionInputRoles::new(
            selected.visual.fields[0],
            selected.visual.fields[1],
            selected.visual.camera_source,
            selected.visual.calibration.spec().source,
            selected.visual.preparer_source,
        )
        .map_err(BootstrapError::contract)?,
        calibration: selected.visual.calibration,
        validity: Duration::from_secs(5),
    };
    let mut frame = OnnxVisionCapturedFrame::capture(
        &mut File::open(rgb).map_err(BootstrapError::Io)?,
        spec,
        Box::new(move || crate::app::control_timestamp(origin, clock))
            as Box<dyn FnMut() -> Timestamp + Send>,
    )
    .map_err(BootstrapError::contract)?;
    // First entry mode accepts exactly the independently frozen RGB sample.
    // Bounded reader rejects oversize before this check; no file is reopened.
    let mut bytes = [0; 12288];
    frame
        .read_into(frame.preparation().image().reference(), &mut bytes)
        .map_err(BootstrapError::Native)?;
    if &bytes != KNOWN_RGB {
        return Err(BootstrapError::Configuration);
    }
    let at = owner.now();
    let bound = frame
        .bind_request(
            selected.visual.model.model_id(),
            selected.visual.model.revision(),
            InferenceId::from_u128(1),
            ExecutionId::from_u128(1),
            at,
            at.checked_add(Duration::from_secs(2))
                .map_err(BootstrapError::contract)?,
        )
        .map_err(BootstrapError::contract)?;
    owner.native.reader_mut()?.0 = Some(frame);
    Ok(VisionRequest::from((
        &bound,
        ModelResourceLeaseSet::default(),
    )))
}

fn verify_files(
    root: &std::path::Path,
    selected: &VisualReplayTrustData,
    request: &VisionRequest,
    response: &crate::vision_bootstrap::recording::VisionResponse,
    journal: &crate::vision_bootstrap::recording::VisionJournal,
) -> Result<(), BootstrapError> {
    let directory = root.join("attempts/attempt-0");
    let archived = VisualAttemptArchive::read_from(
        &mut File::open(directory.join("result.pb")).map_err(BootstrapError::Io)?,
    )
    .map_err(BootstrapError::contract)?;
    if archived.spec().configured != *selected
        || archived.spec().request != response.original
        || archived.spec().captured_at != response.captured_at
        || archived.spec().native_completed_at != response.native_completed_at
        || archived.spec().output_digest != response.output_digest
        || !matches!(&archived.spec().outcome,
            kinetra_protocol::VisualAttemptOutcome::Candidate(projection)
            if Some(projection.as_ref()) == response.outcome.as_ref().ok())
        || archived.spec().preparation
            != request
                .bound()
                .map_err(BootstrapError::contract)?
                .payload()
                .preparation()
    {
        return Err(BootstrapError::FileEvidence);
    }
    let output = OnnxVisionProbabilities::read_from(
        &mut File::open(directory.join("output.f32le")).map_err(BootstrapError::Io)?,
        response.output_digest.ok_or(BootstrapError::FileEvidence)?,
    )
    .map_err(BootstrapError::contract)?;
    let record = journal
        .records()
        .first()
        .ok_or(BootstrapError::FileEvidence)?;
    record
        .probabilities
        .as_ref()
        .ok_or(BootstrapError::FileEvidence)?
        .verify_exact(&output)
        .map_err(BootstrapError::contract)?;
    if record.persistence_error.is_some()
        || record.handoff != crate::vision_bootstrap::recording::VisionHandoff::Queued
        || std::fs::read(directory.join("handoff")).map_err(BootstrapError::Io)? != b"queued"
    {
        return Err(BootstrapError::FileEvidence);
    }
    let recorded = record.raw.as_ref().ok_or(BootstrapError::FileEvidence)?;
    let preparation = recorded.request().payload().preparation();
    let name = |digest: kinetra_core::BulkDataDigest, suffix| {
        let digits = b"0123456789abcdef";
        let mut hex = String::with_capacity(64);
        for byte in digest.as_bytes() {
            hex.push(char::from(digits[usize::from(byte >> 4)]));
            hex.push(char::from(digits[usize::from(byte & 15)]));
        }
        directory.join(format!("{hex}.{suffix}"))
    };
    kinetra_onnx::OnnxVisionRecording::read_from(
        recorded.request(),
        recorded.captured_at(),
        &mut File::open(name(
            preparation.image().reference().descriptor().digest(),
            "rgb",
        ))
        .map_err(BootstrapError::Io)?,
        &mut File::open(name(preparation.tensor().descriptor().digest(), "f32"))
            .map_err(BootstrapError::Io)?,
    )
    .map_err(BootstrapError::contract)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_platform::process::{IdentityError, IdentitySource};
    struct Fixed([u8; 64]);
    impl IdentitySource for Fixed {
        fn fill(&mut self, destination: &mut [u8]) -> Result<(), IdentityError> {
            destination.copy_from_slice(&self.0);
            Ok(())
        }
    }
    fn template() -> VisualReplayTrustData {
        read_profile(&mut &include_bytes!("../tests/vision_check_trust.pb")[..])
            .expect("independent fixture")
    }
    fn identity_bytes(generation: u128, clock: u128) -> Fixed {
        let mut bytes = [9; 64];
        bytes[..16].copy_from_slice(&generation.to_be_bytes());
        bytes[16..32].copy_from_slice(&clock.to_be_bytes());
        Fixed(bytes)
    }
    #[test]
    fn visual_file_run_identity_is_fresh_while_check_preserves_historical_generation() {
        let template = template();
        let a = FileMode::Run
            .identity(&template, &mut identity_bytes(701, 702))
            .expect("run a");
        let b = FileMode::Run
            .identity(&template, &mut identity_bytes(703, 704))
            .expect("run b");
        assert_ne!(a.0, b.0);
        assert_ne!(a.1, b.1);
        assert_ne!(a.1, template.generation);
        assert_ne!(b.1, template.generation);
        // A nonactuating check does not even ask for entropy.
        let check = FileMode::Check
            .identity(&template, &mut Fixed([0; 64]))
            .expect("historical check");
        assert_eq!(check.0, ClockId::new(1).expect("fixed check clock"));
        assert_eq!(check.1, template.generation);
    }
    #[test]
    fn visual_file_run_identity_refuses_zero_or_template_generation_before_startup() {
        let template = template();
        for mut source in [
            Fixed([0; 64]),
            identity_bytes(template.generation.as_u128(), 702),
            identity_bytes(701, 0),
        ] {
            assert!(FileMode::Run.identity(&template, &mut source).is_err());
        }
    }
}
