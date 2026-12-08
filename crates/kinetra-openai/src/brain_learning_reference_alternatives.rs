//! Historical search alternatives during reference review; no query or authority grant.
use super::{ContentPart, Message, OpenAiError, Value, json};
use runifold::model::ModelRequest;

pub(super) fn budget(messages: &[Message]) -> Option<Value> {
    let original = super::search_balance::budget(messages)?;
    let capabilities = serde_json::to_value(crate::ReadOnlyResearch::capabilities()).ok()?;
    Some(json!({
        "version":1,
        "searches_at_context":original["searches"],
        "context_id":original["context_id"],
        "source_archive_sha256":original["source_archive_sha256"],
        "assembled":original["assembled"],
        "source_scope":capabilities["source_scope"],
        "repository_pages":capabilities["maximum_repository_pages"],
        "maximum_candidates":capabilities["maximum_candidates"],
        "historical_only":true,
        "current_allowance_verified":false,
        "new_allowance":false,
        "execution_authority":false,
        "instruction":"A retained README is a finite source, not global movement evidence. Another search spends original budget. Choose the query yourself; read, review, search or cancel."
    }))
}
fn current(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    if ["search_references", "review_research_reference"]
        .iter()
        .all(|name| request.tools.iter().any(|t| t.name == *name))
    {
        let [ContentPart::Text { text }] = request
            .messages
            .last_mut()
            .ok_or(OpenAiError::InvalidResponse)?
            .content
            .as_mut_slice()
        else {
            return Err(OpenAiError::InvalidResponse);
        };
        let mut offer = super::exact_evidence_value(text)?;
        offer["reference_search_alternatives"] = budget(messages).unwrap_or(Value::Null);
        *text = offer.to_string();
    }
    let digest = super::learning_window::digest(
        request
            .messages
            .last()
            .ok_or(OpenAiError::InvalidResponse)?,
    )?;
    let manifest = request
        .metadata
        .get_mut(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?;
    manifest["profile"] = super::learning_reference_alternatives_profile();
    manifest["current_request_offer"]["offer_message_sha256"] = json!(digest);
    Ok(())
}
pub(super) fn recorded(request: &ModelRequest) -> bool {
    request
        .metadata
        .get(super::KEY)
        .is_some_and(|m| m["profile"] == super::learning_reference_alternatives_profile())
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, mut manifest) = super::candidate_material::history(messages)?;
    manifest["profile"] = super::learning_reference_alternatives_profile();
    Ok((out, manifest))
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    super::candidate_material::attach(request, messages)?;
    current(request, messages)
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let mut legacy = request.clone();
    let (out, manifest) = super::candidate_material::history(messages)?;
    legacy.messages = out;
    legacy.metadata.insert(super::KEY.into(), manifest);
    super::candidate_material::attach(&mut legacy, messages)?;
    let (out, manifest) = super::candidate_material::view(&legacy, messages)?;
    legacy.messages = out;
    legacy.metadata.insert(super::KEY.into(), manifest);
    current(&mut legacy, messages)?;
    if legacy.tools != request.tools {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok((
        legacy.messages,
        legacy
            .metadata
            .remove(super::KEY)
            .ok_or(OpenAiError::InvalidResponse)?,
    ))
}
