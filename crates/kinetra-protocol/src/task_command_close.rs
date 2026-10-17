//! Original command-producer closure; never authentication or physical completion.
use crate::{
    TaskCommandExtent, TaskCommandHistory, TaskCommandHistoryError, TaskCommandRecord,
    TaskCommandRecordError, TaskCommandScope, episode_wire::SealedArchive,
};
use kinetra_core::{ClockDomain, ClockKind, Timestamp};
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
const MAX_BYTES: usize = 2048;

/// Reason the finite input producer stopped; only `Eof` observes the underlying EOF.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskCommandIngressEndReason {
    /// Empty read after all previously observed input frames.
    Eof,
    /// Exactly 64 frames produced; no assertion about remaining stdin bytes.
    InputLimit,
    /// An invalid or incomplete input terminated the finite parser.
    RejectedInput,
    /// Original input IO failed.
    ReadFailure,
}
/// Independent finite ingress-producer report, including attempted unsent frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskCommandIngressEnd {
    produced: u16,
    at: Timestamp,
    reason: TaskCommandIngressEndReason,
}
impl TaskCommandIngressEnd {
    /// Validates original finite producer count and monotonic end time.
    /// # Errors
    /// Rejects more than 64 frames or a limit report with a different count.
    pub fn new(
        produced: u16,
        at: Timestamp,
        reason: TaskCommandIngressEndReason,
    ) -> Result<Self, TaskCommandCloseError> {
        if (produced == 0 && reason != TaskCommandIngressEndReason::Eof)
            || produced > 64
            || at.domain().kind() != ClockKind::Monotonic
            || (reason == TaskCommandIngressEndReason::InputLimit && produced != 64)
        {
            return Err(TaskCommandCloseError::Invalid);
        }
        Ok(Self {
            produced,
            at,
            reason,
        })
    }
    /// Returns original producer frame count, including an attempted unsent final frame.
    #[must_use]
    pub const fn produced_inputs(self) -> u16 {
        self.produced
    }
    /// Returns original finite producer end time.
    #[must_use]
    pub const fn ended_at(self) -> Timestamp {
        self.at
    }
    /// Returns original end cause; a parser/limit end is not underlying stream EOF.
    #[must_use]
    pub const fn reason(self) -> TaskCommandIngressEndReason {
        self.reason
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct End {
    produced: u16,
    at: u64,
    reason: TaskCommandIngressEndReason,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    version: u16,
    task: u128,
    session: u128,
    clock: u128,
    records: u16,
    inputs: u16,
    closed: u64,
    ingress: Option<End>,
}
/// Original record-producer extent and optional observed ingress end.
/// Not a task receipt, producer authentication, or whole model/physical archive.
#[derive(Debug, Clone)]
pub struct TaskCommandCloseRecord {
    frame: Frame,
    scope: TaskCommandScope,
}
impl TaskCommandCloseRecord {
    /// Binds a producer's original assigned record/input extent to its close time.
    /// Missing ingress remains explicit; attempted but unrecorded frames remain detectable.
    /// # Errors
    /// Rejects an incompatible ingress clock/time or fewer produced than recorded inputs.
    pub fn new(
        scope: TaskCommandScope,
        extent: TaskCommandExtent,
        at: Timestamp,
        ingress: Option<TaskCommandIngressEnd>,
    ) -> Result<Self, TaskCommandCloseError> {
        if at.domain().kind() != ClockKind::Monotonic
            || at.domain().id() != scope.clock_id()
            || ingress.is_some_and(|end| {
                end.at.domain() != at.domain()
                    || end.at.as_nanos() > at.as_nanos()
                    || end.produced < extent.input_count()
            })
        {
            return Err(TaskCommandCloseError::Invalid);
        }
        Ok(Self {
            scope,
            frame: Frame {
                version: 1,
                task: scope.task_id().as_u128(),
                session: scope.session_id().as_u128(),
                clock: scope.clock_id().get(),
                records: extent.record_count(),
                inputs: extent.input_count(),
                closed: at.as_nanos(),
                ingress: ingress.map(|end| End {
                    produced: end.produced,
                    at: end.at.as_nanos(),
                    reason: end.reason,
                }),
            },
        })
    }
    /// Returns the original extent; unrecorded source frames may still exist.
    /// # Errors
    /// Rejects invalid original counts without substituting a smaller observed prefix.
    pub fn extent(&self) -> Result<TaskCommandExtent, TaskCommandCloseError> {
        TaskCommandExtent::new(self.frame.records, self.frame.inputs)
            .map_err(TaskCommandCloseError::History)
    }
    /// Returns original producer close time without refreshing it.
    #[must_use]
    pub fn closed_at(&self) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::new(ClockKind::Monotonic, self.scope.clock_id()),
            self.frame.closed,
        )
    }
    /// Returns the observed original ingress end, or explicitly unknown closure.
    #[must_use]
    pub fn ingress_end(&self) -> Option<TaskCommandIngressEnd> {
        self.frame
            .ingress
            .as_ref()
            .map(|end| TaskCommandIngressEnd {
                produced: end.produced,
                at: Timestamp::from_nanos(self.closed_at().domain(), end.at),
                reason: end.reason,
            })
    }
    /// Checks exact extent and observed ingress closure against every original record.
    /// Only finite command-producer closure is established. Rejection, limit, failed
    /// local write and accepted stop remain distinct facts; no physical success is implied.
    /// Call outside control paths. Iteration stays bounded by the original extent.
    /// # Errors
    /// Rejects missing ingress, unrecorded frames, open dispositions/writes or later records.
    pub fn require_closed_history<'a>(
        &self,
        records: impl IntoIterator<Item = &'a TaskCommandRecord>,
    ) -> Result<TaskCommandHistory, TaskCommandCloseError> {
        let extent = self.extent()?;
        let end = self
            .ingress_end()
            .ok_or(TaskCommandCloseError::Incomplete)?;
        if end.produced != extent.input_count() {
            return Err(TaskCommandCloseError::Incomplete);
        }
        let mut late = false;
        let history = TaskCommandHistory::verify(
            records.into_iter().inspect(|record| {
                late |= record.recorded_at().as_nanos() > self.frame.closed
                    || record.received_at().as_nanos() > end.at.as_nanos();
            }),
            self.scope,
            extent,
        )
        .map_err(TaskCommandCloseError::History)?;
        if late || history.undisposed_inputs() != 0 || history.pending_local_writes() != 0 {
            return Err(TaskCommandCloseError::Incomplete);
        }
        Ok(history)
    }
    /// Encodes canonical, finite original closure data with an integrity digest.
    /// # Errors
    /// Preserves serialization failure; rejects oversized envelopes.
    pub fn encode(&self) -> Result<Vec<u8>, TaskCommandCloseError> {
        let body = serde_json::to_vec(&self.frame)
            .map_err(|e| TaskCommandCloseError::Record(TaskCommandRecordError::Json(e)))?;
        let bytes = SealedArchive {
            sha256: Sha256::digest(&body).to_vec(),
            body,
        }
        .encode_to_vec();
        if bytes.len() > MAX_BYTES {
            return Err(TaskCommandCloseError::Invalid);
        }
        Ok(bytes)
    }
    /// Reads an independently scoped original closure; bytes remain unauthenticated.
    /// # Errors
    /// Rejects corruption, noncanonical/duplicate fields, scope, version, time and counts.
    pub fn read_from(
        reader: &mut impl Read,
        scope: TaskCommandScope,
    ) -> Result<Self, TaskCommandCloseError> {
        let mut bytes = Vec::new();
        reader
            .take((MAX_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|e| TaskCommandCloseError::Record(TaskCommandRecordError::Io(e)))?;
        if bytes.len() > MAX_BYTES {
            return Err(TaskCommandCloseError::Invalid);
        }
        let outer = SealedArchive::decode(bytes.as_slice())
            .map_err(|e| TaskCommandCloseError::Record(TaskCommandRecordError::Decode(e)))?;
        if outer.encode_to_vec() != bytes || outer.sha256 != Sha256::digest(&outer.body).as_slice()
        {
            return Err(TaskCommandCloseError::Invalid);
        }
        let frame: Frame = serde_json::from_slice(&outer.body)
            .map_err(|e| TaskCommandCloseError::Record(TaskCommandRecordError::Json(e)))?;
        if frame.version != 1
            || frame.task != scope.task_id().as_u128()
            || frame.session != scope.session_id().as_u128()
            || frame.clock != scope.clock_id().get()
        {
            return Err(TaskCommandCloseError::Invalid);
        }
        let domain = ClockDomain::new(ClockKind::Monotonic, scope.clock_id());
        let ingress = frame
            .ingress
            .map(|end| {
                TaskCommandIngressEnd::new(
                    end.produced,
                    Timestamp::from_nanos(domain, end.at),
                    end.reason,
                )
            })
            .transpose()?;
        let value = Self::new(
            scope,
            TaskCommandExtent::new(frame.records, frame.inputs)
                .map_err(TaskCommandCloseError::History)?,
            Timestamp::from_nanos(domain, frame.closed),
            ingress,
        )?;
        if value.encode()? != bytes {
            return Err(TaskCommandCloseError::Invalid);
        }
        Ok(value)
    }
    /// Exclusively saves, syncs, closes and independently reopens original closure bytes.
    /// # Errors
    /// Retains original IO errors; never overwrites an existing or partial destination.
    #[cfg(unix)]
    pub fn publish_new(&self, path: &Path) -> Result<(), TaskCommandCloseError> {
        use std::os::unix::fs::OpenOptionsExt;
        let bytes = self.encode()?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .map_err(io_error)?;
        file.write_all(&bytes).map_err(io_error)?;
        file.sync_all().map_err(io_error)?;
        File::open(
            path.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new(".")),
        )
        .and_then(|f| f.sync_all())
        .map_err(io_error)?;
        drop(file);
        let reopened = Self::read_from(&mut File::open(path).map_err(io_error)?, self.scope)?;
        if reopened.encode()? != bytes {
            return Err(TaskCommandCloseError::Invalid);
        }
        Ok(())
    }
}
#[cfg(unix)]
fn io_error(error: std::io::Error) -> TaskCommandCloseError {
    TaskCommandCloseError::Record(TaskCommandRecordError::Io(error))
}
/// Original closure validation failure; no error grants permission.
#[derive(Debug)]
pub enum TaskCommandCloseError {
    /// Original scope, time, encoding or bounded end report differs.
    Invalid,
    /// Ingress closure, input disposition or output completion remains unproven.
    Incomplete,
    /// Original bounded source/IO failure.
    Record(TaskCommandRecordError),
    /// Original finite history failure.
    History(TaskCommandHistoryError),
}
impl fmt::Display for TaskCommandCloseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "task command closure rejected: {self:?}")
    }
}
impl Error for TaskCommandCloseError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Record(e) => Some(e),
            Self::History(e) => Some(e),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TaskCommandEvent, TaskCommandReason};
    use kinetra_core::{ClockId, SessionId, TaskId};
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
    fn records() -> Vec<TaskCommandRecord> {
        vec![
            TaskCommandRecord::new(
                scope(),
                0,
                0,
                at(10),
                at(20),
                TaskCommandEvent::Input {
                    bytes: b"half".to_vec(),
                    complete: false,
                },
            )
            .expect("input"),
            TaskCommandRecord::new(
                scope(),
                1,
                0,
                at(10),
                at(21),
                TaskCommandEvent::Rejected(TaskCommandReason::IncompleteInput),
            )
            .expect("refusal"),
        ]
    }
    fn close(end: Option<TaskCommandIngressEnd>) -> TaskCommandCloseRecord {
        TaskCommandCloseRecord::new(
            scope(),
            TaskCommandExtent::new(2, 1).expect("extent"),
            at(30),
            end,
        )
        .expect("close")
    }
    fn end(reason: TaskCommandIngressEndReason, count: u16) -> TaskCommandIngressEnd {
        TaskCommandIngressEnd::new(count, at(11), reason).expect("end")
    }
    #[test]
    fn command_close_retains_exact_counts_reason_and_original_time_without_physical_success() {
        let closed = close(Some(end(TaskCommandIngressEndReason::RejectedInput, 1)));
        let bytes = closed.encode().expect("encode");
        let reopened =
            TaskCommandCloseRecord::read_from(&mut bytes.as_slice(), scope()).expect("reopen");
        assert_eq!(reopened.encode().expect("original"), bytes);
        assert_eq!(reopened.closed_at(), at(30));
        assert_eq!(
            reopened.ingress_end().expect("end").reason(),
            TaskCommandIngressEndReason::RejectedInput
        );
        assert_eq!(reopened.ingress_end().expect("end").produced_inputs(), 1);
        assert_eq!(
            reopened
                .require_closed_history(&records())
                .expect("closed rejected producer")
                .rejected_inputs(),
            1
        );
    }
    #[test]
    fn command_close_refuses_unknown_unrecorded_open_and_late_source() {
        assert!(matches!(
            close(None).require_closed_history(&records()),
            Err(TaskCommandCloseError::Incomplete)
        ));
        assert!(matches!(
            close(Some(end(TaskCommandIngressEndReason::Eof, 2)))
                .require_closed_history(&records()),
            Err(TaskCommandCloseError::Incomplete)
        ));
        let missing = records();
        assert!(
            close(Some(end(TaskCommandIngressEndReason::Eof, 1)))
                .require_closed_history(&missing[..1])
                .is_err()
        );
        let open = TaskCommandCloseRecord::new(
            scope(),
            TaskCommandExtent::new(1, 1).expect("extent"),
            at(30),
            Some(end(TaskCommandIngressEndReason::Eof, 1)),
        )
        .expect("close");
        assert!(matches!(
            open.require_closed_history(&missing[..1]),
            Err(TaskCommandCloseError::Incomplete)
        ));
        let early = TaskCommandCloseRecord::new(
            scope(),
            TaskCommandExtent::new(2, 1).expect("extent"),
            at(20),
            Some(end(TaskCommandIngressEndReason::Eof, 1)),
        )
        .expect("close");
        assert!(matches!(
            early.require_closed_history(&missing),
            Err(TaskCommandCloseError::Incomplete)
        ));
        let before_input = TaskCommandCloseRecord::new(
            scope(),
            TaskCommandExtent::new(2, 1).expect("extent"),
            at(30),
            Some(
                TaskCommandIngressEnd::new(1, at(9), TaskCommandIngressEndReason::Eof)
                    .expect("original early end"),
            ),
        )
        .expect("record");
        assert!(matches!(
            before_input.require_closed_history(&missing),
            Err(TaskCommandCloseError::Incomplete)
        ));
        let pending = vec![
            TaskCommandRecord::new(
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
            .expect("input"),
            TaskCommandRecord::new(
                scope(),
                1,
                0,
                at(10),
                at(21),
                TaskCommandEvent::Response {
                    bytes: "original".into(),
                    original_input: None,
                },
            )
            .expect("response"),
        ];
        assert!(matches!(
            close(Some(end(TaskCommandIngressEndReason::Eof, 1))).require_closed_history(&pending),
            Err(TaskCommandCloseError::Incomplete)
        ));
    }
    #[test]
    fn command_close_refuses_invalid_scope_encoding_and_fixed_producer_counts() {
        assert!(
            TaskCommandIngressEnd::new(0, at(10), TaskCommandIngressEndReason::RejectedInput)
                .is_err()
        );
        assert!(
            TaskCommandIngressEnd::new(63, at(10), TaskCommandIngressEndReason::InputLimit)
                .is_err()
        );
        assert!(TaskCommandIngressEnd::new(65, at(10), TaskCommandIngressEndReason::Eof).is_err());
        let closed = close(Some(end(TaskCommandIngressEndReason::Eof, 1)));
        let bytes = closed.encode().expect("bytes");
        let foreign = TaskCommandScope::new(
            TaskId::from_u128(9),
            scope().session_id(),
            scope().clock_id(),
        )
        .expect("foreign");
        assert!(TaskCommandCloseRecord::read_from(&mut bytes.as_slice(), foreign).is_err());
        let mut corrupt = bytes.clone();
        corrupt[8] ^= 1;
        assert!(TaskCommandCloseRecord::read_from(&mut corrupt.as_slice(), scope()).is_err());
        let mut outer = SealedArchive::decode(bytes.as_slice()).expect("outer");
        let body = String::from_utf8(outer.body.clone()).expect("JSON");
        outer.body = body.replacen('{', "{\"version\":1,", 1).into_bytes();
        outer.sha256 = Sha256::digest(&outer.body).to_vec();
        assert!(
            TaskCommandCloseRecord::read_from(&mut outer.encode_to_vec().as_slice(), scope())
                .is_err()
        );
        assert!(
            TaskCommandCloseRecord::read_from(&mut vec![0; MAX_BYTES + 1].as_slice(), scope())
                .is_err()
        );
    }
    #[cfg(unix)]
    #[test]
    fn command_close_publication_preserves_original_collision() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "kinetra-command-close-{}-{nonce}.pb",
            std::process::id()
        ));
        let closed = close(Some(end(TaskCommandIngressEndReason::Eof, 1)));
        closed.publish_new(&path).expect("save close reopen");
        let original = std::fs::read(&path).expect("original");
        assert!(closed.publish_new(&path).is_err());
        assert_eq!(std::fs::read(&path).expect("retained"), original);
        std::fs::remove_file(path).expect("owned fixture cleanup");
    }
}
