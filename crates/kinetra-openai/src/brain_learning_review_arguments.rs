//! Optional exact retained-span selectors, never an invocation or relevance decision.
use super::{ContentPart, Message, OpenAiError, Value, document_progress, json};
use runifold::model::ModelRequest;
fn selection(messages: &[Message]) -> Option<kinetra_protocol::LearningResearchRead> {
    let state = document_progress::build(messages)?;
    let span = &state["retained_text"];
    let groups = super::groups(messages, true);
    let read = groups.iter().rev().find(|g| {
        g.call.name == "read_research_document"
            && g.result["available"] == true
            && g.result["selection"]["document_handle"] == span["document_handle"]
    })?;
    let original: kinetra_protocol::LearningResearchRead =
        serde_json::from_value(read.result["selection"].clone()).ok()?;
    let offset = span["offset"].as_u64()?;
    let length = span["next_offset"].as_u64()?.checked_sub(offset)?;
    if length == 0
        || length > 4096
        || span["content_utf8"].as_str()?.len() != usize::try_from(length).ok()?
    {
        return None;
    }
    kinetra_protocol::LearningResearchRead::new(
        original.handle(),
        original.source_attempt(),
        original.candidate_index(),
        original.pin_sha256(),
        u32::try_from(offset).ok()?,
        u16::try_from(length).ok()?,
    )
    .ok()
}
fn current(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    let offered = request
        .tools
        .iter()
        .any(|t| t.name == "review_research_reference");
    for tool in &mut request.tools {
        if tool.name == "review_research_reference" {
            tool.description="Review a useful movement passage. Copy retained_reference_selection from the current offer into selection when present, then supply quoted_text literally inside it, movement_idea and body_adaptation. The selector covers retained_text, not merely the last read window. Quote membership is not understanding or permission; inspect/search another source or cancel if unsuitable.".into();
        }
    }
    if offered && let Some(selection) = selection(messages) {
        let last = request
            .messages
            .last_mut()
            .ok_or(OpenAiError::InvalidResponse)?;
        let [ContentPart::Text { text }] = last.content.as_mut_slice() else {
            return Err(OpenAiError::InvalidResponse);
        };
        let mut value = super::exact_evidence_value(text)?;
        value["retained_reference_selection"] =
            serde_json::to_value(selection).map_err(OpenAiError::Json)?;
        *text = value.to_string();
    }
    let offer = super::learning_window::digest(
        request
            .messages
            .last()
            .ok_or(OpenAiError::InvalidResponse)?,
    )?;
    let tools = super::learning_window::digest(&request.tools)?;
    let manifest = request
        .metadata
        .get_mut(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?;
    manifest["profile"] = super::learning_review_arguments_profile();
    manifest["current_request_offer"]["offer_message_sha256"] = json!(offer);
    manifest["current_request_offer"]["original_tool_specs_sha256"] = json!(tools);
    Ok(())
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, mut m) = document_progress::history(messages)?;
    m["profile"] = super::learning_review_arguments_profile();
    Ok((out, m))
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    document_progress::attach(request, messages)?;
    current(request, messages)
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let mut legacy = request.clone();
    legacy.messages = document_progress::history(messages)?.0;
    document_progress::attach(&mut legacy, messages)?;
    let mut expected = legacy.clone();
    current(&mut expected, messages)?;
    if expected.tools != request.tools {
        return Err(OpenAiError::InvalidResponse);
    }
    let (out, m) = document_progress::view(&legacy, messages)?;
    let mut derived = request.clone();
    derived.messages = out;
    derived.metadata.insert(super::KEY.into(), m);
    current(&mut derived, messages)?;
    Ok((
        derived.messages,
        derived
            .metadata
            .remove(super::KEY)
            .ok_or(OpenAiError::InvalidResponse)?,
    ))
}
