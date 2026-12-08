//! Distinguish the retained reference wrapper from candidate-admission requirements.
use super::{ContentPart, Message, OpenAiError, Value, json};
use runifold::model::ModelRequest;
fn instruction(messages: &[Message]) -> Option<&'static str> {
    super::candidate_reference::working_review(messages)?;
    Some(
        "Optional wrapper for the retained excerpt/review. Full-wrapper reading is not required for candidate submission.",
    )
}
fn current(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    if request
        .tools
        .iter()
        .any(|t| t.name == "submit_dance_candidate")
        && let Some(instruction) = instruction(messages)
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
        offer["native_reference_read_arguments"]["instruction"] = json!(instruction);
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
    manifest["profile"] = super::learning_reference_role_profile();
    manifest["current_request_offer"]["offer_message_sha256"] = json!(digest);
    Ok(())
}
pub(super) fn recorded(request: &ModelRequest) -> bool {
    request
        .metadata
        .get(super::KEY)
        .is_some_and(|m| m["profile"] == super::learning_reference_role_profile())
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, mut manifest) = super::reference_alternatives::history(messages)?;
    manifest["profile"] = super::learning_reference_role_profile();
    Ok((out, manifest))
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    super::reference_alternatives::attach(request, messages)?;
    current(request, messages)
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let mut legacy = request.clone();
    let (out, manifest) = super::reference_alternatives::history(messages)?;
    legacy.messages = out;
    legacy.metadata.insert(super::KEY.into(), manifest);
    super::reference_alternatives::attach(&mut legacy, messages)?;
    let (out, manifest) = super::reference_alternatives::view(&legacy, messages)?;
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
#[cfg(test)]
pub(super) fn available(messages: &[Message]) -> bool {
    instruction(messages).is_some()
}
