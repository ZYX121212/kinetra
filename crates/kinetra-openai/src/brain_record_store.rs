//! Bounded immutable JSON artifacts, called only from blocking recording workers.
use crate::{BrainRecordError, BrainRecordKind, BrainRecordScope};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};
/// Maximum complete model-record file, checked before reading or serialization.
pub const MAX_BRAIN_RECORD_BYTES: usize =
    crate::MAX_RESPONSE_BYTES + crate::MAX_CONTEXT_BYTES + 8192;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Frame {
    pub(super) version: u16,
    pub(super) task: String,
    pub(super) session: String,
    pub(super) clock: String,
    pub(super) at_nanos: u64,
    pub(super) attempt: u16,
    pub(super) kind: BrainRecordKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) checked_nanos: Option<u64>,
    pub(super) payload: Value,
}
/// Reopened untrusted original object. Reading grants no model or device authority.
pub struct BrainRecord(pub(super) Frame);
impl BrainRecord {
    /// Reads a finite canonical artifact against independently selected identity.
    /// Invoke only on an ordinary blocking thread, outside any control/executor path.
    /// # Errors
    /// Rejects IO, excess bytes, ambiguity, version, identity or noncanonical JSON.
    pub fn read(
        path: &Path,
        scope: BrainRecordScope,
        clock: kinetra_core::ClockId,
    ) -> Result<Self, BrainRecordError> {
        let file = io("record reopen", File::open(path))?;
        let mut bytes = Vec::new();
        io(
            "record finite read",
            file.take((MAX_BRAIN_RECORD_BYTES + 1) as u64)
                .read_to_end(&mut bytes),
        )?;
        if bytes.len() > MAX_BRAIN_RECORD_BYTES {
            return Err(BrainRecordError::Capacity);
        }
        // Reject duplicate fields before serde's typed projection can discard them.
        let value = crate::json::decode(&bytes).map_err(BrainRecordError::ModelBoundary)?;
        let frame: Frame = serde_json::from_value(value).map_err(BrainRecordError::Json)?;
        if frame.version != 1
            || frame.task != format!("{:032x}", scope.task_id().as_u128())
            || frame.session != format!("{:032x}", scope.session_id().as_u128())
            || frame.clock != format!("{:032x}", clock.get())
        {
            return Err(BrainRecordError::Binding);
        }
        if usize::from(frame.attempt) >= crate::MAX_MODEL_ATTEMPTS
            || (frame.kind == BrainRecordKind::Root && frame.attempt != 0)
        {
            return Err(BrainRecordError::Capacity);
        }
        if frame.checked_nanos.is_some_and(|n| n > frame.at_nanos) {
            return Err(BrainRecordError::Binding);
        }
        if encode(&frame)? != bytes {
            return Err(BrainRecordError::Noncanonical);
        }
        Ok(Self(frame))
    }
    /// Returns original event category, never a physical outcome.
    #[must_use]
    pub const fn kind(&self) -> BrainRecordKind {
        self.0.kind
    }
    /// Returns the original admission-check instant in this recorder epoch.
    /// Older artifacts return None; recording time is not a substitute.
    #[must_use]
    pub const fn checked_nanos(&self) -> Option<u64> {
        self.0.checked_nanos
    }
    /// Returns zero-based original invocation index; root uses zero without an attempt.
    #[must_use]
    pub const fn attempt(&self) -> u16 {
        self.0.attempt
    }
    /// Returns original time in the explicitly bound recorder clock epoch.
    #[must_use]
    pub const fn recorded_nanos(&self) -> u64 {
        self.0.at_nanos
    }
    /// Borrows the complete recorded normalized object or observable result data.
    /// This is untrusted data, not authenticated input or an accepted tool proposal.
    #[must_use]
    pub const fn payload(&self) -> &Value {
        &self.0.payload
    }
}
struct Bounded(Vec<u8>);
impl Write for Bounded {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > MAX_BRAIN_RECORD_BYTES.saturating_sub(self.0.len()) {
            return Err(std::io::Error::other("bounded model record exceeded"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
pub(super) fn encode(value: &impl Serialize) -> Result<Vec<u8>, BrainRecordError> {
    let mut writer = Bounded(Vec::new());
    serde_json::to_writer(&mut writer, value).map_err(|e| {
        if e.is_io() {
            BrainRecordError::Capacity
        } else {
            BrainRecordError::Json(e)
        }
    })?;
    Ok(writer.0)
}
pub(super) fn payload(value: &impl Serialize, limit: usize) -> Result<Value, BrainRecordError> {
    let bytes = encode(value)?;
    if bytes.len() > limit {
        return Err(BrainRecordError::Capacity);
    }
    crate::json::decode(&bytes).map_err(BrainRecordError::ModelBoundary)
}
pub(super) fn initialize(directory: &Path) -> Result<(), BrainRecordError> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    io(
        "exclusive model record directory",
        builder.create(directory),
    )?;
    let parent = directory
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    sync_dir(parent, "model record parent sync")
}
pub(super) fn publish(
    directory: &Path,
    name: &str,
    frame: &Frame,
    scope: BrainRecordScope,
    clock: kinetra_core::ClockId,
) -> Result<(), BrainRecordError> {
    let bytes = encode(frame)?;
    let path = directory.join(name);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = io("exclusive model record file", options.open(&path))?;
    io("model record write", file.write_all(&bytes))?;
    io("model record flush", file.flush())?;
    io("model record file sync", file.sync_all())?;
    sync_dir(directory, "model record directory sync")?;
    drop(file);
    let reopened = BrainRecord::read(&path, scope, clock)?;
    if encode(&reopened.0)? != bytes {
        return Err(BrainRecordError::Noncanonical);
    }
    Ok(())
}
fn sync_dir(path: &Path, stage: &'static str) -> Result<(), BrainRecordError> {
    #[cfg(unix)]
    {
        io(stage, File::open(path).and_then(|f| f.sync_all()))?;
    }
    #[cfg(not(unix))]
    {
        let _ = (path, stage);
    }
    Ok(())
}
fn io<T>(stage: &'static str, result: std::io::Result<T>) -> Result<T, BrainRecordError> {
    result.map_err(|cause| BrainRecordError::Io { stage, cause })
}
