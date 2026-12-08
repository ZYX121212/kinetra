//! Source-bound original model review working data; never a candidate or permission.
use super::{ContentPart, Message, OpenAiError, Value, json};
use runifold::model::ModelRequest;
fn project(
    mut out: Vec<Message>,
    mut manifest: Value,
) -> Result<(Vec<Message>, Value), OpenAiError> {
    if let Some(message) = out.get_mut(2) {
        let [ContentPart::Text { text }] = message.content.as_mut_slice() else {
            return Err(OpenAiError::InvalidResponse);
        };
        let mut frame = super::exact_evidence_value(text)?;
        let original = frame.clone();
        super::byte_table::pack(&mut frame)?;
        let mut restored = frame.clone();
        super::byte_table::restore_frame(&mut restored)?;
        if restored != original {
            return Err(OpenAiError::InvalidResponse);
        }
        let count = if frame["literal_source_message"]["index"] == 3 {
            4
        } else {
            3
        };
        *text = frame.to_string();
        manifest["projected_messages_sha256"] = json!(super::learning_window::digest(
            &out.get(..count).ok_or(OpenAiError::InvalidResponse)?
        )?);
    }
    manifest["profile"] = super::learning_candidate_material_profile();
    Ok((out, manifest))
}
fn remove_duplicate_guards(value: &mut Value, depth: usize) -> Result<(), OpenAiError> {
    if depth > 64 {
        return Err(OpenAiError::Capacity);
    }
    match value {
        Value::Object(object) => {
            if depth > 0 && object.get("execution_authority") == Some(&Value::Bool(false)) {
                object.remove("execution_authority");
            }
            for v in object.values_mut() {
                remove_duplicate_guards(v, depth + 1)?;
            }
        }
        Value::Array(array) => {
            for v in array {
                remove_duplicate_guards(v, depth + 1)?;
            }
        }
        _ => {}
    }
    Ok(())
}
fn current(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    let material = if request
        .tools
        .iter()
        .any(|t| t.name == "submit_dance_candidate")
    {
        super::candidate_reference::working_review(messages)
    } else {
        None
    };
    if let Some(material) = material {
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
        if offer["execution_authority"] != false {
            return Err(OpenAiError::InvalidResponse);
        }
        // The root denial covers this entire guidance object. Current tool specs,
        // native arguments, access/freshness flags and owner admission stay unchanged.
        remove_duplicate_guards(&mut offer, 0)?;
        offer["original_model_review"] = material;
        offer["candidate_schema_guidance"]["instruction"] = json!(
            "All cue bounds apply; integer mm/milliradians. Five calls: candidate,Context,trial,Context,formal; failures cost more."
        );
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
    manifest["profile"] = super::learning_candidate_material_profile();
    manifest["current_request_offer"]["offer_message_sha256"] = json!(digest);
    Ok(())
}
pub(super) fn recorded(request: &ModelRequest) -> bool {
    request
        .metadata
        .get(super::KEY)
        .is_some_and(|m| m["profile"] == super::learning_candidate_material_profile())
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, manifest) = super::candidate_budget::history(messages)?;
    project(out, manifest)
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    super::candidate_budget::attach(request, messages)?;
    current(request, messages)
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let mut legacy = request.clone();
    let (out, manifest) = super::candidate_budget::history(messages)?;
    legacy.messages = out;
    legacy.metadata.insert(super::KEY.into(), manifest);
    super::candidate_budget::attach(&mut legacy, messages)?;
    let (out, manifest) = super::candidate_budget::view(&legacy, messages)?;
    legacy.messages = out;
    legacy.metadata.insert(super::KEY.into(), manifest);
    current(&mut legacy, messages)?;
    if legacy.tools != request.tools {
        return Err(OpenAiError::InvalidResponse);
    }
    project(
        legacy.messages,
        legacy
            .metadata
            .remove(super::KEY)
            .ok_or(OpenAiError::InvalidResponse)?,
    )
}
