//! Source-linked, non-executing historical corrections with original charged task status.
use super::{ContentPart, KEY, Message, OpenAiError, Value, json};
use runifold::model::ModelRequest;

fn digest(value: &impl serde::Serialize) -> Result<String, OpenAiError> {
    let text = serde_json::to_string(value).map_err(OpenAiError::Json)?;
    Ok(kinetra_protocol::learning_content_digest(&text))
}
fn status(value: &Value) -> bool {
    crate::learning_context_feedback::keys(
        value,
        &[
            "candidate_revision",
            "candidates",
            "continuation_blocked_by",
            "model_calls",
            "motions",
            "phase",
            "queries",
            "simulation_time_nanos",
            "task_completed",
            "trials",
        ],
    )
    .is_ok()
        && [
            "candidate_revision",
            "candidates",
            "model_calls",
            "motions",
            "queries",
            "simulation_time_nanos",
            "trials",
        ]
        .iter()
        .all(|k| value[k].as_u64().is_some())
        && value["phase"].is_string()
        && value["task_completed"].is_boolean()
        && (value["continuation_blocked_by"].is_null()
            || value["continuation_blocked_by"].is_string())
}
fn correction(pair: &[Message]) -> Option<(String, String, Value)> {
    if pair.len() != 2 {
        return None;
    }
    let [ContentPart::ToolResult(result)] = pair[1].content.as_slice() else {
        return None;
    };
    let [ContentPart::Text { text }] = result.content.as_slice() else {
        return None;
    };
    let mut value = crate::json::decode(text.as_bytes()).ok()?;
    let original_status = value.as_object_mut()?.remove("status")?;
    if !status(&original_status) {
        return None;
    }
    let mut without_status = pair.to_vec();
    let [ContentPart::ToolResult(result)] = without_status[1].content.as_mut_slice() else {
        return None;
    };
    result.content = vec![ContentPart::text(value.to_string())];
    let (call, _, _) = super::current_offer::correction(&without_status)?;
    Some((call.id.clone(), call.name.clone(), original_status))
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (mut output, mut manifest) = super::thin_decision::history(messages)?;
    manifest["profile"] = super::learning_evidence_recovery_profile();
    let pairs = messages.len().saturating_sub(2) / 2;
    let mut references = Vec::new();
    for (turn, pair) in messages
        .get(2..)
        .unwrap_or_default()
        .chunks_exact(2)
        .enumerate()
        .filter(|(i, _)| i + 1 < pairs)
    {
        let Some((id, proposed, original_status)) = correction(pair) else {
            continue;
        };
        let positions = output
            .iter()
            .enumerate()
            .filter_map(|(i, m)| match m.content.as_slice() {
                [ContentPart::ToolResult(r)] if r.call_id == id => Some(i),
                _ => None,
            })
            .collect::<Vec<_>>();
        let [index] = positions.as_slice() else {
            continue;
        };
        // Replace only the original exact result. Unknown projections remain opaque.
        if output[*index] != pair[1] {
            continue;
        }
        let [ContentPart::ToolResult(result)] = output[*index].content.as_mut_slice() else {
            continue;
        };
        let [ContentPart::Text { text }] = result.content.as_mut_slice() else {
            continue;
        };
        let original_result = kinetra_protocol::learning_content_digest(text);
        *text = serde_json::to_string(&json!({
            "proposal_rejected":true,"executed":false,"historical_schema_correction":true,
            "offer_scope":"original_request_only","original_turn":turn,
            "original_proposed_tool":proposed,"original_result_sha256":original_result,
            "original_status":original_status,"current_status_verified":false,
            "current_offer":"Use this request's tool schemas and final current_tool_offer.",
            "execution_authority":false
        }))
        .map_err(OpenAiError::Json)?;
        references.push(json!({"original_turn":turn,"following_confirmed_turn":turn+1,
            "original_pair_sha256":digest(&pair)?,"original_result_sha256":original_result,
            "original_status_sha256":digest(&original_status)?,"assistant_text_and_arguments_retained":true}));
    }
    manifest["historical_status_corrections"] = json!(references);
    // These are deterministic projection proofs, not model findings or State.
    // Recompute full details from the retained originals when verifying history.
    let compact = json!({
        "profile":super::learning_evidence_recovery_profile(),
        "original_message_count":manifest["original_message_count"],
        "original_messages_sha256":manifest["original_messages_sha256"],
        "projected_messages_sha256":digest(&output)?,
        "projection_counts":{
            "consumed_evidence_references":manifest["consumed_evidence_references"].as_array().map(Vec::len),
            "selected_decision_views":manifest["selected_decision_views"].as_array().map(Vec::len),
            "retired_decision_contexts":manifest["retired_decision_contexts"].as_array().map(Vec::len)
        },
        "projection_details_sha256":digest(&manifest)?,
        "projection_details":"recompute_from_original_messages_with_recorded_window_version",
        "historical_status_corrections":manifest["historical_status_corrections"],
        "bounded_working_notes":manifest["bounded_working_notes"],
        "execution_authority":false,"current_access_granted":false,
        "complete_source_consumption_verified":false
    });
    Ok((output, compact))
}
pub(super) fn snapshot(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Message, Value), OpenAiError> {
    let (mut message, mut manifest) = super::current_offer::snapshot(request, messages)?;
    if let Some(tool) = request
        .tools
        .iter()
        .find(|t| t.name == "submit_dance_candidate")
    {
        let [ContentPart::Text { text }] = message.content.as_mut_slice() else {
            return Err(OpenAiError::InvalidResponse);
        };
        let mut data: Value = serde_json::from_str(text).map_err(OpenAiError::Json)?;
        let bounds = &tool.input_schema["properties"]["cues"]["items"]["properties"]["arrive_ms"];
        if let (Some(minimum), Some(maximum)) =
            (bounds["minimum"].as_u64(), bounds["maximum"].as_u64())
        {
            data["candidate_schema_guidance"] = json!({"scope":"this_request_only",
                "arrive_ms_minimum":minimum,"arrive_ms_maximum":maximum,
                "instruction":"Every cue, including the first, must satisfy these arrival bounds. The initial robot state is not an extra zero-time cue. Heading uses milliradians, not degrees. Preserve the task, body constraints and original remaining budgets; a rejected proposal is not an admitted candidate or execution.",
                "candidate_supplied":false,"execution_authority":false});
            *text = serde_json::to_string(&data).map_err(OpenAiError::Json)?;
        }
        manifest["offer_message_sha256"] = json!(digest(&message)?);
    }
    Ok((message, manifest))
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    let (offer, manifest) = snapshot(request, messages)?;
    request.messages.push(offer);
    request
        .metadata
        .get_mut(KEY)
        .ok_or(OpenAiError::InvalidResponse)?["current_request_offer"] = manifest;
    Ok(())
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (mut output, mut manifest) = history(messages)?;
    let (offer, offer_manifest) = snapshot(request, messages)?;
    output.push(offer);
    manifest["current_request_offer"] = offer_manifest;
    Ok((output, manifest))
}

#[cfg(test)]
#[path = "brain_learning_proposal_recovery_tests.rs"]
mod tests;
