//! Historical Candidate call horizon and exact literal-JSON evidence slices.
use super::{ContentPart, Message, OpenAiError, Value, json};
use kinetra_core::{LearningContextPhase, TaskBudgetContract};
use runifold::model::{ModelRequest, Role};

fn call_name(pair: &[Message]) -> Option<&str> {
    if pair.len() != 2 || pair[0].role != Role::Assistant || pair[1].role != Role::Tool {
        return None;
    }
    let mut calls = pair[0].content.iter().filter_map(|part| {
        if let ContentPart::ToolCall(call) = part {
            Some(call)
        } else {
            None
        }
    });
    let call = calls.next()?;
    if calls.next().is_some()
        || pair[0]
            .content
            .iter()
            .any(|p| !matches!(p, ContentPart::Text { .. } | ContentPart::ToolCall(_)))
    {
        return None;
    }
    let [ContentPart::ToolResult(result)] = pair[1].content.as_slice() else {
        return None;
    };
    let [ContentPart::Text { text }] = result.content.as_slice() else {
        return None;
    };
    crate::json::decode(text.as_bytes()).ok()?;
    (result.call_id == call.id && result.name.as_deref() == Some(call.name.as_str()))
        .then_some(call.name.as_str())
}
pub(super) fn balance(messages: &[Message]) -> Option<Value> {
    if !messages.len().is_multiple_of(2) || messages.len() > 2 + 2 * crate::MAX_MODEL_ATTEMPTS {
        return None;
    }
    let pairs = messages.get(2..)?.chunks_exact(2).collect::<Vec<_>>();
    let names = pairs
        .iter()
        .map(|p| call_name(p))
        .collect::<Option<Vec<_>>>()?;
    let context = names.iter().rposition(|name| *name == "read_context")?;
    let raw = super::native_selections::original_context(messages)?;
    let [ContentPart::ToolResult(result)] = pairs[context][1].content.as_slice() else {
        return None;
    };
    let [ContentPart::Text { text }] = result.content.as_slice() else {
        return None;
    };
    if result.is_error || text != raw {
        return None;
    }
    let archive = crate::learning_context_feedback::recorded_archive(raw).ok()?;
    let packet = archive.packet();
    if packet.phase() != LearningContextPhase::Candidate
        || usize::from(packet.usage().model_calls) != context + 1
    {
        return None;
    }
    let limit = packet.original().limits().model_calls();
    let used = u16::try_from(pairs.len()).ok()?;
    let remaining = limit.checked_sub(used)?;
    Some(
        json!({"original_limit":limit,"completed":used,"remaining":remaining,"nominal_minimum":5,"historical_only":true,"new_allowance":false}),
    )
}
fn project(out: &[Message], manifest: Value) -> Result<(Vec<Message>, Value), OpenAiError> {
    let original = super::evidence_pairs::restore(out)?;
    let (out, mut manifest) = super::evidence_pairs::project_ranges(original.clone(), manifest)?;
    if super::evidence_pairs::restore(&out)? != original {
        return Err(OpenAiError::InvalidResponse);
    }
    manifest["profile"] = super::learning_candidate_budget_profile();
    Ok((out, manifest))
}
fn current(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    if request
        .tools
        .iter()
        .any(|t| t.name == "submit_dance_candidate")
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
        let budget = balance(messages);
        offer["candidate_call_budget"] = budget.clone().unwrap_or(Value::Null);
        if budget.is_some() {
            offer["candidate_schema_guidance"]["instruction"] = json!(
                "Bounds apply to every cue; mm/milliradians. Nominal5 calls: candidate,Context,trial,Context,formal; failures cost extra. Budget is historical, never permission."
            );
            offer["native_reference_read_arguments"]["instruction"] = json!(
                "Read missing content only if needed. Current literal text is already available; record coverage is not understanding."
            );
        }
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
    manifest["profile"] = super::learning_candidate_budget_profile();
    manifest["current_request_offer"]["offer_message_sha256"] = json!(digest);
    Ok(())
}
pub(super) fn recorded(request: &ModelRequest) -> bool {
    request
        .metadata
        .get(super::KEY)
        .is_some_and(|m| m["profile"] == super::learning_candidate_budget_profile())
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, manifest) = super::review_correction::history(messages)?;
    project(&out, manifest)
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    super::review_correction::attach(request, messages)?;
    current(request, messages)
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let mut legacy = request.clone();
    let (out, manifest) = super::review_correction::history(messages)?;
    legacy.messages = out;
    legacy.metadata.insert(super::KEY.into(), manifest);
    super::review_correction::attach(&mut legacy, messages)?;
    let (out, manifest) = super::review_correction::view(&legacy, messages)?;
    legacy.messages = out;
    legacy.metadata.insert(super::KEY.into(), manifest);
    current(&mut legacy, messages)?;
    if legacy.tools != request.tools {
        return Err(OpenAiError::InvalidResponse);
    }
    project(
        &legacy.messages,
        legacy
            .metadata
            .remove(super::KEY)
            .ok_or(OpenAiError::InvalidResponse)?,
    )
}
