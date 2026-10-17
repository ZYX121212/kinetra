//! Offline physical replay and identity-bound deployment bundling, never actuation.

use kinetra_agent::VisualEpisodeTrust;
use kinetra_core::ExecutionEventKind;
use kinetra_protocol::{
    DeploymentStreamRecovery, EpisodeArchive, MAX_DEPLOYMENT_JOURNAL_RECEIPTS,
    MAX_EPISODE_ARCHIVE_EVENTS,
};
use kinetra_runtime::{CausalReplay, ReplayPhase, ReplaySummary};
use std::{
    error::Error,
    fs::File,
    io::{self, Write},
};

type Archive = EpisodeArchive<MAX_EPISODE_ARCHIVE_EVENTS, MAX_DEPLOYMENT_JOURNAL_RECEIPTS>;
const USAGE: &str = "incremental inspection: episode_archive --stream <stream> | --stream-joint <stream> <joint parameters>; recovery: episode_archive --recover <staging> <destination> | --recover-joint <staging> <destination> <joint parameters> | --recover-handoff <original-stream> <local-capture.pb> <new-destination> <joint parameters>; visual: episode_archive --visual <visual-episode.pb> --trust <reviewed-trust.pb> [--output <output-metadata.pb>] [--deployment <finite-worker-stream> --attempt <original-result.pb>] [--events]; usage: episode_archive <episode.pb> | --join <episode.pb> <deployment-stream.pb> <new-bundle.pb> | --joint <episode.pb> <device-id> <min-rad> <max-rad> <speed-rad-s> <current-a> <position-tolerance-rad> <stationary-tolerance-rad-s> <hold-ms> <stop-ms>";

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args
        .first()
        .is_some_and(|flag| flag == "--learning-context")
    {
        return inspect_learning_context(&args);
    }
    inspect_arguments(&args)
}

fn inspect_arguments(args: &[std::ffi::OsString]) -> Result<(), Box<dyn Error>> {
    if args.first().is_some_and(|flag| flag == "--visual") {
        return inspect_visual_arguments(args);
    }
    let mut joint = None;
    let archive = match args {
        [flag, original, capture, output, parameters @ ..] if flag == "--recover-handoff" => {
            let config = joint_config(parameters)?;
            joint = Some(config);
            recover_handoff(original, capture, output, config)?
        }
        [flag, path, parameters @ ..] if flag == "--stream" || flag == "--stream-joint" => {
            let config = if flag == "--stream-joint" {
                Some(joint_config(parameters)?)
            } else if parameters.is_empty() {
                None
            } else {
                return Err(USAGE.into());
            };
            return inspect_stream(std::path::Path::new(path), config);
        }
        [flag, staging, output, parameters @ ..]
            if flag == "--recover" || flag == "--recover-joint" =>
        {
            if flag == "--recover-joint" {
                joint = Some(joint_config(parameters)?);
            } else if !parameters.is_empty() {
                return Err(USAGE.into());
            }
            let recovered = Archive::read_from(&mut File::open(staging)?)?;
            validate_with_joint(&recovered, joint)?;
            publish(
                &recovered,
                std::path::Path::new(output),
                std::path::Path::new(staging),
                true,
            )?;
            recovered
        }
        [flag, path, parameters @ ..] if flag == "--joint" => {
            joint = Some(joint_config(parameters)?);
            Archive::read_from(&mut File::open(path)?)?
        }
        [path] => Archive::read_from(&mut File::open(path)?)?,
        [flag, physical, deployment, output] if flag == "--join" => {
            let physical = Archive::read_from(&mut File::open(physical)?)?;
            if physical.deployment().is_some() {
                return Err("archive already contains a deployment journal".into());
            }
            let journal = DeploymentStreamRecovery::<MAX_DEPLOYMENT_JOURNAL_RECEIPTS>::read_from(
                &mut File::open(deployment)?,
            )?
            .into_journal()?;
            let joined = Archive::new(
                physical.runtime_id(),
                physical.generation(),
                physical.events().to_vec(),
                physical.events().len() as u64,
                Some(journal),
            )?;
            validate(&joined)?;
            let mut staging = output.clone();
            staging.push(".pending");
            publish(
                &joined,
                std::path::Path::new(output),
                std::path::Path::new(&staging),
                false,
            )?;
            joined
        }
        _ => return Err(USAGE.into()),
    };
    let (summary, selections, joint_verification) = validate_with_joint(&archive, joint)?;
    let phase = summary.phase();
    let mut output = io::stdout().lock();
    writeln!(
        output,
        "runtime={} generation={} episode={} execution={} events={} replay={phase:?} joint_verification={joint_verification:?} model_selections={selections}",
        archive.runtime_id(),
        archive.generation(),
        archive.episode_id(),
        archive.execution_id(),
        archive.events().len()
    )?;
    write_replay_diagnostics(&mut output, summary)?;
    for event in archive.events() {
        writeln!(
            output,
            "sequence={} time_nanos={} kind={:?}",
            event.sequence().get(),
            event.evidence_at().as_nanos(),
            event.kind()
        )?;
    }
    Ok(())
}

fn inspect_learning_context(args: &[std::ffi::OsString]) -> Result<(), Box<dyn Error>> {
    use kinetra_core::{ClockKind, TaskBudgetContract};
    use kinetra_protocol::LearningContextArchive;
    fn identity(value: &std::ffi::OsString) -> Result<u128, Box<dyn Error>> {
        let text = value.to_str().ok_or("non-UTF8 identity")?;
        if text.len() != 32
            || !text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("canonical nonzero identity required".into());
        }
        let id = u128::from_str_radix(text, 16)?;
        if id == 0 {
            return Err("nonzero identity required".into());
        }
        Ok(id)
    }
    let [_, path, task, session, clock_kind, clock] = args else {
        return Err("usage: --learning-context ABS_ARCHIVE TASK32 SESSION32 simulation|monotonic|realtime|external CLOCK32".into());
    };
    let kind = match clock_kind.to_str() {
        Some("simulation") => ClockKind::Simulation,
        Some("monotonic") => ClockKind::Monotonic,
        Some("realtime") => ClockKind::Realtime,
        Some("external") => ClockKind::External,
        _ => return Err("explicit original clock kind required".into()),
    };
    if !std::path::Path::new(path).is_absolute() {
        return Err("explicit absolute original context source required".into());
    }
    let record = LearningContextArchive::read_from(&mut File::open(path)?)?;
    let packet = record.packet();
    let original = packet.original().identity();
    if original.id().as_u128() != identity(task)?
        || original.session().as_u128() != identity(session)?
        || original.declared_at().domain().kind() != kind
        || original.declared_at().domain().id().get() != identity(clock)?
    {
        return Err("original learning context scope differs".into());
    }
    println!(
        "learning_context=historical original_dance=true reported_phase={:?} original_queries={} sources={} assessment_at_original_assembly={:?} source_bytes=not_evaluated producer_authentication=not_evaluated physical_truth=not_evaluated current_freshness=false new_execution=unavailable",
        packet.phase(),
        packet.usage().queries,
        packet.sources().len(),
        packet.temporal()
    );
    Ok(())
}

fn inspect_visual_arguments(args: &[std::ffi::OsString]) -> Result<(), Box<dyn Error>> {
    let (args, detail) = match args {
        [base @ .., flag] if flag == "--events" && args.len() % 2 == 1 => {
            (base, VisualDetail::OriginalEvents)
        }
        _ => (args, VisualDetail::Summary),
    };
    let (base, deployment) = match args {
        [base @ .., deployment_flag, stream, attempt_flag, attempt]
            if deployment_flag == "--deployment" && attempt_flag == "--attempt" =>
        {
            (
                base,
                Some((std::path::Path::new(stream), std::path::Path::new(attempt))),
            )
        }
        _ => (args, None),
    };
    let (archive, trust, metadata) = match base {
        [_, archive, flag, trust] if flag == "--trust" => (archive, trust, None),
        [_, archive, flag, trust, output_flag, metadata]
            if flag == "--trust" && output_flag == "--output" =>
        {
            (archive, trust, Some(std::path::Path::new(metadata)))
        }
        _ => return Err(USAGE.into()),
    };
    inspect_visual(
        std::path::Path::new(archive),
        std::path::Path::new(trust),
        metadata,
        deployment,
        detail,
        &mut io::stdout().lock(),
    )
}

#[derive(Debug)]
struct VisualInspectionError {
    stage: &'static str,
    cause: Box<dyn Error>,
}
impl std::fmt::Display for VisualInspectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "visual inspection failed during {}: {}",
            self.stage, self.cause
        )
    }
}
impl Error for VisualInspectionError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.cause.as_ref())
    }
}
fn visual_error(stage: &'static str, cause: impl Error + 'static) -> VisualInspectionError {
    VisualInspectionError {
        stage,
        cause: Box::new(cause),
    }
}

fn inspect_visual(
    archive_path: &std::path::Path,
    trust_path: &std::path::Path,
    metadata_path: Option<&std::path::Path>,
    deployment_paths: Option<(&std::path::Path, &std::path::Path)>,
    detail: VisualDetail,
    output: &mut impl Write,
) -> Result<(), Box<dyn Error>> {
    // Validate separately reviewed configuration before opening the episode.
    let mut trust_file =
        File::open(trust_path).map_err(|error| visual_error("configuration open", error))?;
    let trust = VisualEpisodeTrust::read_from(&mut trust_file)
        .map_err(|error| visual_error("configuration validation", error))?;
    let mut episode =
        File::open(archive_path).map_err(|error| visual_error("episode open", error))?;
    let archive = trust.reader()
        .read::<MAX_EPISODE_ARCHIVE_EVENTS, MAX_EPISODE_ARCHIVE_EVENTS, 64, MAX_DEPLOYMENT_JOURNAL_RECEIPTS>(&mut episode)
        .map_err(|error| visual_error("episode reading", error))?;
    let physical = archive.world().execution();
    let summary = trust.reader()
        .replay::<64, MAX_EPISODE_ARCHIVE_EVENTS, MAX_EPISODE_ARCHIVE_EVENTS, 64, MAX_DEPLOYMENT_JOURNAL_RECEIPTS>(&archive, &trust.profile())
        .map_err(|error| visual_error("joint visual replay", error))?;
    if !matches!(
        summary.phase(),
        ReplayPhase::Completed | ReplayPhase::Terminal
    ) {
        return Err("visual replay did not reach a terminal task outcome".into());
    }
    if let Some((stream, attempt)) = deployment_paths {
        // Independently reviewed finite worker identity, never learned from the stream.
        let expected = kinetra_agent::VisualDeploymentExpectation::new(
            kinetra_core::EpisodeId::from_u128(0xfb12),
            kinetra_core::ModelResourceRequirement::new(
                kinetra_core::ResourceId::from_u128(0xfb10),
                kinetra_core::ResourceGeneration::new(1).expect("reviewed generation"),
                kinetra_core::ResourceCapacity::new(1).expect("one coordinator"),
            ),
        )?;
        let journal =
            DeploymentStreamRecovery::<4>::read_from(&mut File::open(stream)?)?.into_journal()?;
        let attempt = kinetra_protocol::VisualAttemptArchive::read_from(&mut File::open(attempt)?)?;
        trust.replay_with_deployment::<64, MAX_EPISODE_ARCHIVE_EVENTS, MAX_EPISODE_ARCHIVE_EVENTS, 64, MAX_DEPLOYMENT_JOURNAL_RECEIPTS, 4>(
            &archive, &attempt, &journal, expected,
        ).map_err(|error| visual_error("model deployment attribution", error))?;
    }
    // No output file is opened until independently trusted joint replay passes.
    let binding = metadata_path
        .map(|path| {
            let mut metadata = File::open(path)
                .map_err(|error| visual_error("output metadata open", error))?;
            trust.reader()
                .read_output::<64, MAX_EPISODE_ARCHIVE_EVENTS, MAX_EPISODE_ARCHIVE_EVENTS, 64, MAX_DEPLOYMENT_JOURNAL_RECEIPTS>(
                    &archive, &trust.profile(), &mut metadata,
                )
                .map_err(|error| visual_error("output metadata binding", error))
        })
        .transpose()?;
    writeln!(
        output,
        "runtime={} generation={} execution={} physical_events={} world_events={} calibration_events={} visual_replay={:?} verification={:?} scope=world-calibration-physical model_deployment={}",
        physical.runtime_id(),
        physical.generation(),
        summary.execution_id(),
        physical.events().len(),
        archive.world().source().events().len(),
        archive.calibration().events().len(),
        summary.phase(),
        summary.conclusion(),
        if deployment_paths.is_some() {
            "verified_original_interval"
        } else {
            "not_evaluated"
        },
    )?;
    if let Some(binding) = binding {
        write!(output, "output_episode_binding=verified output_sha256=")?;
        for byte in binding.metadata().output_digest().as_bytes() {
            write!(output, "{byte:02x}")?;
        }
        writeln!(
            output,
            " raw_output=not_evaluated native_rerun=not_evaluated"
        )?;
    }
    write_replay_diagnostics(output, summary)?;
    if matches!(detail, VisualDetail::OriginalEvents) {
        write_visual_events(
            output,
            [
                (VisualEventStream::World, archive.world().source().events()),
                (
                    VisualEventStream::Calibration,
                    archive.calibration().events(),
                ),
                (VisualEventStream::Physical, physical.events()),
            ],
        )?;
    }

    Ok(())
}

#[derive(Debug, Clone, Copy)]
enum VisualDetail {
    Summary,
    OriginalEvents,
}
#[derive(Debug, Clone, Copy)]
enum VisualEventStream {
    World,
    Calibration,
    Physical,
}

// Called only after trusted joint replay and all requested optional joins pass.
// Preserve each producer sequence and both recorded/evidence clocks. There is
// deliberately no inferred ordering between distinct episodes or clock domains.
fn write_visual_events(
    output: &mut impl Write,
    streams: [(VisualEventStream, &[kinetra_core::ExecutionEvent]); 3],
) -> io::Result<()> {
    writeln!(
        output,
        "events_order=original_per_stream clocks=original cross_stream_order=not_inferred"
    )?;
    let mut count: usize = 0;
    for (stream, events) in streams {
        for event in events {
            writeln!(
                output,
                "event_stream={stream:?} sequence={} event_id={} episode={} execution={} recorded_clock={:?} recorded_nanos={} evidence_clock={:?} evidence_nanos={} kind={:?} payload={:?}",
                event.sequence().get(),
                event.event_id(),
                event.episode_id(),
                event.execution_id(),
                event.recorded_at().domain(),
                event.recorded_at().as_nanos(),
                event.evidence_at().domain(),
                event.evidence_at().as_nanos(),
                event.kind(),
                event.payload_ref()
            )?;
            count += 1;
        }
    }
    writeln!(output, "events_complete=true original_events={count}")
}

fn recover_handoff(
    original: &std::ffi::OsStr,
    capture: &std::ffi::OsStr,
    output: &std::ffi::OsStr,
    config: kinetra_runtime::JointReplayConfig,
) -> Result<Archive, Box<dyn Error>> {
    let source = kinetra_protocol::EpisodeStreamRecovery::<MAX_EPISODE_ARCHIVE_EVENTS>::read_from(
        &mut File::open(original)?,
    )?;
    let recovered = Archive::read_from(&mut File::open(capture)?)?;
    source.validate_handoff_capture(&recovered)?;
    validate_with_joint(&recovered, Some(config))?;
    let mut staging = output.to_os_string();
    staging.push(".pending");
    publish(
        &recovered,
        std::path::Path::new(output),
        std::path::Path::new(&staging),
        false,
    )?;
    Ok(recovered)
}

fn inspect_stream(
    path: &std::path::Path,
    config: Option<kinetra_runtime::JointReplayConfig>,
) -> Result<(), Box<dyn Error>> {
    let recovery =
        kinetra_protocol::EpisodeStreamRecovery::<MAX_EPISODE_ARCHIVE_EVENTS>::read_from(
            &mut File::open(path)?,
        )?;
    if recovery.events().is_empty() {
        writeln!(
            io::stdout().lock(),
            "stream={:?} valid_bytes={} events=0 task=unknown verification=unknown",
            recovery.status(),
            recovery.valid_bytes()
        )?;
        return Ok(());
    }
    if recovery
        .events()
        .iter()
        .any(|event| event.kind() == ExecutionEventKind::ModelPolicySelected)
    {
        return Err("learned stream inspection requires a matching deployment history".into());
    }
    let summary = if let Some(config) = config {
        CausalReplay::replay_joint_with_timing(
            recovery.execution_id(),
            recovery.events(),
            None,
            config,
        )?
    } else {
        CausalReplay::replay(recovery.execution_id(), recovery.events(), None)?
    };
    writeln!(
        io::stdout().lock(),
        "stream={:?} valid_bytes={} events={} task={:?} verification={:?}",
        recovery.status(),
        recovery.valid_bytes(),
        recovery.events().len(),
        summary.phase(),
        summary.conclusion()
    )?;
    write_replay_diagnostics(&mut io::stdout().lock(), summary)?;
    Ok(())
}

fn write_replay_diagnostics(output: &mut impl Write, summary: ReplaySummary) -> io::Result<()> {
    writeln!(output, "task_termination={:?}", summary.termination())?;
    if let Some(report) = summary.recording_handoff_failure() {
        writeln!(
            output,
            "recording_handoff={:?} first_local_sequence={} report_clock={:?} report_time_nanos={}",
            report.reason(),
            report.first_local_sequence().get(),
            report.reported_at().domain(),
            report.reported_at().as_nanos()
        )?;
    } else {
        writeln!(output, "recording_handoff=None")?;
    }
    Ok(())
}

fn publish(
    archive: &Archive,
    destination: &std::path::Path,
    staging: &std::path::Path,
    resume: bool,
) -> Result<(), Box<dyn Error>> {
    #[cfg(unix)]
    {
        if resume {
            archive.publish_staged(destination, staging)?;
        } else {
            archive.publish_new(destination, staging)?;
        }
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = (archive, destination, staging, resume);
        Err("archive publication currently requires Unix".into())
    }
}

fn validate(archive: &Archive) -> Result<(ReplaySummary, usize), Box<dyn Error>> {
    let (summary, selections) = if let Some(journal) = archive.deployment() {
        let replay = CausalReplay::replay_with_deployment_history(
            archive.execution_id(),
            archive.events(),
            None,
            journal.episode_id(),
            journal.history(),
            journal.history().receipts().len() as u64,
        )?;
        (replay.execution(), replay.selections_validated())
    } else {
        if archive
            .events()
            .iter()
            .any(|event| event.kind() == ExecutionEventKind::ModelPolicySelected)
        {
            return Err(
                "learned selection requires a matching deployment journal; use --join".into(),
            );
        }
        (
            CausalReplay::replay(archive.execution_id(), archive.events(), None)?,
            0,
        )
    };
    if !matches!(
        summary.phase(),
        ReplayPhase::Completed | ReplayPhase::Terminal
    ) {
        return Err("archive did not replay to a terminal task outcome".into());
    }
    Ok((summary, selections))
}

fn validate_with_joint(
    archive: &Archive,
    config: Option<kinetra_runtime::JointReplayConfig>,
) -> Result<
    (
        ReplaySummary,
        usize,
        Option<kinetra_core::VerificationConclusion>,
    ),
    Box<dyn Error>,
> {
    let Some(config) = config else {
        return validate(archive).map(|(summary, selections)| (summary, selections, None));
    };
    if archive.deployment().is_some() {
        return Err("joint archives with model deployment history are not qualified".into());
    }
    let summary = CausalReplay::replay_joint_with_timing(
        archive.execution_id(),
        archive.events(),
        None,
        config,
    )?;
    if !matches!(
        summary.phase(),
        ReplayPhase::Completed | ReplayPhase::Terminal
    ) {
        return Err("joint archive has no terminal task outcome".into());
    }
    Ok((summary, 0, summary.conclusion()))
}

fn joint_config(
    values: &[std::ffi::OsString],
) -> Result<kinetra_runtime::JointReplayConfig, Box<dyn Error>> {
    use kinetra_core::{DeviceId, JointAngle, JointCurrent, JointLimits, JointVelocity};
    use kinetra_runtime::{JointReplayConfig, JointVerifier};
    let [
        device,
        minimum,
        maximum,
        speed,
        current,
        position,
        stationary,
        hold,
        stop,
    ] = values
    else {
        return Err(USAGE.into());
    };
    let limits = JointLimits::new(
        JointAngle::new(number(minimum)?)?,
        JointAngle::new(number(maximum)?)?,
        JointVelocity::new(number(speed)?)?,
        JointCurrent::new(number(current)?)?,
    )?;
    let verifier = JointVerifier::new(
        DeviceId::from_u128(number(device)?),
        limits,
        JointAngle::new(number(position)?)?,
        JointVelocity::new(number(stationary)?)?,
    )?;
    Ok(JointReplayConfig::new(
        verifier,
        std::time::Duration::from_millis(number(hold)?),
        std::time::Duration::from_millis(number(stop)?),
    )?)
}
fn number<T: std::str::FromStr>(value: &std::ffi::OsStr) -> Result<T, Box<dyn Error>>
where
    T::Err: Error + 'static,
{
    Ok(value
        .to_str()
        .ok_or("numeric argument must be UTF-8")?
        .parse()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_core::*;

    #[test]
    fn a_valid_envelope_does_not_prove_a_causal_physical_execution() {
        let at = Timestamp::from_nanos(ClockDomain::monotonic(1).unwrap(), 1);
        let event = ExecutionEvent::new(
            EventId::from_u128(1),
            EpisodeId::from_u128(2),
            ExecutionId::from_u128(3),
            EventSequence::FIRST,
            at,
            ExecutionEventPayload::VerificationCompleted {
                conclusion: VerificationConclusion::Verified,
                verified_at: at,
            },
        )
        .unwrap();
        let source = Archive::new(
            RuntimeId::new(1).unwrap(),
            RuntimeGenerationId::new(2).unwrap(),
            vec![event],
            1,
            None,
        )
        .unwrap();
        let reopened = Archive::decode(&source.encode().unwrap()).unwrap();
        assert!(validate(&reopened).is_err());
    }
}

#[cfg(test)]
mod joint_argument_tests {
    use super::*;
    #[test]
    fn replay_configuration_rejects_nonfinite_limits_and_missing_deadlines() {
        let values: Vec<std::ffi::OsString> = ["1", "-1", "1", "1", "1", "0.001", "0", "100", "20"]
            .into_iter()
            .map(Into::into)
            .collect();
        assert!(joint_config(&values).is_ok());
        assert!(joint_config(&values[..8]).is_err());
        for (index, value) in [(1, "NaN"), (3, "inf"), (7, "0"), (8, "0")] {
            let mut invalid = values.clone();
            invalid[index] = value.into();
            assert!(joint_config(&invalid).is_err());
        }
    }
}

#[cfg(test)]
mod visual_event_tests {
    use super::*;
    use kinetra_core::*;

    fn observed(clock: u128, event: u128, recorded: u64, sampled: u64) -> ExecutionEvent {
        let domain = ClockDomain::simulation(clock).expect("fixture clock");
        let at = |n| Timestamp::from_nanos(domain, n);
        ExecutionEvent::new(
            EventId::from_u128(event),
            EpisodeId::from_u128(event + 10),
            ExecutionId::from_u128(event + 20),
            EventSequence::FIRST,
            at(recorded),
            ExecutionEventPayload::Observed {
                observation: MotionObservation::new(
                    DeviceId::from_u128(1),
                    at(sampled),
                    PlanarPose::new(FrameId::from_u128(2), 0.0, 0.0, 0.0).expect("pose"),
                    PlanarVelocity::new(FrameId::from_u128(2), 0.0, 0.0, 0.0).expect("velocity"),
                ),
            },
        )
        .expect("recording follows its original observation")
    }

    #[test]
    fn visual_event_output_preserves_both_times_clocks_and_causal_identities() {
        // Representation fixtures only, not World/calibration archive evidence.
        // Actual trusted stream membership is covered by the subprocess test.
        let world = [observed(41, 1, 20, 7)];
        let calibration = [observed(42, 2, 3, 2)];
        let physical = [observed(41, 3, 10, 8)];
        let mut output = Vec::new();
        write_visual_events(
            &mut output,
            [
                (VisualEventStream::World, &world),
                (VisualEventStream::Calibration, &calibration),
                (VisualEventStream::Physical, &physical),
            ],
        )
        .expect("original event view");
        let text = String::from_utf8(output).expect("text");
        let rows: Vec<_> = text
            .lines()
            .filter(|line| line.starts_with("event_stream="))
            .collect();
        assert_eq!(rows.len(), 3);
        for (row, event) in rows.iter().zip([world[0], calibration[0], physical[0]]) {
            for expected in [
                format!("event_id={}", event.event_id()),
                format!("episode={}", event.episode_id()),
                format!("execution={}", event.execution_id()),
                format!("recorded_clock={:?}", event.recorded_at().domain()),
                format!("evidence_clock={:?}", event.evidence_at().domain()),
                format!("recorded_nanos={}", event.recorded_at().as_nanos()),
                format!("evidence_nanos={}", event.evidence_at().as_nanos()),
                format!("payload={:?}", event.payload_ref()),
            ] {
                assert!(row.contains(&expected), "{row}");
            }
        }
        assert!(text.starts_with(
            "events_order=original_per_stream clocks=original cross_stream_order=not_inferred\n"
        ));
        assert!(text.ends_with("events_complete=true original_events=3\n"));
        assert!(
            rows[0].starts_with("event_stream=World")
                && rows[2].starts_with("event_stream=Physical")
        );
    }

    #[test]
    fn visual_event_output_failure_cannot_emit_a_complete_tail() {
        struct Limited {
            bytes: Vec<u8>,
            left: usize,
        }
        impl Write for Limited {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                if self.left == 0 {
                    return Err(io::ErrorKind::BrokenPipe.into());
                }
                let accepted = self.left.min(bytes.len());
                self.bytes.extend_from_slice(&bytes[..accepted]);
                self.left -= accepted;
                Ok(accepted)
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut output = Limited {
            bytes: Vec::new(),
            left: 150,
        };
        let physical = [observed(41, 1, 20, 7)];
        let error = write_visual_events(
            &mut output,
            [
                (VisualEventStream::World, &[]),
                (VisualEventStream::Calibration, &[]),
                (VisualEventStream::Physical, &physical),
            ],
        )
        .expect_err("partial output");
        assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
        assert!(
            !String::from_utf8(output.bytes)
                .expect("partial ASCII")
                .contains("events_complete=true")
        );
    }

    #[test]
    fn visual_event_named_path_values_are_not_reinterpreted_as_detail() {
        let args: Vec<std::ffi::OsString> = ["--visual", "/missing-episode", "--trust", "--events"]
            .into_iter()
            .map(Into::into)
            .collect();
        let error = inspect_visual_arguments(&args)
            .expect_err("named trust path is read, not a detail flag");
        assert!(
            error
                .to_string()
                .starts_with("visual inspection failed during configuration"),
            "{error}"
        );
        let trust = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../kinetra-worker/tests/vision_check_trust.pb");
        for suffix in [
            vec!["--output", "--events"],
            vec!["--deployment", "/missing-stream", "--attempt", "--events"],
        ] {
            let mut args: Vec<std::ffi::OsString> = ["--visual", "/missing-episode", "--trust"]
                .into_iter()
                .map(Into::into)
                .collect();
            args.push(trust.as_os_str().to_owned());
            args.extend(suffix.into_iter().map(std::ffi::OsString::from));
            assert!(
                inspect_visual_arguments(&args)
                    .expect_err("valid named suffix path syntax")
                    .to_string()
                    .starts_with("visual inspection failed during episode open")
            );
        }
    }

    #[test]
    fn visual_event_arguments_refuse_duplicate_unknown_or_misplaced_suffix_before_io() {
        for suffix in [
            vec!["--events", "--events"],
            vec!["--events", "value"],
            vec![
                "--events",
                "--deployment",
                "/missing",
                "--attempt",
                "/missing",
            ],
        ] {
            let mut args: Vec<std::ffi::OsString> =
                ["--visual", "/missing-episode", "--trust", "/missing-trust"]
                    .into_iter()
                    .map(Into::into)
                    .collect();
            args.extend(suffix.into_iter().map(std::ffi::OsString::from));
            assert_eq!(
                inspect_visual_arguments(&args)
                    .expect_err("invalid arguments before opening files")
                    .to_string(),
                USAGE
            );
        }
        let mut output = Vec::new();
        let error = inspect_visual(
            std::path::Path::new("/missing-episode"),
            std::path::Path::new("/missing-trust"),
            None,
            None,
            VisualDetail::OriginalEvents,
            &mut output,
        )
        .expect_err("trust first");
        assert!(error.to_string().contains("configuration open"));
        assert!(output.is_empty());
    }
}
