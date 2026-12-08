//! Read-only v5 source reopening; no Worker/provider launch or task continuation.
use super::{Result, read_kind_sources};
use kinetra_core::DanceTaskDeclaration;
use kinetra_openai::{
    BrainClosedHistory, BrainRecordKind, BrainRecordScope, LearningResearchReadConsumption,
    LearningResearchReadEvidence, ResearchDocument,
};
use kinetra_protocol::LearningResearchRead;
use std::path::Path;
pub(super) fn verify(
    history: &BrainClosedHistory,
    original: &DanceTaskDeclaration,
    directory: &Path,
    wires: &Path,
    scope: BrainRecordScope,
) -> Result<LearningResearchReadConsumption> {
    let review = history.objects().first().is_some_and(|r| {
        r.payload()["conversation_profile"]["name"] == "bounded-learning-context-v7"
    });
    let reopen = if review {
        super::super::context::research_document::read_review_archive
    } else {
        super::super::context::research_document::read_archive
    };
    let reservations = read_kind_sources(wires, scope, "research-read")?;
    let mut sources: Vec<Option<(String, ResearchDocument)>> =
        Vec::with_capacity(reservations.len());
    for raw in &reservations {
        let value: serde_json::Value = serde_json::from_str(raw)?;
        let selection: LearningResearchRead = serde_json::from_value(value["selection"].clone())?;
        let model = value["status"]["model_calls"]
            .as_u64()
            .and_then(|n| n.checked_sub(1))
            .and_then(|n| u16::try_from(n).ok())
            .ok_or("original research read model call")?;
        let record = history
            .record(model, BrainRecordKind::ToolResult)
            .ok_or("original research result missing")?;
        let outcome: serde_json::Value = serde_json::from_str(
            record.payload()["original_result"]
                .as_str()
                .ok_or("original research feedback")?,
        )?;
        let source = if outcome["available"] == true {
            Some(
                reopen(directory, &selection, original)
                    .map_err(|reason| format!("original research source rejected: {reason:?}"))?,
            )
        } else {
            None
        };
        sources.push(source);
    }
    let inputs = reservations
        .iter()
        .zip(&sources)
        .map(|(raw, source)| LearningResearchReadEvidence {
            reservation: raw,
            source_pin: source.as_ref().map(|(pin, _)| pin.as_str()),
            document: source.as_ref().map(|(_, document)| document),
        })
        .collect::<Vec<_>>();
    Ok(history.verify_learning_research_document_results(original, &inputs)?)
}
