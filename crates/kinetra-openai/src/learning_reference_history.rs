//! Independent complete-source and original-query binding of explicit reference selection.
use crate::{BrainClosedHistory, BrainRecordError, BrainRecordKind, ResearchDocument};
use kinetra_core::{DanceTaskDeclaration, TaskBudgetContract};
use kinetra_protocol::LearningResearchRead;
use serde_json::{Value, json};
use std::time::Duration;
type Result<T> = std::result::Result<T, BrainRecordError>;
/// Independently supplied original records; none authenticates a producer or grants authority.
pub struct LearningReferenceSelectionEvidence<'a> {
    /// Exact original Worker research query reservation.
    pub reservation: &'a str,
    /// Original private task-associated source pin, required for a retained reference.
    pub source_pin: Option<&'a str>,
    /// Complete independently restored source, required for a retained reference.
    pub document: Option<&'a ResearchDocument>,
    /// Original Worker retain reply; absent only if the adapter refused before publication.
    pub owner_reply: Option<&'a str>,
}
/// Exact normalized delivery counts; selection is not semantic understanding or execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LearningReferenceSelectionConsumption {
    selections: u16,
    retained: u16,
}
impl LearningReferenceSelectionConsumption {
    /// All paid selection outcomes delivered into subsequent accepted model inputs.
    #[must_use]
    pub const fn selections(self) -> u16 {
        self.selections
    }
    /// Complete-source-linked selections retained by the original owner.
    #[must_use]
    pub const fn retained(self) -> u16 {
        self.retained
    }
}
fn decode(raw: &str, limit: usize) -> Result<Value> {
    if raw.len() > limit {
        return Err(BrainRecordError::Capacity);
    }
    crate::json::decode(raw.as_bytes()).map_err(BrainRecordError::ModelBoundary)
}
fn binding<T>() -> Result<T> {
    Err(BrainRecordError::Binding)
}
fn equal(a: &Value, b: &Value) -> Result<()> {
    if a == b { Ok(()) } else { binding() }
}
struct Chosen {
    request: LearningResearchRead,
    review: Option<kinetra_protocol::LearningReferenceReview>,
}
fn chosen(call: &runifold::model::ToolCall) -> Result<Option<Chosen>> {
    match call.name.as_str() {
        "select_research_reference" => Ok(Some(Chosen {
            request: serde_json::from_value(call.arguments.clone())
                .map_err(BrainRecordError::Json)?,
            review: None,
        })),
        "review_research_reference" => {
            let review: kinetra_protocol::LearningReferenceReview =
                serde_json::from_value(call.arguments.clone()).map_err(BrainRecordError::Json)?;
            Ok(Some(Chosen {
                request: review.selection().clone(),
                review: Some(review),
            }))
        }
        _ => Ok(None),
    }
}
impl BrainClosedHistory {
    /// Verifies v6 reference selections against original queries, task pins and full sources.
    /// Each exact outcome must appear in a following accepted normalized model input.
    /// This opens no files and does not prove HTTP bytes, relevance, authentication,
    /// complete-document model reading, present access or physical success.
    /// # Errors
    /// Rejects old profiles, missing/extra records, foreign tasks, changed original source,
    /// substituted excerpts/owner replies, changed query identity/time or absent delivery.
    pub fn verify_learning_reference_selections(
        &self,
        original: &DanceTaskDeclaration,
        evidence: &[LearningReferenceSelectionEvidence<'_>],
    ) -> Result<LearningReferenceSelectionConsumption> {
        let root = self.objects().first().ok_or(BrainRecordError::Binding)?;
        if !matches!(
            crate::brain_record::profile::Mode::read(root)?,
            crate::brain_record::profile::Mode::LearningReference
                | crate::brain_record::profile::Mode::LearningReferenceReview
        ) || evidence.len() > crate::MAX_MODEL_ATTEMPTS
        {
            return binding();
        }
        self.verify()?;
        let mut used = 0;
        let mut retained = 0;
        let mut prior = 0;
        for attempt in 0..self.closure().attempts() {
            let Some(call) =
                crate::learning_context_history::accepted_evidence_call(self, attempt)?
            else {
                continue;
            };
            let Some(chosen) = chosen(&call)? else {
                continue;
            };
            let request = &chosen.request;
            let item = evidence.get(used).ok_or(BrainRecordError::Binding)?;
            crate::learning_research_document_refusal(
                item.reservation,
                original,
                request,
                crate::LearningResearchReadRefusal::SourceUnavailable,
                Duration::ZERO,
            )
            .map_err(|_| BrainRecordError::Binding)?;
            let reservation = decode(item.reservation, 4096)?;
            let ordinal = reservation["query_ordinal"]
                .as_u64()
                .ok_or(BrainRecordError::Binding)?;
            if ordinal <= prior
                || ordinal > u64::from(original.limits().queries())
                || reservation["status"]["model_calls"] != u64::from(attempt) + 1
                || reservation["status"]["phase"] != "Reference"
            {
                return binding();
            }
            prior = ordinal;
            let result = self
                .record(attempt, BrainRecordKind::ToolResult)
                .ok_or(BrainRecordError::Binding)?;
            let text = result.payload()["original_result"]
                .as_str()
                .ok_or(BrainRecordError::Binding)?;
            let recorded = decode(text, crate::MAX_CONTEXT_BYTES)?;
            let expected = if let Some(reply) = item.owner_reply {
                let mut owner = decode(reply, if chosen.review.is_some() { 16384 } else { 4096 })?;
                if owner["status"]["model_calls"] != u64::from(attempt) + 1
                    || owner["status"]["queries"] != ordinal
                {
                    return binding();
                }
                if owner["reference_retained"] == true {
                    verify_retained(
                        self,
                        original,
                        attempt,
                        &chosen,
                        item,
                        &reservation,
                        &mut owner,
                    )?;
                    retained += 1;
                } else {
                    verify_rejection(&owner)?;
                }
                owner
            } else {
                crate::learning_research_history::source_anchor(self, request, attempt, None)?;
                if recorded["reference_review_rejected"] == true {
                    quote_rejected(self, original, attempt, &chosen, item, &reservation)?
                } else {
                    refused(original, request, item, &recorded, &reservation)?
                }
            };
            equal(&recorded, &expected)?;
            crate::learning_memory_history::require_next(self, attempt, &call, text)?;
            used += 1;
        }
        if used != evidence.len() {
            return binding();
        }
        Ok(LearningReferenceSelectionConsumption {
            selections: u16::try_from(used).map_err(|_| BrainRecordError::Capacity)?,
            retained,
        })
    }
}

fn verify_retained(
    history: &BrainClosedHistory,
    original: &DanceTaskDeclaration,
    attempt: u16,
    chosen: &Chosen,
    item: &LearningReferenceSelectionEvidence<'_>,
    reservation: &Value,
    owner: &mut Value,
) -> Result<()> {
    let ordinal = reservation["query_ordinal"]
        .as_u64()
        .ok_or(BrainRecordError::Binding)?;
    let mut fields = vec![
        "reference_retained",
        "reference_type",
        "reference_id",
        "complete_source_in_worker",
        "execution_authority",
        "query_ordinal",
        "original_query_deadline_nanos",
        "reference_retained_at_nanos",
        "status",
    ];
    if chosen.review.is_some() {
        fields.extend(["model_review", "semantic_relevance_verified"]);
    }
    crate::learning_context_feedback::keys(owner, &fields)
        .map_err(|_| BrainRecordError::Binding)?;
    let selected = checked_document(history, original, attempt, chosen, item)?;
    let reference_type = if let Some(review) = &chosen.review {
        review
            .validate_for(&selected)
            .map_err(|_| BrainRecordError::Binding)?;
        equal(
            &owner["model_review"],
            &serde_json::to_value(review).map_err(BrainRecordError::Json)?,
        )?;
        if owner["semantic_relevance_verified"] != false {
            return binding();
        }
        "reviewed-research-excerpt-v1"
    } else {
        "selected-research-excerpt-v1"
    };
    let at = owner["reference_retained_at_nanos"]
        .as_u64()
        .ok_or(BrainRecordError::Binding)?;
    let from = reservation["requested_at_nanos"]
        .as_u64()
        .ok_or(BrainRecordError::Binding)?;
    let until = reservation["deadline_nanos"]
        .as_u64()
        .ok_or(BrainRecordError::Binding)?;
    if at < from
        || at >= until
        || owner["query_ordinal"] != ordinal
        || owner["original_query_deadline_nanos"] != until
        || owner["reference_id"] != selected.digest()
        || owner["reference_type"] != reference_type
        || owner["complete_source_in_worker"]
            != (chosen.review.is_some() && selected.covers_complete_source())
        || owner["execution_authority"] != false
        || owner["status"]["phase"] != "Candidate"
    {
        return binding();
    }
    owner["selected_reference"] = serde_json::to_value(selected).map_err(BrainRecordError::Json)?;
    owner["model_understanding_verified"] = json!(false);

    Ok(())
}

fn refused(
    original: &DanceTaskDeclaration,
    request: &LearningResearchRead,
    item: &LearningReferenceSelectionEvidence<'_>,
    recorded: &Value,
    reservation: &Value,
) -> Result<Value> {
    let refusal = &recorded["source_read_feedback"];
    let reason: crate::LearningResearchReadRefusal =
        serde_json::from_value(refusal["refusal"].clone()).map_err(BrainRecordError::Json)?;
    let elapsed = Duration::from_nanos(
        refusal["caller_observed_roundtrip_nanos"]
            .as_u64()
            .ok_or(BrainRecordError::Binding)?,
    );
    let rebuilt = crate::learning_research_document_refusal(
        item.reservation,
        original,
        request,
        reason,
        elapsed,
    )
    .map_err(|_| BrainRecordError::Binding)?;
    Ok(
        json!({"reference_selection_refused":true,"reference_retained":false,"execution_authority":false,"source_read_feedback":decode(&rebuilt,16384)?,"status":reservation["status"]}),
    )
}

fn verify_rejection(owner: &Value) -> Result<()> {
    crate::learning_context_feedback::keys(
        owner,
        &[
            "proposal_rejected",
            "executed",
            "task_completed",
            "reason",
            "status",
        ],
    )
    .map_err(|_| BrainRecordError::Binding)?;
    if owner["proposal_rejected"] != true
        || owner["executed"] != false
        || owner["task_completed"] != false
        || !owner["reason"].is_string()
    {
        return binding();
    }
    Ok(())
}

fn checked_document(
    history: &BrainClosedHistory,
    original: &DanceTaskDeclaration,
    attempt: u16,
    chosen: &Chosen,
    item: &LearningReferenceSelectionEvidence<'_>,
) -> Result<kinetra_protocol::SelectedLearningReference> {
    let request = &chosen.request;
    let document = item.document.ok_or(BrainRecordError::Binding)?;
    crate::learning_research_history::pin(
        request,
        original,
        item.source_pin.ok_or(BrainRecordError::Binding)?,
        document,
    )?;
    let metadata = serde_json::to_value(document.metadata()).map_err(BrainRecordError::Json)?;
    crate::learning_research_history::source_anchor(history, request, attempt, Some(&metadata))?;
    document
        .selected_learning_reference(request)
        .map_err(|_| BrainRecordError::Binding)
}
fn quote_rejected(
    history: &BrainClosedHistory,
    original: &DanceTaskDeclaration,
    attempt: u16,
    chosen: &Chosen,
    item: &LearningReferenceSelectionEvidence<'_>,
    reservation: &Value,
) -> Result<Value> {
    let review = chosen.review.as_ref().ok_or(BrainRecordError::Binding)?;
    let document = checked_document(history, original, attempt, chosen, item)?;
    if review.validate_for(&document).is_ok() {
        return binding();
    }
    Ok(
        json!({"reference_review_rejected":true,"reason":"QuotedTextNotInSelectedSource","reference_retained":false,"execution_authority":false,"semantic_relevance_verified":false,"original_reservation_utf8":item.reservation,"original_reservation_sha256":kinetra_protocol::learning_content_digest(item.reservation),"query_ordinal":reservation["query_ordinal"],"status":reservation["status"]}),
    )
}
