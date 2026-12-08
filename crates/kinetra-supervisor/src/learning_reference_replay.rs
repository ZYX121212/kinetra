//! Read-only complete-source/selection associations; no model, Worker or device launch.
use super::{Result, read_kind_sources};
use kinetra_core::DanceTaskDeclaration;
use kinetra_openai::{
    BrainClosedHistory, BrainRecordScope, LearningReferenceSelectionConsumption,
    LearningReferenceSelectionEvidence,
};
use kinetra_protocol::LearningResearchRead;
use serde_json::Value;
use std::{collections::BTreeMap, path::Path};
pub(super) fn verify(
    history: &BrainClosedHistory,
    original: &DanceTaskDeclaration,
    directory: &Path,
    wires: &Path,
    scope: BrainRecordScope,
) -> Result<LearningReferenceSelectionConsumption> {
    let review = history.objects().first().is_some_and(|r| {
        r.payload()["conversation_profile"]["name"] == "bounded-learning-context-v7"
    });
    let reopen = if review {
        super::super::context::research_document::read_review_archive
    } else {
        super::super::context::research_document::read_archive
    };
    let queries = read_kind_sources(wires, scope, "reference-query")?;
    let replies = read_kind_sources(wires, scope, "reference-retain")?;
    let mut owners = BTreeMap::new();
    for raw in replies {
        let v: Value = serde_json::from_str(&raw)?;
        let attempt = v["status"]["model_calls"]
            .as_u64()
            .ok_or("reference retain model ordinal missing")?;
        if owners.insert(attempt, raw).is_some() {
            return Err("duplicate reference retain reply".into());
        }
    }
    let mut sources = Vec::new();
    let mut selected_replies = Vec::new();
    for raw in &queries {
        let v: Value = serde_json::from_str(raw)?;
        let request: LearningResearchRead = serde_json::from_value(v["selection"].clone())?;
        let reply = owners.remove(
            &v["status"]["model_calls"]
                .as_u64()
                .ok_or("reference query model ordinal missing")?,
        );
        let model = v["status"]["model_calls"]
            .as_u64()
            .and_then(|n| n.checked_sub(1))
            .and_then(|n| u16::try_from(n).ok())
            .ok_or("reference review attempt")?;
        let feedback = history
            .record(model, kinetra_openai::BrainRecordKind::ToolResult)
            .ok_or("reference review result missing")?;
        let feedback: Value = serde_json::from_str(
            feedback.payload()["original_result"]
                .as_str()
                .ok_or("reference review body missing")?,
        )?;
        let source = if feedback["reference_review_rejected"] == true
            || reply.as_ref().is_some_and(|r| {
                serde_json::from_str::<Value>(r).is_ok_and(|v| v["reference_retained"] == true)
            }) {
            Some(
                reopen(directory, &request, original)
                    .map_err(|_| "selected complete source unavailable or changed")?,
            )
        } else {
            None
        };
        sources.push(source);
        selected_replies.push(reply);
    }
    if !owners.is_empty() {
        return Err("extra reference retain replies".into());
    }
    let evidence = queries
        .iter()
        .zip(&sources)
        .zip(&selected_replies)
        .map(
            |((reservation, source), reply)| LearningReferenceSelectionEvidence {
                reservation,
                source_pin: source.as_ref().map(|s| s.0.as_str()),
                document: source.as_ref().map(|s| &s.1),
                owner_reply: reply.as_deref(),
            },
        )
        .collect::<Vec<_>>();
    Ok(history.verify_learning_reference_selections(original, &evidence)?)
}
