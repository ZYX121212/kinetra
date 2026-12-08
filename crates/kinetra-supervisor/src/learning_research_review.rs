//! Explicit applicability-review lifecycle; document integrity never auto-activates a reference.
use super::{Result, context};
use kinetra_openai::{ResearchDocument, ResearchFailure, ToolKind};
use kinetra_protocol::FetchedLearningReference;
use serde_json::{Value, json};
use std::time::Instant;

pub(super) fn choices(
    primary: ToolKind,
    phase: &str,
    documents: bool,
    ready: bool,
) -> Vec<ToolKind> {
    let mut result = vec![primary];
    if ready
        && phase == "Reference"
        && !matches!(
            primary,
            ToolKind::ReadContext | ToolKind::ReadMemory | ToolKind::DiscoverCapabilities
        )
        && documents
    {
        result.push(ToolKind::ReadResearchDocument);
        result.push(ToolKind::ReviewResearchReference);
    } else if ready
        && matches!(phase, "Candidate" | "Trial" | "Execute")
        && !matches!(primary, ToolKind::ReadContext | ToolKind::ReadMemory)
    {
        result.push(ToolKind::ReadEvidence);
    }
    if !result.contains(&ToolKind::CancelTask) {
        result.push(ToolKind::CancelTask);
    }
    result
}

pub(super) struct Publication<'a> {
    pub(super) binding: &'a context::Binding,
    pub(super) attempt: u16,
    pub(super) query: &'a str,
    pub(super) status: &'a Value,
    pub(super) deadline: Instant,
}
impl Publication<'_> {
    pub(super) async fn retain(
        self,
        index: Option<usize>,
        outcome: std::result::Result<FetchedLearningReference, ResearchFailure>,
        mut previews: Vec<Value>,
    ) -> Result<Value> {
        let Self {
            binding,
            attempt,
            query,
            status,
            deadline,
        } = self;
        if !binding.review_required() {
            return Err("explicit reference review mode required".into());
        }
        let fetched = match outcome {
            Ok(document) => {
                let index = index.ok_or("complete document candidate ordinal missing")?;
                if index >= 2
                    || previews
                        .iter()
                        .any(|p| p["archive"]["candidate_index"] == index)
                {
                    return Err("ambiguous original document ordinal".into());
                }
                let owner = ResearchDocument::from_complete_reference(query, &document)?;
                previews.push(
                    binding
                        .retain_research_document(attempt, index, owner, deadline)
                        .await?,
                );
                json!({"complete_legacy_document_retrieved":true,"candidate_index":index,"legacy_reference_automatically_retained":false})
            }
            Err(failure) => {
                json!({"complete_legacy_document_retrieved":false,"reason":failure.to_string(),"research_diagnostics":failure.diagnostics(),"research_recovery":failure.recovery_guidance()})
            }
        };
        for preview in &mut previews {
            let end = preview["preview"]["reaches_end"].clone();
            preview
                .as_object_mut()
                .ok_or("closed candidate preview required")?
                .remove("complete_document_in_model");
            preview["complete_source_bytes_in_preview"] = end;
            preview["model_delivery_verified"] = json!(false);
        }
        Ok(
            json!({"research_result_profile":"reference-relevance-review-v1","actual_document_retrieval":!previews.is_empty(),"reference_retained":false,"reference_selection_required":true,"semantic_relevance_verified":false,"execution_authority":false,"task_completed":false,"status":status,"legacy_complete_fetch_outcome":fetched,
        "research_review":{"version":1,"candidate_previews":previews,"reference_activated":false,"model_delivery_verified":false,"model_understanding_verified":false,"execution_authority":false,"instruction":"These are unactivated historical source candidates. Integrity and keyword overlap do not establish relevance. Inspect actual movement content, read more exact windows if needed, explicitly select a useful passage, search another source within the original allowance, or cancel. Reading and selection never grant motion authority."}}),
        )
    }
}
