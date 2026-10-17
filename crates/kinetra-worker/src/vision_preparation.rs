//! Durable original pre-admission metadata, never control or physical evidence.
use super::BootstrapError;
use kinetra_protocol::WorldSessionPreparation;
use std::{fs::File, path::Path};

/// No overwrite; publish, close and independently decode before admission.
/// Failure preserves the original file/partial artifact and prevents motion.
pub(super) fn publish(
    root: &Path,
    preparation: &WorldSessionPreparation,
) -> Result<(), BootstrapError> {
    let path = root.join("world-session-preparation.pb");
    let mut file = File::create_new(&path).map_err(BootstrapError::Io)?;
    preparation
        .write_to(&mut file)
        .map_err(BootstrapError::contract)?;
    file.sync_all().map_err(BootstrapError::Io)?;
    drop(file);
    File::open(root)
        .and_then(|directory| directory.sync_all())
        .map_err(BootstrapError::Io)?;
    let reopened =
        WorldSessionPreparation::read_from(&mut File::open(path).map_err(BootstrapError::Io)?)
            .map_err(BootstrapError::contract)?;
    if reopened != *preparation {
        return Err(BootstrapError::FileEvidence);
    }
    Ok(())
}
