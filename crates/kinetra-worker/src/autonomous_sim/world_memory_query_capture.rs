//! Current repository and source recapture on the ordinary worker; delivery views do no IO.
use super::{
    LookupError, check_deadline, current_file, private_directory, task_source::CapturedSource,
};
use kinetra_core::{
    MemoryQuery, MemoryRecord, MemorySnapshot, MemorySource, MemorySourceReference,
    MemorySourceStatus,
};
use std::{cell::RefCell, os::unix::fs::MetadataExt, path::Path, sync::Arc, time::Instant};
struct Proof {
    reference: MemorySourceReference,
    capture: Option<Arc<CapturedSource>>,
    status: MemorySourceStatus,
}
pub(in crate::autonomous_sim) struct CapturedMemory {
    pub(in crate::autonomous_sim) snapshot: MemorySnapshot,
    proofs: Vec<Proof>,
    original_snapshot_sha256: [u8; 32],
}
impl MemorySource for CapturedMemory {
    fn world_selection(
        &self,
        source: &MemorySourceReference,
        record: &MemoryRecord,
    ) -> Option<kinetra_core::WorldEntitySelection> {
        self.proofs
            .iter()
            .find(|p| p.reference == *source && p.status == MemorySourceStatus::Verified)
            .and_then(|p| p.capture.as_ref())
            .and_then(|captured| captured.world_selection(source, record))
    }
    fn inspect(&self, source: &MemorySourceReference, record: &MemoryRecord) -> MemorySourceStatus {
        inspect_record(&self.proofs, source, record)
    }
}
pub(super) struct QueryCache {
    entries: Vec<(MemorySourceReference, Arc<CapturedSource>)>,
}
impl QueryCache {
    pub(super) fn prewarm(&mut self, hint: &super::PreparedTaskProgress) {
        let reference = hint.reference();
        if self.entries.iter().any(|(r, _)| *r == reference) {
            return;
        }
        if self.entries.len() == kinetra_platform::process::MEMORY_IO_SOURCE_SLOTS {
            self.entries.remove(0);
        }
        self.entries.push((reference, hint.capture()));
    }

    /// Startup preparation has no query, lease, result snapshot or store writer.
    /// Every actual query still reopens its current archive and all selected sources.
    pub(super) fn prepare(
        &mut self,
        directory: &Path,
        scope: kinetra_core::MemoryScope,
        stop: &std::sync::atomic::AtomicBool,
    ) -> Result<(), LookupError> {
        let meta = private_directory(directory)?;
        let bytes = current_file(
            directory,
            "memory.archive",
            kinetra_protocol::MAX_MEMORY_ARCHIVE_BYTES,
            meta.uid(),
            None,
        )?;
        let archive = super::setup::build(
            "preparation archive",
            kinetra_protocol::MemoryArchive::decode(&bytes),
        )
        .map_err(LookupError::Decode)?;
        if archive.snapshot().scope() != scope {
            return Err(LookupError::Association);
        }
        let mut references = Vec::with_capacity(kinetra_platform::process::MEMORY_IO_SLOTS);
        for source in archive
            .snapshot()
            .records()
            .iter()
            .flat_map(MemoryRecord::sources)
        {
            if !references.contains(source) {
                references.push(*source);
                if references.len() == kinetra_platform::process::MEMORY_IO_SLOTS {
                    break;
                }
            }
        }
        for source in references {
            if stop.load(std::sync::atomic::Ordering::Acquire) {
                break;
            }
            if self.entries.iter().any(|(existing, _)| *existing == source) {
                continue;
            }
            if let Ok(captured) = CapturedSource::capture(directory, scope, &source, None) {
                if self.entries.len() == kinetra_platform::process::MEMORY_IO_SOURCE_SLOTS {
                    self.entries.remove(0);
                }
                self.entries.push((source, Arc::new(captured)));
            }
        }
        Ok(())
    }
    pub(super) fn new() -> Self {
        Self {
            entries: Vec::with_capacity(kinetra_platform::process::MEMORY_IO_SOURCE_SLOTS),
        }
    }
}
struct Recapture<'a> {
    directory: &'a Path,
    scope: kinetra_core::MemoryScope,
    deadline: Instant,
    proofs: RefCell<Vec<Proof>>,
    selected: Option<&'a [MemoryRecord]>,
    cache: RefCell<&'a mut QueryCache>,
}
impl MemorySource for Recapture<'_> {
    fn inspect(&self, source: &MemorySourceReference, record: &MemoryRecord) -> MemorySourceStatus {
        if self
            .selected
            .is_some_and(|records| !records.contains(record))
        {
            return MemorySourceStatus::Unchecked;
        }
        if paired_task_sources(record) {
            for reference in record.sources() {
                self.ensure(reference);
            }
        } else {
            self.ensure(source);
        }
        inspect_record(&self.proofs.borrow(), source, record)
    }
}
impl Recapture<'_> {
    fn ensure(&self, source: &MemorySourceReference) {
        let mut proofs = self.proofs.borrow_mut();
        if proofs.iter().any(|p| p.reference == *source) {
            return;
        }
        if check_deadline(Some(self.deadline)).is_err() {
            return;
        }
        let mut cache = self.cache.borrow_mut();
        let (captured, status) = if let Some((_, pinned)) = cache
            .entries
            .iter()
            .find(|(reference, _)| reference == source)
        {
            match pinned.recheck(self.directory, source, self.deadline) {
                Ok(()) => (Some(Arc::clone(pinned)), MemorySourceStatus::Verified),
                Err(error) => (None, failure_status(&error)),
            }
        } else if cache.entries.len() == kinetra_platform::process::MEMORY_IO_SOURCE_SLOTS {
            (None, MemorySourceStatus::Unchecked)
        } else {
            // Independent ordinary preparation may finish after this request expires.
            // That credit stays occupied until completion; a late query is never delivered.
            // At most one cold source is prepared before the next deadline check.
            match CapturedSource::capture(self.directory, self.scope, source, None) {
                Ok(captured) => {
                    let status = MemorySourceStatus::Verified;
                    let pinned = Arc::new(captured);
                    cache.entries.push((*source, Arc::clone(&pinned)));
                    (Some(pinned), status)
                }
                Err(error) => (None, failure_status(&error)),
            }
        };
        let saved_status = if captured.is_some() {
            MemorySourceStatus::Verified
        } else {
            status
        };
        proofs.push(Proof {
            reference: *source,
            capture: captured,
            status: saved_status,
        });
    }
}

fn failure_status(error: &LookupError) -> MemorySourceStatus {
    match error {
        LookupError::Missing => MemorySourceStatus::Missing,
        LookupError::Io(_) | LookupError::Expired => MemorySourceStatus::Unchecked,
        LookupError::Unsafe
        | LookupError::Association
        | LookupError::TooLarge
        | LookupError::Decode(_) => MemorySourceStatus::Corrupt,
    }
}
/// Strict current whole archive before and after source replay; never opens a writer lock.
pub(super) fn read(
    directory: &Path,
    query: &MemoryQuery,
    deadline: Instant,
    cache: &mut QueryCache,
) -> Result<CapturedMemory, LookupError> {
    read_with_recheck(directory, query, deadline, cache, || {})
}
fn read_with_recheck(
    directory: &Path,
    query: &MemoryQuery,
    deadline: Instant,
    cache: &mut QueryCache,
    after_scan: impl FnOnce(),
) -> Result<CapturedMemory, LookupError> {
    read_selected(directory, query, deadline, cache, None, after_scan)
}
pub(super) fn read_context(
    directory: &Path,
    query: &MemoryQuery,
    deadline: Instant,
    cache: &mut QueryCache,
    expected: &[MemoryRecord],
) -> Result<CapturedMemory, LookupError> {
    read_selected(directory, query, deadline, cache, Some(expected), || {})
}
fn read_selected(
    directory: &Path,
    query: &MemoryQuery,
    deadline: Instant,
    cache: &mut QueryCache,
    selected: Option<&[MemoryRecord]>,
    after_scan: impl FnOnce(),
) -> Result<CapturedMemory, LookupError> {
    check_deadline(Some(deadline))?;
    let before = private_directory(directory)?;
    let bytes = current_file(
        directory,
        "memory.archive",
        kinetra_protocol::MAX_MEMORY_ARCHIVE_BYTES,
        before.uid(),
        Some(deadline),
    )?;
    let archive = super::setup::build(
        "current complete Memory snapshot",
        kinetra_protocol::MemoryArchive::decode(&bytes),
    )
    .map_err(LookupError::Decode)?;
    if archive.snapshot().scope() != query.scope() {
        return Err(LookupError::Association);
    }
    let recapture = Recapture {
        directory,
        selected,
        scope: query.scope(),
        deadline,
        cache: RefCell::new(cache),
        proofs: RefCell::new(Vec::with_capacity(
            kinetra_platform::process::MEMORY_IO_SOURCE_SLOTS,
        )),
    };
    // Runtime candidate selection may do IO here only on this ordinary thread.
    // Agent finish later receives the immutable non-IO CapturedMemory implementation.
    super::setup::build(
        "bounded current Memory candidate scan",
        kinetra_runtime::MemoryIndex::from_snapshot(archive.snapshot()).query(query, &recapture),
    )
    .map_err(LookupError::Decode)?;
    check_deadline(Some(deadline))?;
    let mut proofs = recapture.proofs.into_inner();
    after_scan();
    for proof in &mut proofs {
        if let Some(captured) = &proof.capture {
            if let Err(error) = captured.recheck(directory, &proof.reference, deadline) {
                check_deadline(Some(deadline))?;
                proof.status = failure_status(&error);
            }
        }
    }
    let current = current_file(
        directory,
        "memory.archive",
        kinetra_protocol::MAX_MEMORY_ARCHIVE_BYTES,
        before.uid(),
        Some(deadline),
    )?;
    if current != bytes {
        return Err(LookupError::Association);
    }
    let after = private_directory(directory)?;
    if before.dev() != after.dev() || before.ino() != after.ino() || before.uid() != after.uid() {
        return Err(LookupError::Unsafe);
    }
    let original_snapshot_sha256 = super::digest(&bytes)?;
    check_deadline(Some(deadline))?;
    Ok(CapturedMemory {
        snapshot: archive.snapshot().clone(),
        proofs,
        original_snapshot_sha256,
    })
}

#[cfg(test)]
#[path = "world_memory_query_capture_tests.rs"]
mod tests;

fn paired_task_sources(record: &MemoryRecord) -> bool {
    record.sources().len() == 2
        && record
            .tags()
            .iter()
            .any(|tag| matches!(tag.as_ref(), "task-progress-v1" | "knowledge-v1"))
        && record
            .sources()
            .iter()
            .all(|s| s.kind() == kinetra_core::MemorySourceKind::Task)
}
fn inspect_record(
    proofs: &[Proof],
    source: &MemorySourceReference,
    record: &MemoryRecord,
) -> MemorySourceStatus {
    if !paired_task_sources(record) {
        return proofs.iter().find(|p| p.reference == *source).map_or(
            MemorySourceStatus::Unchecked,
            |p| {
                if p.status != MemorySourceStatus::Verified {
                    return p.status;
                }
                p.capture
                    .as_ref()
                    .map_or(p.status, |c| c.inspect(source, record))
            },
        );
    }
    if !record.sources().contains(source) {
        return MemorySourceStatus::Corrupt;
    }
    let mut captures = Vec::with_capacity(2);
    let mut status = MemorySourceStatus::Verified;
    for reference in record.sources() {
        let proof = proofs.iter().find(|p| p.reference == *reference);
        let next = proof.map_or(MemorySourceStatus::Unchecked, |p| p.status);
        if next == MemorySourceStatus::Corrupt
            || (status != MemorySourceStatus::Corrupt && next == MemorySourceStatus::Missing)
            || (status == MemorySourceStatus::Verified && next == MemorySourceStatus::Unchecked)
        {
            status = next;
        }
        if let Some(c) = proof.and_then(|p| p.capture.as_ref()) {
            captures.push(c);
        }
    }
    if status != MemorySourceStatus::Verified {
        return status;
    }
    match captures.as_slice() {
        [first, current] => first.inspect_progress_pair(current, source, record),
        _ => MemorySourceStatus::Unchecked,
    }
}

#[cfg(test)]
#[path = "task_progress_query_tests.rs"]
mod progress_tests;

#[path = "world_memory_evidence_access.rs"]
mod evidence_access;
pub(in crate::autonomous_sim) use evidence_access::{MemoryEvidenceAccess, MemoryEvidenceReader};
