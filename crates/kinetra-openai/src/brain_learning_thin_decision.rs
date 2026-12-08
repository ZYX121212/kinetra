//! Versioned selected decision fields; complete original scope/evidence stays independently verifiable.
use super::{ContentPart, Message, OpenAiError, Value, json};
use runifold::model::ModelRequest;
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (mut output, mut manifest) = super::current_offer::history(messages)?;
    manifest["profile"] = super::learning_evidence_thin_profile();
    let mut selected = Vec::new();
    for message in &mut output {
        let [ContentPart::ToolResult(result)] = message.content.as_mut_slice() else {
            continue;
        };
        if result.name.as_deref() != Some("read_context") {
            continue;
        }
        let [ContentPart::Text { text }] = result.content.as_mut_slice() else {
            continue;
        };
        let Ok(value) = super::exact_evidence_value(text) else {
            continue;
        };
        let Ok(value) = super::expand_learning_result(&value) else {
            continue;
        };
        if value["context_projection"] != "learning-context-decision-v1" {
            continue;
        }
        let original = serde_json::to_string(&value).map_err(OpenAiError::Json)?;
        let Ok(thin) = crate::learning_context_feedback::project_thin_decision(&original) else {
            continue;
        };
        selected.push(json!({"call_id":result.call_id,"original_decision_sha256":kinetra_protocol::learning_content_digest(&original),"model_view_sha256":kinetra_protocol::learning_content_digest(&thin),"full_context_included":false,"complete_source_consumption_verified":false}));
        *text = thin;
    }
    manifest["selected_decision_views"] = json!(selected);
    Ok((output, manifest))
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (mut projected, mut manifest) = history(messages)?;
    let (offer, offer_manifest) = super::current_offer::snapshot(request, messages)?;
    projected.push(offer);
    manifest["current_request_offer"] = offer_manifest;
    Ok((projected, manifest))
}

#[cfg(test)]
#[path = "brain_learning_thin_decision_tests.rs"]
mod tests;
