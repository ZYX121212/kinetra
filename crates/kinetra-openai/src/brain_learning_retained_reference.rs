//! Delivered alternatives and one complete Reference body, without access or authority.
use super::{ContentPart, Message, OpenAiError, Value, json, native_selections, shared_metadata};
use runifold::model::ModelRequest;
fn keys(value: &Value, names: &[&str]) -> bool {
    crate::learning_context_feedback::keys(value, names).is_ok()
}
fn owner(preview: &Value, scope: &Value, turn: usize, query: &Value) -> Option<Value> {
    if !keys(
        preview,
        &[
            "archive",
            "complete_document_in_model",
            "execution_authority",
            "metadata",
            "preview",
            "reference_activated",
            "source_authenticated",
        ],
    ) || [
        "complete_document_in_model",
        "execution_authority",
        "reference_activated",
        "source_authenticated",
    ]
    .iter()
    .any(|k| preview[k] != false)
    {
        return None;
    }
    let a = &preview["archive"];
    let m = &preview["metadata"];
    let p = &preview["preview"];
    if !keys(
        a,
        &[
            "candidate_index",
            "file",
            "model_attempt",
            "pin_file",
            "pin_sha256",
            "selected_task_association_only",
            "session_id",
            "task_id",
        ],
    ) || !keys(
        p,
        &[
            "content_sha256",
            "content_utf8",
            "document_bytes",
            "document_handle",
            "next_offset",
            "offset",
            "reaches_end",
            "returned_bytes",
        ],
    ) || a["model_attempt"] != turn + 1
        || a["task_id"] != scope["task_id"]
        || a["session_id"] != scope["session_id"]
        || a["selected_task_association_only"] != true
        || m["version"] != 1
        || m["retention"] != "Complete"
        || m["evidence"] != "HistoricalUntrustedText"
        || m["execution_authority"] != "None"
        || m["task_binding"] != "CallerMustBind"
        || m["query"] != *query
        || m["fetched_at_unix_millis"].as_u64().is_none_or(|n| n == 0)
        || m["document_bytes"]
            .as_u64()
            .is_none_or(|n| !(4097..=65536).contains(&n))
        || m["source_url"].as_str().is_none_or(|s| {
            s.len() > 512
                || !s.starts_with("https://api.github.com/repos/")
                || !s.ends_with("/readme")
        })
        || p["document_handle"] != m["handle"]
        || p["document_bytes"] != m["document_bytes"]
        || p["content_sha256"] != m["content_sha256"]
        || p["offset"] != 0
        || p["reaches_end"] != false
    {
        return None;
    }
    let text = p["content_utf8"].as_str()?;
    if text.len() > 512 || p["returned_bytes"] != text.len() || p["next_offset"] != text.len() {
        return None;
    }
    if !metadata_identity(m) {
        return None;
    }
    let selection:kinetra_protocol::LearningResearchRead=serde_json::from_value(json!({"document_handle":m["handle"],"source_attempt":a["model_attempt"],"candidate_index":a["candidate_index"],"pin_sha256":a["pin_sha256"],"offset":0,"maximum_bytes":512})).ok()?;
    let index = selection.candidate_index();
    if a["file"] != format!("research-{:02}-candidate-{index}.utf8", turn + 1)
        || a["pin_file"] != format!("research-{:02}-candidate-{index}.pin.json", turn + 1)
    {
        return None;
    }
    Some(
        json!({"document_handle":m["handle"],"source_attempt":a["model_attempt"],"candidate_index":a["candidate_index"],"pin_sha256":a["pin_sha256"],"source_bytes":m["document_bytes"],"source_url":m["source_url"],"fetched_at_unix_millis":m["fetched_at_unix_millis"]}),
    )
}
fn inspection(value: &Value, scope: &Value, turn: usize, query: &Value) -> Option<Value> {
    if !keys(
        value,
        &[
            "candidate_previews",
            "complete_documents_in_model",
            "execution_authority",
            "instruction",
            "reference_activated",
            "version",
        ],
    ) || value["version"] != 1
        || value["complete_documents_in_model"] != false
        || value["execution_authority"] != false
        || value["reference_activated"] != false
        || value["instruction"].as_str().is_none_or(|s| s.len() > 1024)
    {
        return None;
    }
    let previews = value["candidate_previews"].as_array()?;
    if previews.len() > 2 {
        return None;
    }
    let owners = previews
        .iter()
        .map(|p| owner(p, scope, turn, query))
        .collect::<Option<Vec<_>>>()?;
    if owners.iter().enumerate().any(|(i, o)| {
        owners[..i]
            .iter()
            .any(|p| p["candidate_index"] == o["candidate_index"])
    }) {
        return None;
    }

    Some(
        json!({"encoding":"already-delivered-untrusted-alternatives-v1","original_inspection_sha256":super::learning_window::digest(value).ok()?,"owners":owners,"reference_activated":false,"execution_authority":false,"current_access_granted":false}),
    )
}
fn catalog(entry: &mut Value, messages: &[Message]) -> Result<bool, OpenAiError> {
    if entry["proposed_function"] != "search_references" {
        return Ok(false);
    }
    let turn = usize::try_from(entry["turn"].as_u64().ok_or(OpenAiError::InvalidResponse)?)
        .map_err(|_| OpenAiError::Capacity)?;
    if turn + 1 >= messages.len().saturating_sub(2) / 2 {
        return Ok(false);
    }
    let groups = super::groups(messages, true);
    let Some(original) = groups
        .iter()
        .find(|g| g.index == turn && g.call.id == entry["call_id"])
    else {
        return Err(OpenAiError::InvalidResponse);
    };
    let v = &original.result;
    if !keys(
        v,
        &[
            "reference",
            "reference_id",
            "reference_retained",
            "rejected_source_inspection",
            "status",
        ],
    ) || v["reference_retained"] != true
        || v["reference_id"] != v["reference"]["digest"]
        || entry["result"] != *v
    {
        return Ok(false);
    }
    let Ok(reference) = serde_json::from_value::<kinetra_protocol::FetchedLearningReference>(
        v["reference"].clone(),
    ) else {
        return Ok(false);
    };
    if reference.validate().is_err() {
        return Ok(false);
    }
    let Some(context) = native_selections::context(messages) else {
        return Ok(false);
    };
    let Some(capture) = groups.iter().rev().find(|g| {
        g.call.name == "read_context"
            && g.index > turn
            && g.result["original_wire_sha256"] == context["original_wire_sha256"]
    }) else {
        return Ok(false);
    };
    if !capture.result["source_materials"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|m| {
            m["kind"] == "Reference"
                && m["document_json"]
                    .as_str()
                    .and_then(|s| super::exact_evidence_value(s).ok())
                    .as_ref()
                    == Some(&v["reference"])
        })
    {
        return Ok(false);
    }
    let Some(value) = inspection(
        &v["rejected_source_inspection"],
        &context["original_scope"],
        turn,
        &original.call.arguments["query"],
    ) else {
        return Ok(false);
    };
    entry["result"]["rejected_source_inspection"] = value;
    Ok(true)
}
fn content(entry: &mut Value, coverage: &Value) -> bool {
    if entry["proposed_function"] != "search_references"
        || entry["result"]["reference_retained"] != true
    {
        return false;
    }
    let reference = entry["result"]["reference"].clone();
    let Ok(checked) =
        serde_json::from_value::<kinetra_protocol::FetchedLearningReference>(reference.clone())
    else {
        return false;
    };
    if checked.validate().is_err() || entry["result"]["reference_id"] != reference["digest"] {
        return false;
    }
    let complete = coverage
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["reading_progress"] == "recorded-reference-byte-ranges-v1")
        .flat_map(|p| p["sources"].as_array().into_iter().flatten())
        .any(|s| {
            s["retained_record_ranges_complete"] == true
                && s["reference_text_included"] == true
                && s["reference_id"] == reference["digest"]
                && s["retained_reference_text"] == reference["content"]
                && s["retained_reference_source_url"] == reference["source_url"]
                && s["original_reference_truncated"] == reference["truncated"]
        });
    if !complete {
        return false;
    }
    let target = &mut entry["result"]["reference"];
    let Some(object) = target.as_object_mut() else {
        return false;
    };
    object.remove("content");
    target["reference_projection"] = json!("complete-reading-progress-content-v1");
    target["content_location"] =
        json!("reading_progress.sources with this digest as reference_id; retained_reference_text");
    target["content_included"] = json!(false);
    true
}
fn project(
    mut output: Vec<Message>,
    mut manifest: Value,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let [ContentPart::Text { text }] = output
        .get_mut(2)
        .ok_or(OpenAiError::InvalidResponse)?
        .content
        .as_mut_slice()
    else {
        return Err(OpenAiError::InvalidResponse);
    };
    let mut data = shared_metadata::expand_frame(&super::exact_evidence_value(text)?)?;
    let coverage = data["read_coverage"].clone();
    for (index, entry) in data["entries"]
        .as_array_mut()
        .ok_or(OpenAiError::InvalidResponse)?
        .iter_mut()
        .enumerate()
    {
        if entry["encoding"] != "tool-result-v1" {
            continue;
        }
        let changed = catalog(entry, messages)?;
        let changed = content(entry, &coverage) || changed;
        if !changed {
            continue;
        }
        let selected = super::compact_decision_state::restore(entry)?;
        let mut replacement = super::decision_state::entry::pack(&selected)?;
        for field in ["turn", "call_id", "proposed_function", "proposed_arguments"] {
            replacement[field] = entry[field].clone();
        }
        manifest["decision_entry_integrity"][index] =
            super::compact_decision_state::compact(&mut replacement)?;
        *entry = replacement;
    }
    *text = serde_json::to_string(&data).map_err(OpenAiError::Json)?;
    let (output, mut manifest) = shared_metadata::project(output, manifest)?;
    manifest["profile"] = super::learning_retained_reference_profile();
    Ok((output, manifest))
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, m) = native_selections::history(messages)?;
    project(out, m, messages)
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    native_selections::attach(request, messages)?;
    request
        .metadata
        .get_mut(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?["profile"] =
        super::learning_retained_reference_profile();
    Ok(())
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, m) = native_selections::view(request, messages)?;
    project(out, m, messages)
}

pub(super) fn metadata_identity(m: &Value) -> bool {
    if !keys(
        m,
        &[
            "content_sha256",
            "document_bytes",
            "evidence",
            "execution_authority",
            "fetched_at_unix_millis",
            "handle",
            "query",
            "retention",
            "source_url",
            "task_binding",
            "version",
        ],
    ) || m["content_sha256"].as_str().is_none_or(|s| {
        s.len() != 64
            || !s
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }) {
        return false;
    }
    let identity = json!({"version":1,"query":m["query"],"source_url":m["source_url"],"fetched_at_unix_millis":m["fetched_at_unix_millis"],"document_bytes":m["document_bytes"],"content_sha256":m["content_sha256"]});
    let Ok(digest) = super::learning_window::digest(&identity) else {
        return false;
    };
    Some(digest.as_str()) == m["handle"].as_str()
}
