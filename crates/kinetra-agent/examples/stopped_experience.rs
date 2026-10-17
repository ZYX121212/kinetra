//! Read-only inspection with independently selected metadata; no publication or actuation.
use kinetra_agent::{AgentMemoryEpisodeReader, MemoryEpisodeBinding};
use kinetra_core::{DeviceId, MemoryEvidence, MemoryKind, RuntimeGenerationId, RuntimeId};
use kinetra_protocol::{MAX_EPISODE_ARCHIVE_BYTES, MemoryArchive};
use kinetra_runtime::{MotionVerificationConfig, MotionVerifier};
use std::{error::Error, fs::File, io::Read};
const USAGE: &str = "stopped_experience EPISODE INDEPENDENT_BINDING RUNTIME32 GENERATION32 DEVICE32 POSITION_TOL HEADING_TOL LINEAR_SPEED_TOL YAW_SPEED_TOL";
const BODY: &str = "Independent stopped motion source association; no physical facts asserted.";
const TAG: &str = "stopped-source-binding-v1";
fn identity(text: &std::ffi::OsStr) -> Result<u128, Box<dyn Error>> {
    let text = text.to_str().ok_or("non-UTF8 numeric argument")?;
    if text.len() != 32
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("expected independent nonzero 32-digit lowercase hexadecimal identity".into());
    }
    let value = u128::from_str_radix(text, 16)?;
    if value == 0 {
        return Err("reserved identity".into());
    }
    Ok(value)
}
fn scalar(text: &std::ffi::OsStr) -> Result<f64, Box<dyn Error>> {
    Ok(text.to_str().ok_or("non-UTF8 tolerance")?.parse()?)
}
fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).take(10).collect();
    let [
        episode,
        metadata,
        runtime,
        generation,
        device,
        position,
        heading,
        linear,
        yaw,
    ] = args.as_slice()
    else {
        return Err(USAGE.into());
    };
    // The caller selects this original association, never a queried Memory record.
    // Metadata and digests do not authenticate the producer or commissioned body.
    let association = MemoryArchive::read_from(&mut File::open(metadata)?)?;
    let snapshot = association.snapshot();
    let [record] = snapshot.records() else {
        return Err("one independent association required".into());
    };
    if !snapshot.tombstones().is_empty()
        || record.evidence() != MemoryEvidence::UnknownRecording
        || record.kind() != MemoryKind::Experience
        || record.body() != BODY
        || !record.tags().iter().map(AsRef::as_ref).eq([TAG])
        || record.sources().len() != 1
        || record.scope() != snapshot.scope()
    {
        return Err("expected original association metadata, not a queried fact".into());
    }
    let source = record.sources()[0];
    let binding = MemoryEpisodeBinding::new(
        source,
        RuntimeId::new(identity(runtime)?).ok_or("runtime")?,
        RuntimeGenerationId::new(identity(generation)?).ok_or("generation")?,
        record
            .conditions()
            .ok_or("independent body/skill required")?,
        DeviceId::from_u128(identity(device)?),
        MotionVerifier::new(MotionVerificationConfig::new(
            scalar(position)?,
            scalar(heading)?,
            scalar(linear)?,
            scalar(yaw)?,
        )?),
    )?;
    let mut bytes = Vec::new();
    File::open(episode)?
        .take(MAX_EPISODE_ARCHIVE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_EPISODE_ARCHIVE_BYTES {
        return Err("episode capacity".into());
    }
    let facts = AgentMemoryEpisodeReader::new(binding).decode_stopped_motion::<4096, 1>(&bytes)?;
    println!(
        "stopped_experience=verified original_task={:032x} original_session={:032x} original_recorded_at_nanos={} evidence={:?} historical_only=true task_completion=not_asserted producer_authentication=not_evaluated new_execution=unavailable",
        source.task().id().as_u128(),
        source.task().session().as_u128(),
        source.recorded_at().as_nanos(),
        facts.evidence()
    );
    println!("{}", facts.body());
    Ok(())
}
