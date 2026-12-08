//! Source-linked research reading view; original outcomes remain in the journal.
use super::{ContentPart, Message, OpenAiError, Value, json, query_contract, shared_metadata};
use runifold::model::ModelRequest;
const RECEIPT: &str = "research_reservation_parts_v1";
const FIXED: [(&str, &str); 2] = [
    (
        "research_read_profile",
        "learning-research-query-reservation-v1",
    ),
    ("reserved", "research_document_query"),
];
const FALSES: [&str; 5] = [
    "document_read",
    "execution_authority",
    "observation_refreshed",
    "reference_activated",
    "source_authenticated",
];
fn value(message: &Message) -> Option<Value> {
    let [ContentPart::ToolResult(result)] = message.content.as_slice() else {
        return None;
    };
    let [ContentPart::Text { text }] = result.content.as_slice() else {
        return None;
    };
    super::exact_evidence_value(text).ok()
}
pub(super) fn receipt(value: &mut Value) -> Result<(), OpenAiError> {
    if value["research_read_projection"] != "learning-research-document-read-v1"
        || value.get(RECEIPT).is_some()
    {
        return Ok(());
    }
    let Some(raw) = value["original_reservation_utf8"].as_str() else {
        return Ok(());
    };
    let (body, newline) = raw.strip_suffix('\n').map_or((raw, false), |s| (s, true));
    let Ok(mut parts) = super::exact_evidence_value(body) else {
        return Ok(());
    };
    let fields = [
        "cause",
        "clock_id",
        "clock_kind",
        "deadline_nanos",
        "document_read",
        "execution_authority",
        "historical_only",
        "observation_refreshed",
        "principal_id",
        "query_ordinal",
        "reference_activated",
        "requested_at_nanos",
        "research_read_profile",
        "reserved",
        "selection",
        "session_id",
        "source_authenticated",
        "status",
        "task_id",
    ];
    if crate::learning_context_feedback::keys(&parts, &fields).is_err()
        || serde_json::to_string(&parts).map_err(OpenAiError::Json)? != body
        || kinetra_protocol::learning_content_digest(raw) != value["original_reservation_sha256"]
        || parts["historical_only"] != true
        || FALSES.iter().any(|k| parts[k] != false)
        || FIXED.iter().any(|(k, v)| parts[k] != *v)
        || ["selection", "status", "query_ordinal"]
            .iter()
            .any(|k| parts[k] != value[k])
    {
        return Ok(());
    }
    let original = value.clone();
    let map = parts.as_object_mut().ok_or(OpenAiError::InvalidResponse)?;
    for key in FALSES
        .iter()
        .copied()
        .chain(FIXED.iter().map(|(k, _)| *k))
        .chain(["historical_only", "selection", "status", "query_ordinal"])
    {
        map.remove(key);
    }
    value
        .as_object_mut()
        .ok_or(OpenAiError::InvalidResponse)?
        .remove("original_reservation_utf8");
    value[RECEIPT] = json!({"parts":parts,"trailing_lf":newline});
    let mut restored = value.clone();
    restore_receipt(&mut restored)?;
    if restored != original {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok(())
}
pub(super) fn restore_receipt(value: &mut Value) -> Result<(), OpenAiError> {
    let Some(encoded) = value.get(RECEIPT).cloned() else {
        return Ok(());
    };
    if value.get("original_reservation_utf8").is_some()
        || value["research_read_projection"] != "learning-research-document-read-v1"
        || encoded.as_object().is_none_or(|o| o.len() != 2)
    {
        return Err(OpenAiError::InvalidResponse);
    }
    let newline = encoded["trailing_lf"]
        .as_bool()
        .ok_or(OpenAiError::InvalidResponse)?;
    let mut parts = encoded["parts"].clone();
    let map = parts.as_object_mut().ok_or(OpenAiError::InvalidResponse)?;
    let expected = [
        "cause",
        "clock_id",
        "clock_kind",
        "deadline_nanos",
        "principal_id",
        "requested_at_nanos",
        "session_id",
        "task_id",
    ];
    crate::learning_context_feedback::keys(&Value::Object(map.clone()), &expected)
        .map_err(|_| OpenAiError::InvalidResponse)?;
    for (key, text) in FIXED {
        map.insert(key.into(), json!(text));
    }
    for key in FALSES {
        map.insert(key.into(), json!(false));
    }
    map.insert("historical_only".into(), json!(true));
    for key in ["selection", "status", "query_ordinal"] {
        map.insert(key.into(), value[key].clone());
    }
    let mut raw = serde_json::to_string(&parts).map_err(OpenAiError::Json)?;
    if newline {
        raw.push('\n');
    }
    if kinetra_protocol::learning_content_digest(&raw) != value["original_reservation_sha256"] {
        return Err(OpenAiError::InvalidResponse);
    }
    value
        .as_object_mut()
        .ok_or(OpenAiError::InvalidResponse)?
        .remove(RECEIPT);
    value["original_reservation_utf8"] = json!(raw);
    Ok(())
}
fn reads(messages: &[Message]) -> Vec<(usize, Value)> {
    messages[2..]
        .chunks_exact(2)
        .enumerate()
        .filter_map(|(turn, pair)| {
            let v = value(&pair[1])?;
            let calls = pair[0]
                .content
                .iter()
                .filter_map(|part| {
                    if let ContentPart::ToolCall(call) = part {
                        Some(call)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            if calls.len() != 1
                || calls[0].name != "read_research_document"
                || calls[0].arguments != v["selection"]
            {
                return None;
            }
            (v["research_read_projection"] == "learning-research-document-read-v1")
                .then_some((turn, v))
        })
        .collect()
}
fn catalog(
    entry: &mut Value,
    reads: &[(usize, Value)],
    messages: &[Message],
) -> Result<(), OpenAiError> {
    if entry["proposed_function"] != "search_references" {
        return Ok(());
    }
    let attempt = entry["turn"].as_u64().ok_or(OpenAiError::InvalidResponse)? + 1;
    let used = reads
        .iter()
        .any(|(_, r)| r["selection"]["source_attempt"] == attempt);
    let v = &entry["result"];
    if !used
        || v["search_failed"] != true
        || v["actual_retrieval"] != false
        || v["research_diagnostics"]["kind"] != "NoRetainableReadme"
    {
        return Ok(());
    }
    let Some(previews) = v["rejected_source_inspection"]["candidate_previews"]
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= 2)
    else {
        return Ok(());
    };
    let mut owners = Vec::with_capacity(previews.len());
    for preview in previews {
        if preview["reference_activated"] != false
            || preview["execution_authority"] != false
            || preview["source_authenticated"] != false
        {
            return Ok(());
        }
        owners.push(json!({"metadata":preview["metadata"],"source_attempt":preview["archive"]["model_attempt"],
            "candidate_index":preview["archive"]["candidate_index"],"pin_sha256":preview["archive"]["pin_sha256"]}));
    }
    let fields = [
        "actual_retrieval",
        "reason",
        "rejected_source_inspection",
        "research_diagnostics",
        "research_recovery",
        "search_failed",
    ];
    if crate::learning_context_feedback::keys(v, &fields).is_err()
        || v["research_diagnostics"]["execution_authority"] != false
        || v["research_diagnostics"]["producer_authenticated"] != false
        || v["research_recovery"]["execution_authority"] != "None"
    {
        return Ok(());
    }
    for (_, read) in reads
        .iter()
        .filter(|(_, r)| r["selection"]["source_attempt"] == attempt)
    {
        let matching = previews
            .iter()
            .filter(|p| {
                p["archive"]["candidate_index"] == read["selection"]["candidate_index"]
                    && p["metadata"]["handle"] == read["selection"]["document_handle"]
                    && p["archive"]["pin_sha256"] == read["selection"]["pin_sha256"]
            })
            .collect::<Vec<_>>();
        if matching.len() != 1
            || (read["available"] == true && read["document_metadata"] != matching[0]["metadata"])
        {
            return Ok(());
        }
    }
    let turn = usize::try_from(attempt - 1).map_err(|_| OpenAiError::Capacity)?;
    let Some(message) = messages.get(3 + turn * 2) else {
        return Ok(());
    };
    let [ContentPart::ToolResult(result)] = message.content.as_slice() else {
        return Ok(());
    };
    let [ContentPart::Text { text: original }] = result.content.as_slice() else {
        return Ok(());
    };
    if super::exact_evidence_value(original).ok().as_ref() != Some(v) {
        return Ok(());
    }
    entry["result"] = json!({"research_source_catalog":"already-delivered-search-source-owners-v1",
        "original_reply_sha256":kinetra_protocol::learning_content_digest(original),"source_attempt":attempt,
        "original_query":entry["proposed_arguments"]["query"],"search_failed":true,"actual_retrieval":false,
        "failure_kind":v["research_diagnostics"]["kind"],"failure_stage":v["research_diagnostics"]["stage"],
        "sources":owners,"reference_activated":false,"execution_authority":false,"source_authenticated":false,
        "historical_only":true,"current_access_granted":false,
        "instruction":"The original complete search/diagnostics/previews were delivered before this paid read and remain in the journal. Owners are historical data, not Reference activation, relevance or permission. Read more through newly charged exact source windows; native arguments use literal values."});
    Ok(())
}
fn project(
    mut out: Vec<Message>,
    mut manifest: Value,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let source_reads = reads(messages);
    let [ContentPart::Text { text }] = out
        .get_mut(2)
        .ok_or(OpenAiError::InvalidResponse)?
        .content
        .as_mut_slice()
    else {
        return Err(OpenAiError::InvalidResponse);
    };
    let mut frame = super::exact_evidence_value(text)?;
    for entry in frame["entries"]
        .as_array_mut()
        .ok_or(OpenAiError::InvalidResponse)?
    {
        catalog(entry, &source_reads, messages)?;
        if let Some(v) = entry.get_mut("result") {
            receipt(v)?;
        }
    }
    if !source_reads.is_empty() {
        let mut documents = Vec::new();
        let mut rows = Vec::with_capacity(source_reads.len());
        let pairs = (messages.len() - 2) / 2;
        for (turn, v) in &source_reads {
            let handle = v["selection"]["document_handle"].clone();
            let index = documents
                .iter()
                .position(|h| *h == handle)
                .unwrap_or_else(|| {
                    documents.push(handle);
                    documents.len() - 1
                });
            rows.push(json!([
                turn,
                v["query_ordinal"],
                index,
                v["selection"]["offset"],
                v["slice"]["next_offset"],
                v["available"],
                turn + 1 < pairs
            ]));
        }
        frame["read_coverage"].as_array_mut().ok_or(OpenAiError::InvalidResponse)?.push(json!({
            "research_windows":"original-paid-read-ranges-v1","documents":documents,"columns":["turn","query","document","offset","next_offset","available","following_accepted_response"],"rows":rows,
            "understanding_verified":false,"reference_activated":false,"current_access_granted":false}));
    }
    *text = serde_json::to_string(&frame).map_err(OpenAiError::Json)?;
    manifest["research_read_view"] = json!({"version":1,"original_journal_retained":true,"complete_source_consumption_verified":false,"reference_activated":false});
    let (out, mut manifest) = shared_metadata::project(out, manifest)?;
    manifest["profile"] = super::learning_evidence_research_window_profile();
    Ok((out, manifest))
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, m) = query_contract::history(messages)?;
    project(out, m, messages)
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, m) = query_contract::view(request, messages)?;
    project(out, m, messages)
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    shared_metadata::attach(request, messages)?;
    request
        .metadata
        .get_mut(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?["profile"] =
        super::learning_evidence_research_window_profile();
    Ok(())
}
pub(super) fn contains(messages: &[Message], expected: &Message) -> bool {
    // Untouched/unknown replies remain exact data even if they happen to use a
    // reserved encoding field. Decode only when a new representation is needed.
    if shared_metadata::contains(messages, expected) {
        return true;
    }
    messages.iter().any(|message| {
        let [ContentPart::Text { text }] = message.content.as_slice() else {
            return false;
        };
        let Ok(packed) = super::exact_evidence_value(text) else {
            return false;
        };
        let Ok(mut frame) = shared_metadata::expand_frame(&packed) else {
            return false;
        };
        let Some(entries) = frame["entries"].as_array_mut() else {
            return false;
        };
        for entry in entries {
            if let Some(v) = entry.get_mut("result")
                && restore_receipt(v).is_err()
            {
                return false;
            }
        }
        let Ok(text) = serde_json::to_string(&frame) else {
            return false;
        };
        super::compact_decision_state::contains(&[Message::user(text)], expected)
    })
}
