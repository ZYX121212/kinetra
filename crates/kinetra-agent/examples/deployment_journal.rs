//! Inspect a sealed deployment recording without loading a model or device.
//!
//! Run with `cargo run -p kinetra-agent --example deployment_journal -- <file>`.

use kinetra_core::{EpisodeId, ModelDeploymentHistory, RuntimeGenerationId};
use kinetra_protocol::{
    DeploymentStreamRecovery, DeploymentStreamStatus, MAX_DEPLOYMENT_JOURNAL_RECEIPTS,
    ModelDeploymentJournal,
};
use std::{
    error::Error,
    fs::File,
    io::{self, Write},
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let first = args.next();
    let stream = first.as_deref().is_some_and(|value| value == "--stream");
    let path = (if stream { args.next() } else { first })
        .filter(|_| args.next().is_none())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "usage: deployment_journal [--stream] <log.pb>",
            )
        })?;
    let mut file = File::open(path)?;
    if stream {
        let recovered =
            DeploymentStreamRecovery::<MAX_DEPLOYMENT_JOURNAL_RECEIPTS>::read_from(&mut file)?;
        eprintln!(
            "stream status={:?} valid_bytes={}",
            recovered.status(),
            recovered.valid_bytes()
        );
        print_history(
            recovered.episode_id(),
            recovered.generation(),
            recovered.history(),
        )?;
        if recovered.status() != DeploymentStreamStatus::Complete {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "incomplete evidence: printed only the validated prefix; no completed journal",
            )
            .into());
        }
    } else {
        let journal =
            ModelDeploymentJournal::<MAX_DEPLOYMENT_JOURNAL_RECEIPTS>::read_from(&mut file)?;
        print_history(
            journal.episode_id(),
            journal.generation(),
            journal.history(),
        )?;
    }
    Ok(())
}

fn print_history(
    episode: EpisodeId,
    generation: RuntimeGenerationId,
    history: &ModelDeploymentHistory<MAX_DEPLOYMENT_JOURNAL_RECEIPTS>,
) -> io::Result<()> {
    let mut output = io::stdout().lock();
    writeln!(
        output,
        "episode={} generation={} model={} receipts={}",
        episode,
        generation,
        history.model_id(),
        history.receipts().len()
    )?;
    for receipt in history.receipts() {
        writeln!(
            output,
            "{}..{} correlation={} execution={} {:?} => {:?}",
            receipt.started_at().as_nanos(),
            receipt.completed_at().as_nanos(),
            receipt.correlation_id(),
            receipt.execution_id(),
            receipt.action(),
            receipt.outcome()
        )?;
    }
    writeln!(
        output,
        "selection at recorded boundary (not live health): {:?}",
        history.snapshot()
    )?;
    Ok(())
}
