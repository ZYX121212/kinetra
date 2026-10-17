//! Original local command observations; integrity is not producer authentication.
use crate::episode_wire::SealedArchive;
use kinetra_core::{ClockDomain, ClockId, ClockKind, SessionId, TaskId, Timestamp};
use prost::Message;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{error::Error, fmt, io::Read};

#[cfg(unix)]
use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::Path,
};

/// Complete envelope ceiling, including escaping of bounded observable responses.
pub const MAX_TASK_COMMAND_RECORD_BYTES: usize = 128 * 1024;
/// Maximum local input observations; matches the finite development bridge.
pub const MAX_TASK_COMMAND_INPUTS: u16 = 64;
/// Maximum record stages; no growth or renewed budget is implied.
pub const MAX_TASK_COMMAND_RECORDS: u16 = 384;

/// Independent expected identity. This is not authentication or task permission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskCommandScope {
    task: TaskId,
    session: SessionId,
    clock: ClockId,
}
impl TaskCommandScope {
    /// Validates nonzero original identities; no authorization is created.
    /// # Errors
    /// Rejects reserved zero task or session identities.
    pub fn new(
        task: TaskId,
        session: SessionId,
        clock: ClockId,
    ) -> Result<Self, TaskCommandRecordError> {
        if task.as_u128() == 0 || session.as_u128() == 0 {
            return Err(TaskCommandRecordError::Scope);
        }
        Ok(Self {
            task,
            session,
            clock,
        })
    }
    /// Returns original task identity.
    #[must_use]
    pub const fn task_id(self) -> TaskId {
        self.task
    }
    /// Returns original session identity.
    #[must_use]
    pub const fn session_id(self) -> SessionId {
        self.session
    }
    /// Returns original monotonic clock identity.
    #[must_use]
    pub const fn clock_id(self) -> ClockId {
        self.clock
    }
}
/// Observable refusal or control reason; model/private reasoning is excluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskCommandReason {
    /// Unsupported syntax or invalid input encoding.
    Malformed,
    /// Only a bounded prefix of an oversized/truncated input was observed.
    IncompleteInput,
    /// Task/session or other original scope differs.
    Scope,
    /// Immutable arguments differ for an existing call.
    CallConflict,
    /// Original state/skill metadata is no longer current.
    Context,
    /// Original call capacity is exhausted.
    Capacity,
    /// Worker invocation identity differs from its original reserved slot.
    Invocation,
    /// Source selection or semantic admission failed.
    Admission,
    /// Independent goal constraint refused the new step.
    Goal,
    /// Caller requested an independent safe stop.
    CallerStop,
    /// Another command arrived while a physical step was active.
    UnexpectedDuringMotion,
    /// A source read failed; no complete-input assertion is implied.
    ReadFailure,
}
/// Source observation or local output stage, never a physical outcome or remote ACK.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum TaskCommandEvent {
    /// Original finite bytes. `complete=false` explicitly identifies only a prefix.
    Input {
        /// Original received bytes.
        bytes: Vec<u8>,
        /// Whether all bytes through the line boundary were observed.
        complete: bool,
    },
    /// Original local refusal; this creates no execution permission.
    Rejected(TaskCommandReason),
    /// An accepted control command with no separate local response.
    ControlAccepted(TaskCommandReason),
    /// Original response bytes, optionally referencing an earlier input's cached result.
    Response {
        /// Exact response, without the transport newline.
        bytes: String,
        /// Earlier original input for duplicate delivery, if any.
        original_input: Option<u16>,
    },
    /// Recording gate before attempting stdout write/flush.
    LocalWritePrepared,
    /// Original local write and flush completed; not remote receipt/ACK evidence.
    LocalWriteCompleted,
    /// Local write or flush failed; prepared/result records do not establish delivery.
    LocalWriteFailed,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    version: u16,
    task: u128,
    session: u128,
    clock: u128,
    sequence: u16,
    input: u16,
    received: u64,
    recorded: u64,
    event: TaskCommandEvent,
}
/// Immutable untrusted command record. Public reading never seals an outcome or
/// resumes a task. A caller must bind producer, root, source counts and stage history.
#[derive(Debug, Clone)]
pub struct TaskCommandRecord {
    frame: Frame,
    scope: TaskCommandScope,
}
impl TaskCommandRecord {
    /// Holds one bounded original observation, outside a device control path.
    /// # Errors
    /// Rejects incompatible clocks, regressed times, sequence/input or payload bounds.
    pub fn new(
        scope: TaskCommandScope,
        sequence: u16,
        input: u16,
        received: Timestamp,
        recorded: Timestamp,
        event: TaskCommandEvent,
    ) -> Result<Self, TaskCommandRecordError> {
        if received.domain().kind() != ClockKind::Monotonic
            || received.domain().id() != scope.clock
            || recorded.domain() != received.domain()
            || recorded.as_nanos() < received.as_nanos()
        {
            return Err(TaskCommandRecordError::Scope);
        }
        if sequence >= MAX_TASK_COMMAND_RECORDS || input >= MAX_TASK_COMMAND_INPUTS {
            return Err(TaskCommandRecordError::Bounds);
        }
        match &event {
            TaskCommandEvent::Input { bytes, .. } if bytes.len() > 1536 => {
                return Err(TaskCommandRecordError::Bounds);
            }
            TaskCommandEvent::Response {
                bytes,
                original_input,
            } if bytes.len() > 16384 || original_input.is_some_and(|n| n >= input) => {
                return Err(TaskCommandRecordError::Bounds);
            }
            _ => {}
        }
        Ok(Self {
            frame: Frame {
                version: 1,
                task: scope.task.as_u128(),
                session: scope.session.as_u128(),
                clock: scope.clock.get(),
                sequence,
                input,
                received: received.as_nanos(),
                recorded: recorded.as_nanos(),
                event,
            },
            scope,
        })
    }
    /// Returns original identity; it remains untrusted producer data.
    #[must_use]
    pub const fn scope(&self) -> TaskCommandScope {
        self.scope
    }
    /// Borrows complete untrusted original event bytes and classification.
    #[must_use]
    pub const fn event(&self) -> &TaskCommandEvent {
        &self.frame.event
    }
    /// Returns original producer sequence, not a completeness claim.
    #[must_use]
    pub const fn sequence(&self) -> u16 {
        self.frame.sequence
    }
    /// Returns source input ordinal, even when it was queued during physical control.
    #[must_use]
    pub const fn input_index(&self) -> u16 {
        self.frame.input
    }
    /// Returns exact original source reception time without refreshing it.
    #[must_use]
    pub fn received_at(&self) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::new(ClockKind::Monotonic, self.scope.clock),
            self.frame.received,
        )
    }
    /// Returns original record construction time in the same bound clock.
    #[must_use]
    pub fn recorded_at(&self) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::new(ClockKind::Monotonic, self.scope.clock),
            self.frame.recorded,
        )
    }
    /// Encodes canonical bounded source data with an integrity digest.
    /// # Errors
    /// Retains serialization failure or the complete envelope size refusal.
    pub fn encode(&self) -> Result<Vec<u8>, TaskCommandRecordError> {
        let body = serde_json::to_vec(&self.frame).map_err(TaskCommandRecordError::Json)?;
        let bytes = SealedArchive {
            sha256: Sha256::digest(&body).to_vec(),
            body,
        }
        .encode_to_vec();
        if bytes.len() > MAX_TASK_COMMAND_RECORD_BYTES {
            return Err(TaskCommandRecordError::Bounds);
        }
        Ok(bytes)
    }
    /// Decodes against independently chosen expected scope; bytes remain untrusted.
    /// # Errors
    /// Rejects bounds, corruption, duplicate/unknown/noncanonical fields, version or scope.
    pub fn decode(
        bytes: &[u8],
        expected: TaskCommandScope,
    ) -> Result<Self, TaskCommandRecordError> {
        if bytes.len() > MAX_TASK_COMMAND_RECORD_BYTES {
            return Err(TaskCommandRecordError::Bounds);
        }
        let outer = SealedArchive::decode(bytes).map_err(TaskCommandRecordError::Decode)?;
        if outer.encode_to_vec() != bytes || outer.sha256 != Sha256::digest(&outer.body).as_slice()
        {
            return Err(TaskCommandRecordError::Integrity);
        }
        let frame: Frame =
            serde_json::from_slice(&outer.body).map_err(TaskCommandRecordError::Json)?;
        if frame.version != 1
            || frame.task != expected.task.as_u128()
            || frame.session != expected.session.as_u128()
            || frame.clock != expected.clock.get()
        {
            return Err(TaskCommandRecordError::Scope);
        }
        let clock = ClockDomain::new(ClockKind::Monotonic, expected.clock);
        let record = Self::new(
            expected,
            frame.sequence,
            frame.input,
            Timestamp::from_nanos(clock, frame.received),
            Timestamp::from_nanos(clock, frame.recorded),
            frame.event,
        )?;
        if record.encode()?.as_slice() != bytes {
            return Err(TaskCommandRecordError::Integrity);
        }
        Ok(record)
    }
    /// Reads a finite original envelope outside control/executor paths.
    /// # Errors
    /// Retains IO failure and all scope, size, canonicality and integrity refusals.
    pub fn read_from(
        reader: &mut impl Read,
        expected: TaskCommandScope,
    ) -> Result<Self, TaskCommandRecordError> {
        let mut bytes = Vec::new();
        reader
            .take((MAX_TASK_COMMAND_RECORD_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(TaskCommandRecordError::Io)?;
        Self::decode(&bytes, expected)
    }
    /// Exclusively saves, syncs, closes and independently reopens original bytes.
    /// Failed/partial destinations remain and are never overwritten or retried.
    /// # Errors
    /// Retains original IO or canonical source failure. Call outside control.
    #[cfg(unix)]
    pub fn publish_new(&self, path: &Path) -> Result<(), TaskCommandRecordError> {
        let bytes = self.encode()?;
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(path).map_err(TaskCommandRecordError::Io)?;
        file.write_all(&bytes).map_err(TaskCommandRecordError::Io)?;
        file.sync_all().map_err(TaskCommandRecordError::Io)?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        File::open(parent)
            .and_then(|f| f.sync_all())
            .map_err(TaskCommandRecordError::Io)?;
        drop(file);
        let reopened = Self::read_from(
            &mut File::open(path).map_err(TaskCommandRecordError::Io)?,
            self.scope,
        )?;
        if reopened.encode()? != bytes {
            return Err(TaskCommandRecordError::Integrity);
        }
        Ok(())
    }
}
/// Original source failure; no decoding error grants authority or produces a receipt.
#[derive(Debug)]
pub enum TaskCommandRecordError {
    /// Original task/session/clock/time/version differs.
    Scope,
    /// Fixed input, record or payload ceiling exceeded.
    Bounds,
    /// Canonical bytes or integrity digest differs.
    Integrity,
    /// Original serialization/deserialization failure.
    Json(serde_json::Error),
    /// Original envelope decode failure.
    Decode(prost::DecodeError),
    /// Original file operation failure, including existing destinations.
    Io(std::io::Error),
}
impl fmt::Display for TaskCommandRecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "task command record rejected: {self:?}")
    }
}
impl Error for TaskCommandRecordError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Json(e) => Some(e),
            Self::Decode(e) => Some(e),
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scope() -> TaskCommandScope {
        TaskCommandScope::new(
            TaskId::from_u128(1),
            SessionId::from_u128(2),
            ClockId::new(3).expect("clock"),
        )
        .expect("scope")
    }
    fn at(n: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::new(ClockKind::Monotonic, scope().clock_id()),
            n,
        )
    }
    #[test]
    fn task_command_record_preserves_complete_original_data_and_times_without_authority() {
        for event in [
            TaskCommandEvent::Input {
                bytes: b"invoke-once original\n".to_vec(),
                complete: true,
            },
            TaskCommandEvent::Rejected(TaskCommandReason::CallConflict),
            TaskCommandEvent::Response {
                bytes: "{\"verified\":false}".into(),
                original_input: Some(1),
            },
            TaskCommandEvent::LocalWritePrepared,
            TaskCommandEvent::LocalWriteCompleted,
            TaskCommandEvent::LocalWriteFailed,
        ] {
            let record = TaskCommandRecord::new(scope(), 9, 2, at(10), at(40), event.clone())
                .expect("original");
            let decoded = TaskCommandRecord::decode(&record.encode().expect("bytes"), scope())
                .expect("reopen");
            assert_eq!(decoded.event(), &event);
            assert_eq!(decoded.received_at(), at(10));
            assert_eq!(decoded.recorded_at(), at(40));
            assert_eq!(decoded.sequence(), 9);
            assert_eq!(decoded.input_index(), 2);
        }
    }
    #[test]
    fn task_command_record_rejects_scope_time_bounds_and_corrupt_or_ambiguous_source() {
        let record = TaskCommandRecord::new(
            scope(),
            0,
            0,
            at(10),
            at(20),
            TaskCommandEvent::Input {
                bytes: b"state\n".to_vec(),
                complete: true,
            },
        )
        .expect("record");
        let bytes = record.encode().expect("bytes");
        let foreign = TaskCommandScope::new(
            TaskId::from_u128(9),
            scope().session_id(),
            scope().clock_id(),
        )
        .expect("foreign");
        assert!(TaskCommandRecord::decode(&bytes, foreign).is_err());
        let mut corrupt = bytes.clone();
        corrupt[8] ^= 1;
        assert!(TaskCommandRecord::decode(&corrupt, scope()).is_err());
        let mut outer = SealedArchive::decode(bytes.as_slice()).expect("outer");
        let original = String::from_utf8(outer.body.clone()).expect("JSON");
        for body in [
            original.replacen('{', "{\"version\":1,", 1),
            original.replace("\"version\":1", "\"version\":2"),
            format!("{original} "),
        ] {
            outer.body = body.into_bytes();
            outer.sha256 = Sha256::digest(&outer.body).to_vec();
            assert!(TaskCommandRecord::decode(&outer.encode_to_vec(), scope()).is_err());
        }
    }
    #[test]
    fn task_command_record_rejects_invalid_clocks_and_fixed_input_and_record_budgets() {
        assert!(
            TaskCommandRecord::new(
                scope(),
                0,
                0,
                at(20),
                at(10),
                TaskCommandEvent::LocalWritePrepared
            )
            .is_err()
        );
        assert!(
            TaskCommandRecord::new(
                scope(),
                384,
                0,
                at(10),
                at(20),
                TaskCommandEvent::LocalWritePrepared
            )
            .is_err()
        );
        assert!(
            TaskCommandRecord::new(
                scope(),
                0,
                64,
                at(10),
                at(20),
                TaskCommandEvent::LocalWritePrepared
            )
            .is_err()
        );
        assert!(
            TaskCommandRecord::new(
                scope(),
                0,
                0,
                at(10),
                at(20),
                TaskCommandEvent::Input {
                    bytes: vec![0; 1537],
                    complete: false
                }
            )
            .is_err()
        );
        assert!(
            TaskCommandRecord::new(
                scope(),
                0,
                1,
                at(10),
                at(20),
                TaskCommandEvent::Response {
                    bytes: "old".into(),
                    original_input: Some(1)
                }
            )
            .is_err()
        );
        assert!(
            TaskCommandRecord::read_from(
                &mut std::io::Cursor::new(vec![0; MAX_TASK_COMMAND_RECORD_BYTES + 1]),
                scope()
            )
            .is_err()
        );
    }
    #[cfg(unix)]
    #[test]
    fn task_command_record_publishes_exclusively_and_preserves_original_on_collision() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "kinetra-command-source-{}-{unique}",
            std::process::id()
        ));
        std::fs::create_dir(&directory).expect("owned directory");
        let path = directory.join("source.pb");
        let record = TaskCommandRecord::new(
            scope(),
            0,
            0,
            at(10),
            at(20),
            TaskCommandEvent::Rejected(TaskCommandReason::Scope),
        )
        .expect("record");
        record.publish_new(&path).expect("save close reopen");
        let original = std::fs::read(&path).expect("original");
        assert!(record.publish_new(&path).is_err());
        assert_eq!(std::fs::read(&path).expect("retained"), original);
        std::fs::remove_dir_all(directory).expect("remove owned fixture");
    }
}
