//! Cold verification of paid research windows against independently selected full archives.
use crate::learning_research_feedback::{
    LearningResearchReadRefusal, learning_research_document_feedback,
    learning_research_document_refusal,
};
use crate::{BrainClosedHistory, BrainRecordError, BrainRecordKind, ResearchDocument};
use kinetra_core::{DanceTaskDeclaration, TaskBudgetContract};
use kinetra_protocol::LearningResearchRead;
use serde_json::Value;
use std::time::Duration;
/// Independently selected original query and complete source for one recorded read.
/// These are historical evidence inputs, never paths, refreshed observations or authority.
pub struct LearningResearchReadEvidence<'a> {
    /// Complete original Worker reservation, not reconstructed from model output.
    pub reservation: &'a str,
    /// Complete original pin. Required for available slices; optional for refusals.
    pub source_pin: Option<&'a str>,
    /// Complete independently reopened original text owner. Required for available slices.
    pub document: Option<&'a ResearchDocument>,
}
/// Counts exact normalized research outcomes. Reading is not relevance or learning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LearningResearchReadConsumption {
    reads: u16,
    available: u16,
}
impl LearningResearchReadConsumption {
    /// Paid read outcomes, including explicit source/expiry refusals.
    #[must_use]
    pub const fn reads(self) -> u16 {
        self.reads
    }
    /// Exact slices appearing in subsequent accepted normalized requests.
    #[must_use]
    pub const fn available_slices(self) -> u16 {
        self.available
    }
}
type Result<T> = std::result::Result<T, BrainRecordError>;
fn fail<T>() -> Result<T> {
    Err(BrainRecordError::Binding)
}
fn decode(raw: &str, limit: usize) -> Result<Value> {
    if raw.len() > limit {
        return Err(BrainRecordError::Capacity);
    }
    crate::json::decode(raw.as_bytes()).map_err(BrainRecordError::ModelBoundary)
}
pub(crate) fn pin(
    selection: &LearningResearchRead,
    original: &DanceTaskDeclaration,
    raw: &str,
    document: &ResearchDocument,
) -> Result<()> {
    if kinetra_protocol::learning_content_digest(raw) != selection.pin_sha256() {
        return fail();
    }
    let v = decode(raw, 4096)?;
    crate::learning_context_feedback::keys(
        &v,
        &[
            "version",
            "file",
            "metadata",
            "model_attempt",
            "candidate_index",
            "task_id",
            "session_id",
            "principal_id",
            "saved_at_unix_nanos",
            "source_authenticated",
            "execution_authority",
            "reference_activated",
            "selected_task_association_only",
        ],
    )
    .map_err(|_| BrainRecordError::Binding)?;
    let task = original.identity();
    if v["version"] != 1
        || v["model_attempt"] != selection.source_attempt()
        || v["candidate_index"] != selection.candidate_index()
        || v["file"]
            != format!(
                "research-{:02}-candidate-{}.utf8",
                selection.source_attempt(),
                selection.candidate_index()
            )
        || v["saved_at_unix_nanos"].as_u64().is_none()
        || v["metadata"]
            != serde_json::to_value(document.metadata()).map_err(BrainRecordError::Json)?
        || document.metadata().handle().as_str() != selection.handle()
    {
        return fail();
    }
    for (key, id) in [
        ("task_id", task.id().as_u128()),
        ("session_id", task.session().as_u128()),
        ("principal_id", task.principal().as_u128()),
    ] {
        if v[key] != format!("{id:032x}") {
            return fail();
        }
    }
    for key in [
        "source_authenticated",
        "execution_authority",
        "reference_activated",
    ] {
        if v[key] != false {
            return fail();
        }
    }
    if v["selected_task_association_only"] != true {
        return fail();
    }
    Ok(())
}
pub(crate) fn source_anchor(
    history: &BrainClosedHistory,
    selection: &LearningResearchRead,
    attempt: u16,
    metadata: Option<&Value>,
) -> Result<()> {
    let source = selection
        .source_attempt()
        .checked_sub(1)
        .ok_or(BrainRecordError::Binding)?;
    if source >= attempt {
        return fail();
    }
    let call = crate::learning_context_history::accepted_evidence_call(history, source)?
        .ok_or(BrainRecordError::Binding)?;
    if call.name != "search_references" {
        return fail();
    }
    let result = history
        .record(source, BrainRecordKind::ToolResult)
        .ok_or(BrainRecordError::Binding)?;
    let value = decode(
        result.payload()["original_result"]
            .as_str()
            .ok_or(BrainRecordError::Binding)?,
        crate::MAX_CONTEXT_BYTES,
    )?;
    let root = history.objects().first().ok_or(BrainRecordError::Binding)?;
    let review = crate::brain_record::profile::Mode::read(root)?
        == crate::brain_record::profile::Mode::LearningReferenceReview;
    let inspection = if review {
        &value["research_review"]
    } else {
        &value["rejected_source_inspection"]
    };
    if inspection["version"] != 1
        || inspection["reference_activated"] != false
        || inspection["execution_authority"] != false
    {
        return fail();
    }
    if review {
        if value["research_result_profile"] != "reference-relevance-review-v1"
            || value["reference_retained"] != false
            || value["reference_selection_required"] != true
            || value["semantic_relevance_verified"] != false
            || inspection["model_delivery_verified"] != false
            || inspection["model_understanding_verified"] != false
        {
            return fail();
        }
    } else if inspection["complete_documents_in_model"] != false {
        return fail();
    }
    let candidates = inspection["candidate_previews"]
        .as_array()
        .ok_or(BrainRecordError::Binding)?;
    if candidates.is_empty() || candidates.len() > 2 {
        return fail();
    }
    let matches = candidates
        .iter()
        .filter(|p| {
            p["archive"]["model_attempt"] == selection.source_attempt()
                && p["archive"]["candidate_index"] == selection.candidate_index()
                && p["archive"]["pin_sha256"] == selection.pin_sha256()
                && p["metadata"]["handle"] == selection.handle()
        })
        .collect::<Vec<_>>();
    if matches.len() != 1
        || matches[0]["metadata"]["query"] != call.arguments["query"]
        || metadata.is_some_and(|m| *m != matches[0]["metadata"])
    {
        return fail();
    }
    Ok(())
}
fn projected(
    history: &BrainClosedHistory,
    attempt: u16,
    selection: &LearningResearchRead,
    evidence: &LearningResearchReadEvidence<'_>,
    original: &DanceTaskDeclaration,
    text: &str,
) -> Result<String> {
    let value = decode(text, 16384)?;
    let elapsed = value["caller_observed_roundtrip_nanos"]
        .as_u64()
        .ok_or(BrainRecordError::Binding)?;
    let decision = history
        .record(attempt, BrainRecordKind::Decision)
        .ok_or(BrainRecordError::Binding)?;
    let result = history
        .record(attempt, BrainRecordKind::ToolResult)
        .ok_or(BrainRecordError::Binding)?;
    if elapsed
        > result
            .recorded_nanos()
            .checked_sub(decision.recorded_nanos())
            .ok_or(BrainRecordError::Binding)?
    {
        return fail();
    }
    let reserved = decode(evidence.reservation, 4096)?;
    if reserved["status"]["model_calls"] != u64::from(attempt) + 1 {
        return fail();
    }
    let expected = if value["available"] == true {
        let document = evidence.document.ok_or(BrainRecordError::Binding)?;
        pin(
            selection,
            original,
            evidence.source_pin.ok_or(BrainRecordError::Binding)?,
            document,
        )?;
        let metadata = serde_json::to_value(document.metadata()).map_err(BrainRecordError::Json)?;
        source_anchor(history, selection, attempt, Some(&metadata))?;
        learning_research_document_feedback(
            evidence.reservation,
            original,
            selection,
            document,
            Duration::from_nanos(elapsed),
        )
    } else {
        source_anchor(history, selection, attempt, None)?;
        let reason: LearningResearchReadRefusal =
            serde_json::from_value(value["refusal"].clone()).map_err(BrainRecordError::Json)?;
        learning_research_document_refusal(
            evidence.reservation,
            original,
            selection,
            reason,
            Duration::from_nanos(elapsed),
        )
    }
    .map_err(|_| BrainRecordError::Binding)?;
    if expected != text {
        return fail();
    }
    Ok(expected)
}
impl BrainClosedHistory {
    /// Verifies explicit v5 paid document outcomes and exact next accepted inputs.
    /// Full original Worker reservations and complete independently selected sources
    /// are required for available results. Every selection must have appeared in an
    /// earlier accepted original search result. Query ordinals increase across body,
    /// Context, Memory, Context evidence and external-document reads without refunds.
    /// This complements `verify_learning_evidence_results` for independent Context/
    /// Memory source checks; it does not authenticate the Worker/HTTP producer, prove
    /// complete document consumption, semantic relevance, execution or learning.
    /// # Errors
    /// Rejects old roots, missing/extra sources, changed scope/pins/text/selections,
    /// unavailable bytes claimed as available, forged feedback and missing next acceptance.
    pub fn verify_learning_research_document_results(
        &self,
        original: &DanceTaskDeclaration,
        reads: &[LearningResearchReadEvidence<'_>],
    ) -> Result<LearningResearchReadConsumption> {
        let root = self.objects().first().ok_or(BrainRecordError::Binding)?;
        if !matches!(
            crate::brain_record::profile::Mode::read(root)?,
            crate::brain_record::profile::Mode::LearningResearch
                | crate::brain_record::profile::Mode::LearningReference
                | crate::brain_record::profile::Mode::LearningReferenceReview
        ) || reads.len() > crate::MAX_MODEL_ATTEMPTS
        {
            return fail();
        }
        self.verify()?;
        let mut used = 0;
        let mut available = 0;
        let mut prior = 0;
        for attempt in 0..self.closure().attempts() {
            let Some(call) =
                crate::learning_context_history::accepted_evidence_call(self, attempt)?
            else {
                continue;
            };
            let Some(result) = self.record(attempt, BrainRecordKind::ToolResult) else {
                if call.name == "read_research_document" {
                    return fail();
                }
                continue;
            };
            let text = result.payload()["original_result"]
                .as_str()
                .ok_or(BrainRecordError::Binding)?;
            let value = decode(text, crate::MAX_CONTEXT_BYTES)?;
            if let Some(query) = query(&call.name, &value, original)? {
                if query <= prior || query > u64::from(original.limits().queries()) {
                    return fail();
                }
                prior = query;
            }
            if call.name != "read_research_document" {
                continue;
            }
            let selection: LearningResearchRead =
                serde_json::from_value(call.arguments.clone()).map_err(BrainRecordError::Json)?;
            let evidence = reads.get(used).ok_or(BrainRecordError::Binding)?;
            let exact = projected(self, attempt, &selection, evidence, original, text)?;
            crate::learning_memory_history::require_next(self, attempt, &call, &exact)?;
            used += 1;
            available += u16::from(value["available"] == true);
        }
        if used != reads.len() {
            return fail();
        }
        Ok(LearningResearchReadConsumption {
            reads: u16::try_from(used).map_err(|_| BrainRecordError::Capacity)?,
            available,
        })
    }
}
fn query(name: &str, value: &Value, original: &DanceTaskDeclaration) -> Result<Option<u64>> {
    let number = match name {
        "discover_capabilities" => value["status"]["queries"].as_u64(),
        "read_memory" => value["learning_memory"]["receipt"]["query_ordinal"].as_u64(),
        "read_evidence" => value["worker_reply"]["query_ordinal"].as_u64(),
        "read_research_document" => value["query_ordinal"].as_u64(),
        "select_research_reference" | "review_research_reference" => value["query_ordinal"]
            .as_u64()
            .or_else(|| value["source_read_feedback"]["query_ordinal"].as_u64()),
        "read_context" => {
            if let Some(n) = value["query_ordinal"].as_u64() {
                Some(n)
            } else {
                let bytes = value["original_packet"]["id"]
                    .as_array()
                    .ok_or(BrainRecordError::Binding)?;
                let bytes = bytes
                    .iter()
                    .map(|n| {
                        n.as_u64()
                            .and_then(|n| u8::try_from(n).ok())
                            .ok_or(BrainRecordError::Binding)
                    })
                    .collect::<Result<Vec<_>>>()?;
                let id =
                    u128::from_be_bytes(bytes.try_into().map_err(|_| BrainRecordError::Binding)?);
                id.checked_sub(original.identity().session().as_u128())
                    .and_then(|n| u64::try_from(n).ok())
            }
        }
        _ => return Ok(None),
    };
    number.map(Some).ok_or(BrainRecordError::Binding)
}
