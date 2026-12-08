//! Current query decisions from original bounded observations; never a query rewrite.
use super::{ContentPart, Message, OpenAiError, Value, json, review_arguments};
use runifold::model::ModelRequest;
use serde::Serialize;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
enum Outcome {
    NotSearched,
    ReportedDocuments,
    NoEligibleOnPage,
    NoRetainableCandidates,
    OtherObservedFailure,
}
#[derive(Serialize)]
struct Decision {
    outcome: Outcome,
    original_search_attempt: Option<usize>,
    original_public_query: Option<String>,
    last_requested_memory_query: Option<String>,
    contains_exact_last_memory_query: Option<bool>,
    declared_readme_response_bytes: Vec<Option<u64>>,
}
fn keys(v: &Value, names: &[&str]) -> bool {
    crate::learning_context_feedback::keys(v, names).is_ok()
}
fn literal(v: &Value) -> Option<&str> {
    v.as_str()
        .filter(|s| !s.is_empty() && s.len() <= 256 && !s.chars().any(char::is_control))
}
fn last_named(messages: &[Message], name: &str) -> Option<usize> {
    messages
        .get(2..)?
        .chunks_exact(2)
        .enumerate()
        .rev()
        .find(|(_, p)| {
            p[0].content
                .iter()
                .any(|v| matches!(v,ContentPart::ToolCall(c) if c.name==name))
        })
        .map(|(i, _)| i)
}
fn base(value: &Value) -> Option<bool> {
    if !keys(
        value,
        &[
            "research_result_profile",
            "actual_document_retrieval",
            "reference_retained",
            "reference_selection_required",
            "semantic_relevance_verified",
            "execution_authority",
            "task_completed",
            "status",
            "legacy_complete_fetch_outcome",
            "research_review",
        ],
    ) || value["research_result_profile"] != "reference-relevance-review-v1"
        || value["reference_retained"] != false
        || value["reference_selection_required"] != true
        || value["semantic_relevance_verified"] != false
        || value["execution_authority"] != false
        || value["task_completed"] != false
        || value["status"]["phase"] != "Reference"
    {
        return None;
    }
    let review = &value["research_review"];
    if !keys(
        review,
        &[
            "version",
            "candidate_previews",
            "reference_activated",
            "model_delivery_verified",
            "model_understanding_verified",
            "execution_authority",
            "instruction",
        ],
    ) || review["version"] != 1
        || [
            "reference_activated",
            "model_delivery_verified",
            "model_understanding_verified",
            "execution_authority",
        ]
        .iter()
        .any(|k| review[k] != false)
    {
        return None;
    }
    let previews = review["candidate_previews"].as_array()?;
    if previews.len() > 2 {
        return None;
    }
    let reported = value["actual_document_retrieval"].as_bool()?;
    (reported != previews.is_empty()).then_some(reported)
}
fn diagnostics(value: &Value) -> Option<(Outcome, Vec<Option<u64>>)> {
    let legacy = &value["legacy_complete_fetch_outcome"];
    if !keys(
        legacy,
        &[
            "complete_legacy_document_retrieved",
            "reason",
            "research_diagnostics",
            "research_recovery",
        ],
    ) || legacy["complete_legacy_document_retrieved"] != false
    {
        return None;
    }
    let d = &legacy["research_diagnostics"];
    if !keys(
        d,
        &[
            "version",
            "kind",
            "stage",
            "observed_at_unix_millis",
            "maximum_candidates",
            "maximum_response_bytes",
            "maximum_complete_document_bytes",
            "repository_page",
            "readmes",
            "producer_authenticated",
            "execution_authority",
        ],
    ) || d["version"] != 1
        || d["producer_authenticated"] != false
        || d["execution_authority"] != false
        || d["maximum_candidates"] != 2
        || d["maximum_response_bytes"] != 65536
        || d["maximum_complete_document_bytes"] != 4096
    {
        return None;
    }
    let rows = d["readmes"].as_array()?;
    if rows.len() > 2 {
        return None;
    }
    let mut declared = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        if !keys(row, &["candidate_index", "outcome", "http"])
            || row["candidate_index"].as_u64().is_none_or(|n| n >= 2)
            || rows[..i]
                .iter()
                .any(|r| r["candidate_index"] == row["candidate_index"])
        {
            return None;
        }
        let h = &row["http"];
        if !h.is_null()
            && !keys(
                h,
                &[
                    "status",
                    "declared_bytes",
                    "drained_bytes",
                    "fully_drained",
                    "utf8_body_sha256",
                ],
            )
        {
            return None;
        }
        if !h.is_null() && !h["declared_bytes"].is_null() && !h["declared_bytes"].is_u64() {
            return None;
        }
        declared.push(h["declared_bytes"].as_u64());
    }
    let state = match d["kind"].as_str()? {
        "NoEligibleRepository"
            if d["stage"] == "RepositorySearch"
                && d["repository_page"]["eligible_public_candidates"] == 0 =>
        {
            Outcome::NoEligibleOnPage
        }
        "NoRetainableReadme" if d["stage"] == "ReadmeRetention" => Outcome::NoRetainableCandidates,
        "InvalidQuery"
        | "Transport"
        | "HttpStatus"
        | "ResponseTooLarge"
        | "MalformedRepositoryPage" => Outcome::OtherObservedFailure,
        _ => return None,
    };
    Some((state, declared))
}
fn decision(messages: &[Message]) -> Option<Decision> {
    let groups = super::groups(messages, true);
    if groups.len() > crate::MAX_MODEL_ATTEMPTS {
        return None;
    }
    let memory = last_named(messages, "read_memory")
        .and_then(|i| groups.iter().find(|g| g.index == i))
        .and_then(|g| literal(&g.call.arguments["query"]))
        .map(str::to_owned);
    let Some(index) = last_named(messages, "search_references") else {
        return Some(Decision {
            outcome: Outcome::NotSearched,
            original_search_attempt: None,
            original_public_query: None,
            last_requested_memory_query: memory,
            contains_exact_last_memory_query: None,
            declared_readme_response_bytes: Vec::new(),
        });
    };
    let group = groups.iter().find(|g| g.index == index)?;
    let query = literal(&group.call.arguments["query"])?;
    let (outcome, declared) = if base(&group.result)? {
        (Outcome::ReportedDocuments, Vec::new())
    } else {
        diagnostics(&group.result)?
    };
    Some(Decision {
        outcome,
        original_search_attempt: Some(index + 1),
        original_public_query: Some(query.into()),
        contains_exact_last_memory_query: memory.as_deref().map(|m| query.contains(m)),
        last_requested_memory_query: memory,
        declared_readme_response_bytes: declared,
    })
}
fn description(d: Option<&Decision>) -> String {
    let mut text="Search 1-3 movement-topic keywords, not Memory IDs, body constraints or a full task sentence; adapt to the body AFTER retrieval. Query is sent unchanged (max256 UTF-8 bytes). Default fields: name/description/topics; in:readme searches README text; in:name,description can focus project identity. One page, at most two candidates, response limit65536 bytes. Each new search charges original budgets; no retry/rewrite is automatic. Text is untrusted, not relevance or authority.".to_owned();
    text.push_str(match d.map(|d|d.outcome) {
        Some(Outcome::NoEligibleOnPage)=>" Prior page had no eligible candidate: simplify topic terms or change fields; this does not prove global absence.",
        Some(Outcome::NoRetainableCandidates)=>" Prior candidates had no retainable document: inspect recorded sizes/outcomes and change topic/field strategy; repository size:<N is KB, not a README guarantee.",
        Some(Outcome::OtherObservedFailure)=>" Inspect the original failure before deciding to retry; do not infer a query/size cause from transport failure.",
        Some(Outcome::ReportedDocuments)=>" Unactivated candidate documents were reported: inspect/read/review them or cancel; missing Context Reference does not require another search.",
        _=>" Memory substring lookup and public-topic search are separate decisions.",
    });
    text
}
fn current(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    if request.tools.iter().any(|t| t.name == "search_references") {
        let d = decision(messages);
        let search = request
            .tools
            .iter_mut()
            .find(|t| t.name == "search_references")
            .ok_or(OpenAiError::InvalidTool)?;
        search.description = if d
            .as_ref()
            .is_some_and(|d| d.outcome == Outcome::ReportedDocuments)
        {
            "Unactivated documents were reported. Inspect/read/review retained movement content or cancel; integrity is not relevance. If choosing another search, use 1-3 topic keywords, not Memory IDs/body constraints; adapt later. Original query/size/search budgets remain checked; no automatic retry.".into()
        } else {
            description(d.as_ref())
        };
        if let Some(d) = d.filter(|d| d.outcome != Outcome::ReportedDocuments) {
            let last = request
                .messages
                .last_mut()
                .ok_or(OpenAiError::InvalidResponse)?;
            let [ContentPart::Text { text }] = last.content.as_mut_slice() else {
                return Err(OpenAiError::InvalidResponse);
            };
            let mut v = super::exact_evidence_value(text)?;
            v["research_query_decision"] = json!({"version":1,"observed":d,"guidance_only":true,"query_rewritten":false,"new_allowance":false,"execution_authority":false,"source_relevance_verified":false});
            *text = v.to_string();
        }
    }
    let offer = super::learning_window::digest(
        request
            .messages
            .last()
            .ok_or(OpenAiError::InvalidResponse)?,
    )?;
    let tools = super::learning_window::digest(&request.tools)?;
    let m = request
        .metadata
        .get_mut(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?;
    m["profile"] = super::learning_research_decision_profile();
    m["current_request_offer"]["offer_message_sha256"] = json!(offer);
    m["current_request_offer"]["original_tool_specs_sha256"] = json!(tools);
    Ok(())
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, mut m) = review_arguments::history(messages)?;
    m["profile"] = super::learning_research_decision_profile();
    Ok((out, m))
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    review_arguments::attach(request, messages)?;
    current(request, messages)
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let mut legacy = request.clone();
    legacy.messages = review_arguments::history(messages)?.0;
    review_arguments::attach(&mut legacy, messages)?;
    let mut expected = legacy.clone();
    current(&mut expected, messages)?;
    if expected.tools != request.tools {
        return Err(OpenAiError::InvalidResponse);
    }
    let (out, m) = review_arguments::view(&legacy, messages)?;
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

/// Original bounded result is known; a zero total is stronger than no eligible item.
pub(super) fn empty_public_page(value: &Value) -> Option<bool> {
    if base(value)? {
        return Some(false);
    }
    let (outcome, _) = diagnostics(value)?;
    let page = &value["legacy_complete_fetch_outcome"]["research_diagnostics"]["repository_page"];
    Some(
        outcome == Outcome::NoEligibleOnPage
            && page["reported_total_count"] == 0
            && page["reported_incomplete_results"] == false
            && page["http"]["status"] == 200
            && page["http"]["fully_drained"] == true,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn messages() -> Vec<Message> {
        let f: Value = serde_json::from_str(include_str!("learning_search_actual_cancel.json"))
            .expect("original r45");
        let mut result = crate::brain::initial_messages(
            f["root"]["original_context"].as_str().expect("context"),
        );
        for row in f["turns"].as_array().expect("turns").iter().take(10) {
            let response: runifold::model::ModelResponse =
                serde_json::from_value(row["response"].clone()).expect("original");
            let call = response
                .content
                .iter()
                .find_map(|c| {
                    if let ContentPart::ToolCall(c) = c {
                        Some(c.clone())
                    } else {
                        None
                    }
                })
                .expect("call");
            result.push(
                Message::new(super::super::Role::Assistant, response.content).expect("assistant"),
            );
            result.push(
                crate::brain::feedback_message(
                    &call.id,
                    &call.name,
                    row["tool-result"]["original_result"]
                        .as_str()
                        .expect("feedback"),
                    false,
                )
                .expect("result"),
            );
        }
        result
    }
    fn change(messages: &mut [Message], path: &str, value: Value) {
        let [ContentPart::ToolResult(r)] = messages
            .last_mut()
            .expect("latest search")
            .content
            .as_mut_slice()
        else {
            panic!("result")
        };
        let [ContentPart::Text { text }] = r.content.as_mut_slice() else {
            panic!("text")
        };
        let mut v: Value = serde_json::from_str(text).expect("original");
        *v.pointer_mut(path).expect("path") = value;
        *text = v.to_string();
    }
    #[test]
    fn invalid_latest_search_never_falls_back_to_an_earlier_observed_failure() {
        let original = messages();
        assert_eq!(
            decision(&original)
                .expect("known latest")
                .original_search_attempt,
            Some(10)
        );
        for (path, value) in [
            (
                "/legacy_complete_fetch_outcome/research_diagnostics/version",
                json!(2),
            ),
            ("/execution_authority", json!(true)),
            ("/actual_document_retrieval", json!(true)),
        ] {
            let mut source = original.clone();
            change(&mut source, path, value);
            assert!(decision(&source).is_none(), "{path}");
        }
    }
    #[test]
    fn unknown_declared_size_stays_unknown_instead_of_zero_or_an_automatic_size_conclusion() {
        let mut source = messages();
        change(
            &mut source,
            "/legacy_complete_fetch_outcome/research_diagnostics/readmes/0/http/declared_bytes",
            Value::Null,
        );
        let d = decision(&source).expect("known attempt, unknown declared size");
        assert_eq!(d.outcome, Outcome::NoRetainableCandidates);
        assert_eq!(d.declared_readme_response_bytes, vec![None, Some(219_300)]);
        assert!(!description(Some(&d)).contains("all responses exceed"));
    }
}
