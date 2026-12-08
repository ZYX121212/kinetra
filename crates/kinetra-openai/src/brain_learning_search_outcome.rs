//! Source-linked historical empty search pages; current passages and tools remain exact.
use super::{ContentPart, Message, OpenAiError, Role, Value, json};
use runifold::model::ModelRequest;

fn empty_page(value: &Value) -> bool {
    let diagnostic = &value["legacy_complete_fetch_outcome"]["research_diagnostics"];
    let page = &diagnostic["repository_page"];
    value["research_result_profile"] == "reference-relevance-review-v1"
        && value["execution_authority"] == false
        && value["task_completed"] == false
        && value["actual_document_retrieval"] == false
        && value["reference_retained"] == false
        && value["semantic_relevance_verified"] == false
        && value["research_review"]["candidate_previews"] == json!([])
        && value["status"]["phase"] == "Reference"
        && diagnostic["kind"] == "NoEligibleRepository"
        && diagnostic["stage"] == "RepositorySearch"
        && diagnostic["execution_authority"] == false
        && diagnostic["producer_authenticated"] == false
        && diagnostic["readmes"] == json!([])
        && diagnostic["observed_at_unix_millis"].is_u64()
        && page["http"]["status"] == 200
        && page["http"]["fully_drained"] == true
        && page["eligible_public_candidates"] == 0
        && page["returned_items"] == 0
        && page["reported_total_count"] == 0
        && page["reported_incomplete_results"] == false
}
fn replacement(entry: &Value, messages: &[Message]) -> Option<Value> {
    if entry["proposed_function"] != "search_references" {
        return None;
    }
    let turn = usize::try_from(entry["turn"].as_u64()?).ok()?;
    let group = super::groups(messages, true)
        .into_iter()
        .find(|group| group.index == turn)?;
    if group.call.name != "search_references"
        || entry["call_id"] != group.call.id
        || entry["proposed_arguments"] != group.call.arguments
        || !empty_page(&group.result)
    {
        return None;
    }
    let [ContentPart::ToolResult(result)] = group.pair[1].content.as_slice() else {
        return None;
    };
    let [ContentPart::Text { text }] = result.content.as_slice() else {
        return None;
    };
    Some(json!({"historical_search_outcome":{
        "version":1,"original_turn":turn,
        "original_tool_result_sha256":kinetra_protocol::learning_content_digest(text),
        "outcome":"NoEligibleRepositoryOnPage",
        "reported_counts":{"eligible":0,"returned":0,"total":0,"incomplete":false},
        "observed_at_unix_millis":group.result["legacy_complete_fetch_outcome"]["research_diagnostics"]["observed_at_unix_millis"],
        "status":group.result["status"],"actual_document_retrieval":false,
        "reference_retained":false,"candidate_previews":[],
        "complete_diagnostics_in_original_journal":true,
        "current_remote_results_verified":false,"source_relevance_verified":false,
        "new_allowance":false,"execution_authority":false
    }}))
}
fn project(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    if messages.len() < 2 || messages.len() > 2 + 2 * crate::MAX_MODEL_ATTEMPTS {
        return Err(OpenAiError::Capacity);
    }
    if let Some(message) = request.messages.get_mut(2) {
        if message.role != Role::User {
            return Err(OpenAiError::InvalidResponse);
        }
        let [ContentPart::Text { text }] = message.content.as_mut_slice() else {
            return Err(OpenAiError::InvalidResponse);
        };
        let mut frame = super::exact_evidence_value(text)?;
        if let Some(entries) = frame["entries"].as_array_mut() {
            for entry in entries {
                if let Some(value) = replacement(entry, messages) {
                    entry["result"] = value;
                }
            }
        }
        *text = frame.to_string();
    }
    let count = if request.messages.get(2).is_some_and(|message| {
        matches!(message.content.as_slice(),[ContentPart::Text{text}] if super::exact_evidence_value(text).is_ok_and(|frame| frame["literal_source_message"]["index"]==3))
    }) {
        4
    } else {
        3
    };
    let projected = request
        .messages
        .get(..count)
        .ok_or(OpenAiError::InvalidResponse)?;
    let digest = super::learning_window::digest(&projected)?;
    let manifest = request
        .metadata
        .get_mut(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?;
    manifest["projected_messages_sha256"] = json!(digest);
    manifest["profile"] = super::learning_search_outcome_profile();
    Ok(())
}
pub(super) fn recorded(request: &ModelRequest) -> bool {
    request
        .metadata
        .get(super::KEY)
        .is_some_and(|m| m["profile"] == super::learning_search_outcome_profile())
}
pub(super) fn has_reference(request: &ModelRequest) -> bool {
    request.messages.get(2).is_some_and(|message| {
        matches!(message.content.as_slice(),[ContentPart::Text{text}] if super::exact_evidence_value(text).is_ok_and(|frame| frame["entries"].as_array().is_some_and(|entries| entries.iter().any(|e| e["result"].get("historical_search_outcome").is_some()))))
    })
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, mut manifest) = super::reference_role::history(messages)?;
    manifest["profile"] = super::learning_search_outcome_profile();
    Ok((out, manifest))
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    super::reference_role::attach(request, messages)?;
    project(request, messages)
}
fn parent(request: &ModelRequest, messages: &[Message]) -> Result<ModelRequest, OpenAiError> {
    let mut legacy = request.clone();
    let (out, manifest) = super::reference_role::history(messages)?;
    legacy.messages = out;
    legacy.metadata.insert(super::KEY.into(), manifest);
    super::reference_role::attach(&mut legacy, messages)?;
    let (out, manifest) = super::reference_role::view(&legacy, messages)?;
    legacy.messages = out;
    legacy.metadata.insert(super::KEY.into(), manifest);
    if legacy.tools != request.tools {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok(legacy)
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let mut expected = parent(request, messages)?;
    project(&mut expected, messages)?;
    Ok((
        expected.messages,
        expected
            .metadata
            .remove(super::KEY)
            .ok_or(OpenAiError::InvalidResponse)?,
    ))
}
/// Reconstructs the exact parent view only from the original, checked journal.
pub(super) fn restore(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<Vec<Message>, OpenAiError> {
    if !recorded(request) {
        return Err(OpenAiError::InvalidResponse);
    }
    let parent = parent(request, messages)?;
    let mut expected = parent.clone();
    project(&mut expected, messages)?;
    if expected.messages != request.messages
        || expected.metadata.get(super::KEY) != request.metadata.get(super::KEY)
    {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok(parent.messages)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn original() -> Value {
        let fixture: Value =
            serde_json::from_str(include_str!("learning_search_outcome_actual_capacity.json"))
                .expect("original fixture");
        let record: Value = serde_json::from_str(
            fixture["model_files"]["attempt-13-tool-result.json"]
                .as_str()
                .expect("original feedback"),
        )
        .expect("record");
        serde_json::from_str(
            record["payload"]["original_result"]
                .as_str()
                .expect("original JSON"),
        )
        .expect("feedback")
    }
    #[test]
    fn incomplete_failed_nonempty_authenticated_and_missing_search_shapes_stay_original() {
        let value = original();
        assert!(empty_page(&value));
        assert!(!empty_page(&json!({})));
        for (pointer, changed) in [
            (
                "/legacy_complete_fetch_outcome/research_diagnostics/repository_page/reported_total_count",
                json!(1),
            ),
            (
                "/legacy_complete_fetch_outcome/research_diagnostics/repository_page/eligible_public_candidates",
                json!(1),
            ),
            (
                "/legacy_complete_fetch_outcome/research_diagnostics/repository_page/reported_incomplete_results",
                json!(true),
            ),
            (
                "/legacy_complete_fetch_outcome/research_diagnostics/repository_page/http/fully_drained",
                json!(false),
            ),
            (
                "/legacy_complete_fetch_outcome/research_diagnostics/repository_page/http/status",
                json!(503),
            ),
            (
                "/legacy_complete_fetch_outcome/research_diagnostics/producer_authenticated",
                json!(true),
            ),
            (
                "/legacy_complete_fetch_outcome/research_diagnostics/observed_at_unix_millis",
                Value::Null,
            ),
            ("/research_review/candidate_previews", json!([{}])),
            ("/status/phase", json!("Candidate")),
            ("/reference_retained", json!(true)),
            ("/execution_authority", json!(true)),
        ] {
            let mut invalid = value.clone();
            *invalid.pointer_mut(pointer).expect("original field") = changed;
            assert!(!empty_page(&invalid), "{pointer}");
        }
    }
}
