//! Bounded original accepted-transition storage; byte integrity is not task proof.
use crate::{TaskOriginArchive, TaskOriginError, episode_wire as dto};
use prost::Message;
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fmt,
    io::{self, Read, Write},
};

/// Independent accepted-transition archive version; not a live protocol revision.
pub const TASK_TRANSITION_ARCHIVE_VERSION: u32 = 1;
/// Absolute original transition ceiling, matching validated task budgets.
pub const MAX_TASK_TRANSITION_RECORDS: usize = 403;
/// One original canonical codec record may not silently truncate beyond this bound.
pub const MAX_TASK_TRANSITION_RECORD_BYTES: usize = 4096;
/// Complete envelope bound, checked before Protobuf decoding or file allocation.
pub const MAX_TASK_TRANSITION_ARCHIVE_BYTES: usize = 2 * 1024 * 1024;

/// Original origin and exact codec payloads, not independently accepted task records.
///
/// This preserves bytes/counts and checks the original origin. A trusted codec must
/// still validate each complete record and compare independently reconstructed
/// records to these payloads; callers authenticate the producer and bind original
/// runtime/generation/configuration separately. No physical result, model/context
/// log, full ingress journal completeness or restored permission is inferred.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskTransitionArchive {
    origin: TaskOriginArchive,
    records: Vec<Vec<u8>>,
    produced: usize,
}
impl TaskTransitionArchive {
    /// Holds complete original codec payloads and actual producer count outside control.
    /// # Errors
    /// Rejects loss, count mismatch, over-budget counts, empty/oversized payloads.
    /// Payload semantics remain untrusted until their independent codec/replay gate.
    pub fn new(
        origin: TaskOriginArchive,
        records: Vec<Vec<u8>>,
        produced: usize,
        loss: bool,
    ) -> Result<Self, TaskTransitionArchiveError> {
        let limits = origin.declaration().limits();
        let capacity = [
            limits.model_calls(),
            limits.motion_attempts(),
            limits.queries(),
            limits.recoveries(),
            limits.searches(),
            limits.candidates(),
            limits.trials(),
        ]
        .into_iter()
        .map(usize::from)
        .sum::<usize>()
            + 4 * usize::from(limits.motion_attempts())
            + 3;
        if produced > MAX_TASK_TRANSITION_RECORDS || records.len() > capacity || produced > capacity
        {
            return Err(TaskTransitionArchiveError::Bounds);
        }
        if loss || records.len() != produced {
            return Err(TaskTransitionArchiveError::Incomplete);
        }
        if records
            .iter()
            .any(|record| record.is_empty() || record.len() > MAX_TASK_TRANSITION_RECORD_BYTES)
        {
            return Err(TaskTransitionArchiveError::RecordBounds);
        }
        Ok(Self {
            origin,
            records,
            produced,
        })
    }
    /// Borrows complete original scope/home without refreshing their time or authority.
    #[must_use]
    pub const fn origin(&self) -> &TaskOriginArchive {
        &self.origin
    }
    /// Returns original actual producer count, not a derived terminal success flag.
    #[must_use]
    pub const fn produced_count(&self) -> usize {
        self.produced
    }
    /// Iterates exact untrusted codec bytes without constructing sealed receipts.
    pub fn records(&self) -> impl ExactSizeIterator<Item = &[u8]> {
        self.records.iter().map(Vec::as_slice)
    }
    /// Encodes a canonical bounded origin/record envelope with an integrity checksum.
    /// # Errors
    /// Retains original origin encoding failure or envelope size refusal.
    pub fn encode(&self) -> Result<Vec<u8>, TaskTransitionArchiveError> {
        let body = dto::TaskTransitionArchive {
            version: TASK_TRANSITION_ARCHIVE_VERSION,
            original_task_origin: self
                .origin
                .encode()
                .map_err(TaskTransitionArchiveError::Origin)?,
            produced_count: u32::try_from(self.produced)
                .map_err(|_| TaskTransitionArchiveError::Bounds)?,
            records: self.records.clone(),
        }
        .encode_to_vec();
        let bytes = dto::SealedArchive {
            sha256: Sha256::digest(&body).to_vec(),
            body,
        }
        .encode_to_vec();
        if bytes.len() > MAX_TASK_TRANSITION_ARCHIVE_BYTES {
            return Err(TaskTransitionArchiveError::Bounds);
        }
        Ok(bytes)
    }
    /// Reopens exact source bytes; does not interpret records or report task success.
    /// # Errors
    /// Rejects oversized, corrupt, duplicate/unknown/nonminimal fields, unsupported
    /// version, invalid original origin and impossible source counts/record sizes.
    pub fn decode(bytes: &[u8]) -> Result<Self, TaskTransitionArchiveError> {
        if bytes.len() > MAX_TASK_TRANSITION_ARCHIVE_BYTES {
            return Err(TaskTransitionArchiveError::Bounds);
        }
        let outer =
            dto::SealedArchive::decode(bytes).map_err(TaskTransitionArchiveError::Decode)?;
        if outer.encode_to_vec() != bytes {
            return Err(TaskTransitionArchiveError::Noncanonical);
        }
        if outer.sha256 != Sha256::digest(&outer.body).as_slice() {
            return Err(TaskTransitionArchiveError::Checksum);
        }
        let body = dto::TaskTransitionArchive::decode(outer.body.as_slice())
            .map_err(TaskTransitionArchiveError::Decode)?;
        if body.encode_to_vec() != outer.body {
            return Err(TaskTransitionArchiveError::Noncanonical);
        }
        if body.version != TASK_TRANSITION_ARCHIVE_VERSION {
            return Err(TaskTransitionArchiveError::Version(body.version));
        }
        Self::new(
            TaskOriginArchive::decode(&body.original_task_origin)
                .map_err(TaskTransitionArchiveError::Origin)?,
            body.records,
            body.produced_count as usize,
            false,
        )
    }
    /// Reads a finite envelope plus one sentinel byte; trailing bytes cannot disappear.
    /// # Errors
    /// Preserves original IO cause or original bounded archive refusal.
    pub fn read_from(reader: &mut impl Read) -> Result<Self, TaskTransitionArchiveError> {
        let mut bytes = Vec::new();
        reader
            .take((MAX_TASK_TRANSITION_ARCHIVE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|source| TaskTransitionArchiveError::Io {
                stage: "read",
                source,
            })?;
        Self::decode(&bytes)
    }
    /// Writes and flushes outside control; caller must separately synchronize storage.
    /// # Errors
    /// Preserves original codec/write/flush errors; partial output grants no permit.
    pub fn write_to(&self, writer: &mut impl Write) -> Result<(), TaskTransitionArchiveError> {
        writer
            .write_all(&self.encode()?)
            .map_err(|source| TaskTransitionArchiveError::Io {
                stage: "write",
                source,
            })?;
        writer
            .flush()
            .map_err(|source| TaskTransitionArchiveError::Io {
                stage: "flush",
                source,
            })
    }
    /// Exclusively creates a private file, syncs it/directory, closes and reopens it.
    ///
    /// Caller exclusively owns a trusted directory. Run outside control. Failure
    /// retains partial/original files, never overwrites or restores permission;
    /// the owner must stop new admission on recording failure. Successful OS sync
    /// operations do not promise universal power-loss durability or source authenticity.
    /// # Errors
    /// Returns original IO stage/cause, decoding failure or reopened byte mismatch.
    #[cfg(unix)]
    pub fn publish_new(&self, path: &std::path::Path) -> Result<(), TaskTransitionArchiveError> {
        use std::{
            fs::{File, OpenOptions},
            os::unix::fs::OpenOptionsExt,
        };
        let bytes = self.encode()?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .map_err(|source| TaskTransitionArchiveError::Io {
                stage: "create_new",
                source,
            })?;
        file.write_all(&bytes)
            .map_err(|source| TaskTransitionArchiveError::Io {
                stage: "write",
                source,
            })?;
        file.flush()
            .map_err(|source| TaskTransitionArchiveError::Io {
                stage: "flush",
                source,
            })?;
        file.sync_all()
            .map_err(|source| TaskTransitionArchiveError::Io {
                stage: "file_sync",
                source,
            })?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(std::path::Path::new("."));
        File::open(parent)
            .and_then(|f| f.sync_all())
            .map_err(|source| TaskTransitionArchiveError::Io {
                stage: "directory_sync",
                source,
            })?;
        drop(file);
        let mut reopened = File::open(path).map_err(|source| TaskTransitionArchiveError::Io {
            stage: "reopen",
            source,
        })?;
        if Self::read_from(&mut reopened)?.encode()? != bytes {
            return Err(TaskTransitionArchiveError::ReopenedMismatch);
        }
        Ok(())
    }
}
/// Typed structural/archive failure; never a physical outcome or authorization.
#[derive(Debug)]
pub enum TaskTransitionArchiveError {
    /// Envelope/count exceeds finite original task ceilings.
    Bounds,
    /// One payload is empty or oversized.
    RecordBounds,
    /// Actual producer count or loss cannot be hidden by a retained prefix.
    Incomplete,
    /// Canonical original nested origin refused.
    Origin(TaskOriginError),
    /// Original Protobuf decoding cause.
    Decode(prost::DecodeError),
    /// Unknown, duplicate or nonminimal envelope field.
    Noncanonical,
    /// Integrity digest did not match original body bytes.
    Checksum,
    /// Unsupported source archive version.
    Version(u32),
    /// Exclusive reopened source differed from original canonical bytes.
    ReopenedMismatch,
    /// Original outside-control filesystem error.
    Io {
        /// Operation which failed.
        stage: &'static str,
        /// Original cause.
        source: io::Error,
    },
}
impl fmt::Display for TaskTransitionArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "task transition archive rejected: {self:?}")
    }
}
impl Error for TaskTransitionArchiveError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Origin(e) => Some(e),
            Self::Decode(e) => Some(e),
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}
