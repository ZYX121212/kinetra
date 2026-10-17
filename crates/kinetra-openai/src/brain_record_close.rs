//! Independent original producer extent; not full model semantics or authentication.
use crate::{BrainRecord, BrainRecordError, BrainRecordKind, MAX_MODEL_ATTEMPTS};
use serde::{Deserialize, Serialize};

pub(super) const MAX_RECORDS: usize = 1 + 6 * MAX_MODEL_ATTEMPTS;
/// Original caller's end classification, not a claim of physical task completion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BrainJournalEnd {
    /// The caller reports normal return; worker cleanup is verified separately.
    CallerReturned,
    /// The caller or worker failed; no successful task outcome is implied.
    CallerFailed,
    /// The caller observed interruption; pending provider/feedback remains unknown.
    Interrupted,
}
/// Last original producer stage; pending outcomes are never converted to success.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrainJournalTail {
    /// No outstanding original provider or tool result.
    Ready,
    /// Request retained, provider outcome absent.
    PendingProvider,
    /// Response retained, local decision absent.
    PendingDecision,
    /// Accepted tool proposal, feedback absent.
    PendingTool,
    /// Original action binding retained, feedback absent.
    PendingBoundTool,
    /// Original feedback retained, its local decision absent.
    PendingFeedback,
    /// Local model or feedback decision rejected the original object.
    Rejected,
    /// Original provider failure category retained.
    ProviderFailed,
    /// Original cancellation/expiry stopped provider entry.
    Aborted,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    kind: BrainRecordKind,
    attempt: u16,
    at_nanos: u64,
    digest: String,
    accepted: Option<bool>,
    tool: bool,
}
impl Entry {
    pub(super) fn from_frame(
        frame: &crate::brain_record_store::Frame,
    ) -> Result<Self, BrainRecordError> {
        let bytes = crate::brain_record_store::encode(frame)?;
        let text = std::str::from_utf8(&bytes).map_err(|_| BrainRecordError::Noncanonical)?;
        Ok(Self {
            kind: frame.kind,
            attempt: frame.attempt,
            at_nanos: frame.at_nanos,
            digest: kinetra_protocol::learning_content_digest(text),
            accepted: frame.payload["accepted"].as_bool(),
            tool: frame.kind == BrainRecordKind::Decision && frame.payload["call_id"].is_string(),
        })
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    producer_closed: bool,
    end: BrainJournalEnd,
    attempts: u16,
    records: Vec<Entry>,
}
pub(super) fn members(
    close: &BrainRecord,
) -> Result<Vec<(BrainRecordKind, u16)>, BrainRecordError> {
    if close.kind() != BrainRecordKind::Close
        || close.payload()["records"]
            .as_array()
            .is_none_or(|a| a.is_empty() || a.len() > MAX_RECORDS)
    {
        return Err(BrainRecordError::Capacity);
    }
    let manifest: Manifest =
        serde_json::from_value(close.payload().clone()).map_err(BrainRecordError::Json)?;
    check_entries(&manifest.records, manifest.attempts)?;
    Ok(manifest
        .records
        .into_iter()
        .map(|entry| (entry.kind, entry.attempt))
        .collect())
}
/// Independently verified exact finite producer extent, including failed/pending tail.
/// Does not verify model-message semantics, original state authority, provider
/// authenticity, private reasoning, task success or device execution permission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrainJournalClose {
    attempts: u16,
    records: u16,
    end: BrainJournalEnd,
    tail: BrainJournalTail,
}
impl BrainJournalClose {
    /// Checks a separately selected original close against all ordered original objects.
    /// A valid close with a pending tail proves producer end, not a settled outcome.
    /// # Errors
    /// Rejects missing/extra/reordered/substituted objects, scope/time changes,
    /// malformed original stages, false closure or missing attempt counts.
    pub fn verify(close: &BrainRecord, records: &[BrainRecord]) -> Result<Self, BrainRecordError> {
        if close.kind() != BrainRecordKind::Close
            || close.checked_nanos().is_some()
            || records.is_empty()
            || records.len() > MAX_RECORDS
            || close.payload()["records"]
                .as_array()
                .is_none_or(|r| r.len() != records.len())
        {
            return Err(BrainRecordError::Binding);
        }
        let manifest: Manifest =
            serde_json::from_value(close.payload().clone()).map_err(BrainRecordError::Json)?;
        if !manifest.producer_closed
            || manifest.attempts as usize > MAX_MODEL_ATTEMPTS
            || close.attempt() != manifest.attempts.saturating_sub(1)
            || crate::brain_record_store::payload(&manifest, crate::MAX_BRAIN_RECORD_BYTES)?
                != *close.payload()
        {
            return Err(BrainRecordError::Binding);
        }
        for (record, entry) in records.iter().zip(&manifest.records) {
            if record.0.task != close.0.task
                || record.0.session != close.0.session
                || record.0.clock != close.0.clock
                || Entry::from_frame(&record.0)? != *entry
                || record.recorded_nanos() > close.recorded_nanos()
            {
                return Err(BrainRecordError::Binding);
            }
        }
        let tail = check_entries(&manifest.records, manifest.attempts)?;
        Ok(Self {
            attempts: manifest.attempts,
            records: u16::try_from(records.len()).map_err(|_| BrainRecordError::Capacity)?,
            end: manifest.end,
            tail,
        })
    }
    /// Exact count of original provider admissions, not successful provider responses.
    #[must_use]
    pub const fn attempts(self) -> u16 {
        self.attempts
    }
    /// Exact count of original objects, including root and excluding close itself.
    #[must_use]
    pub const fn records(self) -> u16 {
        self.records
    }
    /// Original caller's declared reason; never a physical result.
    #[must_use]
    pub const fn end(self) -> BrainJournalEnd {
        self.end
    }
    /// Original pending/failure status retained at producer end.
    #[must_use]
    pub const fn tail(self) -> BrainJournalTail {
        self.tail
    }
}
pub(super) fn check_entries(
    entries: &[Entry],
    attempts: u16,
) -> Result<BrainJournalTail, BrainRecordError> {
    use BrainJournalTail as T;
    if entries.is_empty()
        || entries.len() > MAX_RECORDS
        || attempts as usize > MAX_MODEL_ATTEMPTS
        || entries[0].kind != BrainRecordKind::Root
        || entries[0].attempt != 0
    {
        return Err(BrainRecordError::Binding);
    }
    let mut count = 0_u16;
    let mut at = entries[0].at_nanos;
    let mut tail = T::Ready;
    for e in &entries[1..] {
        if e.at_nanos < at {
            return Err(BrainRecordError::Binding);
        }
        at = e.at_nanos;
        if e.kind == BrainRecordKind::Request {
            if tail != T::Ready || e.attempt != count || count as usize >= MAX_MODEL_ATTEMPTS {
                return Err(BrainRecordError::Binding);
            }
            count += 1;
            tail = T::PendingProvider;
            continue;
        }
        if count == 0 || e.attempt != count - 1 {
            return Err(BrainRecordError::Binding);
        }
        tail = match (tail, e.kind) {
            (T::PendingProvider, BrainRecordKind::Response) => T::PendingDecision,
            (T::PendingProvider, BrainRecordKind::ProviderFailure) => T::ProviderFailed,
            (T::PendingProvider, BrainRecordKind::InvocationAborted) => T::Aborted,
            (T::PendingDecision, BrainRecordKind::Decision) => decision(e, true)?,
            (T::PendingTool, BrainRecordKind::ActionBinding) => T::PendingBoundTool,
            (T::PendingTool | T::PendingBoundTool, BrainRecordKind::ToolResult) => {
                T::PendingFeedback
            }
            (T::PendingFeedback, BrainRecordKind::ToolResultDecision) => decision(e, false)?,
            _ => return Err(BrainRecordError::Binding),
        };
    }
    if count != attempts {
        return Err(BrainRecordError::Binding);
    }
    Ok(tail)
}
fn decision(e: &Entry, model: bool) -> Result<BrainJournalTail, BrainRecordError> {
    match e.accepted {
        Some(false) => Ok(BrainJournalTail::Rejected),
        Some(true) if model && e.tool => Ok(BrainJournalTail::PendingTool),
        Some(true) => Ok(BrainJournalTail::Ready),
        None => Err(BrainRecordError::Binding),
    }
}
