//! Blocking bounded archive publication in an operator-owned directory, outside control.
#[path = "memory_recording_path.rs"]
mod path;
#[path = "memory_io.rs"]
mod service;
use self::path::{Directory, OwnedFile};
use kinetra_core::{MemoryRevision, MemoryScope, MemorySnapshot};
use kinetra_protocol::{MAX_MEMORY_ARCHIVE_BYTES, MemoryArchive, MemoryArchiveError};
pub use service::*;
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fmt, fs,
    io::{self, Read, Write},
    path::Path,
};

const ARCHIVE: &str = "memory.archive";
const LOCK: &str = ".memory.writer.lock";

/// A completely published snapshot, including file and directory synchronization.
/// This is storage evidence only, not source verification or execution authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryStoreCommit {
    generation: MemoryRevision,
    sha256: [u8; 32],
}
impl MemoryStoreCommit {
    /// Returns the original published generation.
    #[must_use]
    pub const fn generation(self) -> MemoryRevision {
        self.generation
    }
    /// Returns SHA-256 of the entire published archive; integrity, not authentication.
    #[must_use]
    pub const fn sha256(self) -> [u8; 32] {
        self.sha256
    }
}

/// Non-cloneable, single cooperating writer for one bounded archive.
///
/// All methods and Drop perform blocking filesystem work: use only on an ordinary
/// non-control worker, never on an async executor or actuator path. The caller
/// selects an existing absolute canonical directory with owner-only permissions.
/// Its owner and ancestors must not be concurrently renamed or modified by another
/// same-user process. Checks reject detected links/substitution; std-only pathname
/// IO is not a sandbox against a malicious same-user filesystem attacker.
///
/// Exclusive creation of a persistent lock refuses a second writer. A crash leaves
/// that lock behind and reopening fails closed: an operator must confirm the old
/// writer has exited before explicitly removing it. This API never steals locks.
/// Readers can open the published file independently; rename exposes whole versions.
/// Exactly one fixed pending-file slot is used. A crash orphan refuses publication
/// until an operator inspects/removes it; retries never accumulate temporary files.
#[derive(Debug)]
pub struct MemoryArchiveStore {
    directory: Directory,
    lock: OwnedFile,
    scope: MemoryScope,
    published: Option<MemoryStoreCommit>,
    poisoned: bool,
}
impl MemoryArchiveStore {
    /// Creates an explicitly new repository and durably publishes its first snapshot.
    /// No directory or default user warehouse is implicitly created.
    /// # Errors
    /// Refuses existing archives/locks, unsafe paths, invalid encoding or IO.
    /// A post-rename synchronization error is `DurabilityUnknown`, never Uncommitted.
    pub fn create(directory: &Path, initial: &MemorySnapshot) -> Result<Self, MemoryStoreError> {
        Self::create_guarded(directory, initial, |_| Ok(()))
    }
    fn create_guarded(
        directory: &Path,
        initial: &MemorySnapshot,
        step: impl FnMut(Stage) -> io::Result<()>,
    ) -> Result<Self, MemoryStoreError> {
        let mut store = Self::acquire(directory, initial.scope())?;
        if store
            .directory
            .check_file(&store.directory.path.join(ARCHIVE))?
            .is_some()
        {
            return Err(MemoryStoreError::Exists);
        }
        store.publish_inner(initial, step)?;
        Ok(store)
    }
    /// Opens, validates and synchronizes an existing archive with the operator-bound scope.
    /// # Errors
    /// Missing, corrupted, unsupported, foreign or unsafe files stay errors; none
    /// become an empty repository. Does not prove source facts or latest generation.
    pub fn open(directory: &Path, scope: MemoryScope) -> Result<Self, MemoryStoreError> {
        let mut store = Self::acquire(directory, scope)?;
        let (_, commit) = store.read_current()?;
        store
            .directory
            .open(&store.directory.path.join(ARCHIVE))?
            .sync_all()
            .map_err(MemoryStoreError::Io)?;
        store.directory.sync().map_err(MemoryStoreError::Io)?;
        if store.read_current()?.1 != commit {
            return Err(MemoryStoreError::Changed);
        }
        store.published = Some(commit);
        Ok(store)
    }
    fn acquire(directory: &Path, scope: MemoryScope) -> Result<Self, MemoryStoreError> {
        let directory = Directory::new(directory)?;
        let lock = OwnedFile::new(&directory, directory.path.join(LOCK)).map_err(|e| match e {
            MemoryStoreError::Exists => MemoryStoreError::Locked,
            other => other,
        })?;
        lock.file.sync_all().map_err(MemoryStoreError::Io)?;
        directory.sync().map_err(MemoryStoreError::Io)?;
        Ok(Self {
            directory,
            lock,
            scope,
            published: None,
            poisoned: false,
        })
    }
    /// Reads the current complete historical snapshot without changing clocks or bytes.
    /// # Errors
    /// Rejects changed content/generation, lost lock, unsafe path, corruption or IO.
    /// A poisoned post-rename state must be explicitly reopened after dropping this writer.
    pub fn load(&self) -> Result<MemorySnapshot, MemoryStoreError> {
        self.check()?;
        let (snapshot, commit) = self.read_current()?;
        if Some(commit) != self.published {
            return Err(MemoryStoreError::Changed);
        }
        Ok(snapshot)
    }
    /// Returns the last completely synchronized publication, or none before creation.
    #[must_use]
    pub const fn committed(&self) -> Option<MemoryStoreCommit> {
        self.published
    }
    /// Publishes a newer snapshot with compare-and-set against the original generation.
    ///
    /// Encode, private temporary write and file sync precede atomic rename; directory
    /// sync follows it. Pre-rename failures leave old archive bytes intact. After
    /// rename, sync failure returns `DurabilityUnknown` and poisons this writer, since
    /// pretending to roll back or claiming the old version survived would be false.
    /// # Errors
    /// Refuses scope/revision conflicts, changed files, lost lock, encoding and IO.
    /// Correctness of memory edits/source projections remains the inward caller's job.
    pub fn publish(
        &mut self,
        expected: MemoryRevision,
        next: &MemorySnapshot,
    ) -> Result<MemoryStoreCommit, MemoryStoreError> {
        self.publish_guarded(expected, next, |_| Ok(()))
    }
    fn publish_guarded(
        &mut self,
        expected: MemoryRevision,
        next: &MemorySnapshot,
        step: impl FnMut(Stage) -> io::Result<()>,
    ) -> Result<MemoryStoreCommit, MemoryStoreError> {
        self.check()?;
        if self.published.map(MemoryStoreCommit::generation) != Some(expected)
            || next.generation() <= expected
        {
            return Err(MemoryStoreError::RevisionConflict);
        }
        self.publish_inner(next, step)
    }
    fn check(&self) -> Result<(), MemoryStoreError> {
        if self.poisoned {
            return Err(MemoryStoreError::DurabilityUnknown);
        }
        self.lock.check(&self.directory)
    }
    fn read_current(&self) -> Result<(MemorySnapshot, MemoryStoreCommit), MemoryStoreError> {
        let mut file = self.directory.open(&self.directory.path.join(ARCHIVE))?;
        let mut bytes = Vec::new();
        (&mut file)
            .take((MAX_MEMORY_ARCHIVE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(MemoryStoreError::Io)?;
        let archive = MemoryArchive::decode(&bytes).map_err(MemoryStoreError::Archive)?;
        if archive.snapshot().scope() != self.scope {
            return Err(MemoryStoreError::Scope);
        }
        let commit = MemoryStoreCommit {
            generation: archive.snapshot().generation(),
            sha256: Sha256::digest(&bytes).into(),
        };
        Ok((archive.snapshot().clone(), commit))
    }
    fn verify_current(&self) -> Result<(), MemoryStoreError> {
        self.check()?;
        if let Some(expected) = self.published {
            if self.read_current()?.1 != expected {
                return Err(MemoryStoreError::Changed);
            }
        } else if self
            .directory
            .check_file(&self.directory.path.join(ARCHIVE))?
            .is_some()
        {
            return Err(MemoryStoreError::Exists);
        }
        Ok(())
    }
    fn publish_inner(
        &mut self,
        snapshot: &MemorySnapshot,
        mut step: impl FnMut(Stage) -> io::Result<()>,
    ) -> Result<MemoryStoreCommit, MemoryStoreError> {
        self.verify_current()?;
        if snapshot.scope() != self.scope {
            return Err(MemoryStoreError::Scope);
        }
        let bytes = MemoryArchive::new(snapshot.clone())
            .encode()
            .map_err(MemoryStoreError::Archive)?;
        let mut pending =
            OwnedFile::new(&self.directory, self.directory.path.join(".memory.pending"))?;
        pending
            .file
            .write_all(&bytes)
            .map_err(MemoryStoreError::Io)?;
        step(Stage::BeforeFileSync).map_err(MemoryStoreError::Io)?;
        pending.file.sync_all().map_err(MemoryStoreError::Io)?;
        step(Stage::BeforeRename).map_err(MemoryStoreError::Io)?;
        self.verify_current()?;
        pending.check(&self.directory)?;
        fs::rename(pending.path(), self.directory.path.join(ARCHIVE))
            .map_err(MemoryStoreError::Io)?;
        if step(Stage::AfterRename)
            .and_then(|()| self.directory.sync())
            .is_err()
        {
            self.poisoned = true;
            return Err(MemoryStoreError::DurabilityUnknown);
        }
        let commit = MemoryStoreCommit {
            generation: snapshot.generation(),
            sha256: Sha256::digest(&bytes).into(),
        };
        self.published = Some(commit);
        Ok(commit)
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    BeforeFileSync,
    BeforeRename,
    AfterRename,
}

/// Explicit repository failure; failed reads never imply healthy empty memory.
#[derive(Debug)]
pub enum MemoryStoreError {
    /// Directory, file, link, permissions or identity violates the private-path contract.
    UnsafePath,
    /// A cooperating writer or unrecovered crash lock already exists.
    Locked,
    /// Explicit creation would overwrite an existing repository or temporary file.
    Exists,
    /// Opening requires an archive that does not exist.
    Missing,
    /// Archive has a different trusted user/robot scope.
    Scope,
    /// Expected generation differs or publication does not advance it.
    RevisionConflict,
    /// Previously read archive was replaced or changed outside this writer.
    Changed,
    /// Rename occurred but durability could not be confirmed; writer is poisoned.
    DurabilityUnknown,
    /// Closed bounded archive validation or encoding failed.
    Archive(MemoryArchiveError),
    /// Blocking filesystem IO failed before publication.
    Io(io::Error),
}
impl fmt::Display for MemoryStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "memory store rejected: {self:?}")
    }
}
impl Error for MemoryStoreError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Archive(e) => Some(e),
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "memory_recording_tests.rs"]
mod tests;
