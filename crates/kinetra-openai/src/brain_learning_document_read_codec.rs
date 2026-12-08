//! Exact current-read snapshot elision; literal source bytes live in one bounded span.
use super::{OpenAiError, Value, json};
const TAG: &str = "exact-paid-document-window-v1";
const FIXED: [(&str, bool); 10] = [
    ("available", true),
    ("execution_authority", false),
    ("historical_only", true),
    ("model_delivery_verified", false),
    ("observation_refreshed", false),
    ("reference_activated", false),
    ("selected_task_association_only", true),
    ("semantic_relevance_verified", false),
    ("source_authenticated", false),
    ("wall_expiry_independently_verified", false),
];
fn metadata(frame: &Value, handle: &Value) -> Option<Value> {
    frame["entries"]
        .as_array()?
        .iter()
        .filter(|e| e["result"]["research_source_catalog"] == "paid-review-source-owners-v1")
        .flat_map(|e| e["result"]["sources"].as_array().into_iter().flatten())
        .find(|s| s["metadata"]["handle"] == *handle)
        .map(|s| s["metadata"].clone())
}
fn span(frame: &Value, handle: &Value, from: u64, until: u64) -> Option<String> {
    let retained = frame["read_coverage"]
        .as_array()?
        .iter()
        .find(|v| v["research_document_progress"] == "bounded-source-reading-v1")?
        .get("retained_text")?;
    if retained["document_handle"] != *handle {
        return None;
    }
    let start = retained["offset"].as_u64()?;
    let a = usize::try_from(from.checked_sub(start)?).ok()?;
    let b = usize::try_from(until.checked_sub(start)?).ok()?;
    retained["content_utf8"]
        .as_str()?
        .get(a..b)
        .map(str::to_owned)
}
pub(super) fn pack(value: &Value, frame: &Value) -> Option<Value> {
    let fields = [
        "available",
        "caller_observed_roundtrip_nanos",
        "document_metadata",
        "execution_authority",
        "historical_only",
        "model_delivery_verified",
        "observation_refreshed",
        "original_reservation_sha256",
        "research_reservation_parts_v1",
        "query_ordinal",
        "reference_activated",
        "refusal",
        "research_read_projection",
        "selected_task_association_only",
        "selection",
        "semantic_relevance_verified",
        "slice",
        "source_authenticated",
        "status",
        "wall_expiry_independently_verified",
    ];
    if crate::learning_context_feedback::keys(value, &fields).is_err()
        || FIXED.iter().any(|(k, v)| value[k] != *v)
        || value["refusal"] != Value::Null
        || value["research_read_projection"] != "learning-research-document-read-v1"
    {
        return None;
    }
    let mut packed = value.clone();
    let map = packed.as_object_mut()?;
    for (key, _) in FIXED {
        map.remove(key);
    }
    map.remove("refusal");
    map.remove("research_read_projection");
    packed["research_window"] = json!(TAG);
    packed["original_selected_sha256"] = json!(super::super::learning_window::digest(value).ok()?);
    let handle = &value["selection"]["document_handle"];
    if metadata(frame, handle).as_ref() == Some(&value["document_metadata"]) {
        packed.as_object_mut()?.remove("document_metadata");
        packed["document_metadata_from_catalog"] = handle.clone();
    }
    let part = &value["slice"];
    if let Some(text) = span(
        frame,
        handle,
        part["offset"].as_u64()?,
        part["next_offset"].as_u64()?,
    ) && part["content_utf8"] == text
    {
        packed["slice"].as_object_mut()?.remove("content_utf8");
        packed["slice"]["content_from_retained_text"] = json!(true);
    }
    (restore(&packed, frame).ok().as_ref() == Some(value)).then_some(packed)
}
pub(super) fn restore(value: &Value, frame: &Value) -> Result<Value, OpenAiError> {
    if value["research_window"] != TAG {
        return Ok(value.clone());
    }
    let mut out = value.clone();
    let expected = out["original_selected_sha256"].clone();
    let map = out.as_object_mut().ok_or(OpenAiError::InvalidResponse)?;
    map.remove("research_window");
    map.remove("original_selected_sha256");
    for (key, v) in FIXED {
        if map.insert(key.into(), json!(v)).is_some() {
            return Err(OpenAiError::InvalidResponse);
        }
    }
    if map.insert("refusal".into(), Value::Null).is_some()
        || map
            .insert(
                "research_read_projection".into(),
                json!("learning-research-document-read-v1"),
            )
            .is_some()
    {
        return Err(OpenAiError::InvalidResponse);
    }
    if let Some(handle) = out.get("document_metadata_from_catalog").cloned() {
        if out.get("document_metadata").is_some() || handle != out["selection"]["document_handle"] {
            return Err(OpenAiError::InvalidResponse);
        }
        out["document_metadata"] = metadata(frame, &handle).ok_or(OpenAiError::InvalidResponse)?;
        out.as_object_mut()
            .ok_or(OpenAiError::InvalidResponse)?
            .remove("document_metadata_from_catalog");
    }
    if out["slice"].get("content_from_retained_text").is_some() {
        if out["slice"]["content_from_retained_text"] != true
            || out["slice"].get("content_utf8").is_some()
        {
            return Err(OpenAiError::InvalidResponse);
        }
        out["slice"]["content_utf8"] = json!(
            span(
                frame,
                &out["selection"]["document_handle"],
                out["slice"]["offset"]
                    .as_u64()
                    .ok_or(OpenAiError::InvalidResponse)?,
                out["slice"]["next_offset"]
                    .as_u64()
                    .ok_or(OpenAiError::InvalidResponse)?
            )
            .ok_or(OpenAiError::InvalidResponse)?
        );
        out["slice"]
            .as_object_mut()
            .ok_or(OpenAiError::InvalidResponse)?
            .remove("content_from_retained_text");
    }
    if super::super::learning_window::digest(&out)? != expected {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (Value, Value) {
        let fixture: Value =
            serde_json::from_str(include_str!("learning_reading_actual_loop.json"))
                .expect("original task");
        let mut value: Value = serde_json::from_str(
            fixture["turns"][12]["tool-result"]["original_result"]
                .as_str()
                .expect("read"),
        )
        .expect("value");
        super::super::super::research_window::receipt(&mut value)
            .expect("old exact reservation representation");
        let mut body = String::new();
        for i in [10, 11, 12] {
            let v: Value = serde_json::from_str(
                fixture["turns"][i]["tool-result"]["original_result"]
                    .as_str()
                    .expect("paid original"),
            )
            .expect("value");
            body.push_str(v["slice"]["content_utf8"].as_str().expect("body"));
        }
        let frame = json!({"entries":[{"result":{"research_source_catalog":"paid-review-source-owners-v1","sources":[{"metadata":value["document_metadata"]}]}}],
            "read_coverage":[{"research_document_progress":"bounded-source-reading-v1","retained_text":{"document_handle":value["selection"]["document_handle"],"offset":0,"content_utf8":body}}]});
        (value, frame)
    }
    #[test]
    fn exact_snapshot_resolves_literal_window_and_metadata_without_duplicate_source_bytes() {
        let (value, frame) = fixture();
        let packed = pack(&value, &frame).expect("known original shape");
        assert!(packed.get("document_metadata").is_none());
        assert!(packed["slice"].get("content_utf8").is_none());
        assert_eq!(restore(&packed, &frame).expect("exact inverse"), value);
        assert!(
            serde_json::to_vec(&packed).expect("packed").len()
                < serde_json::to_vec(&value).expect("original").len()
        );
    }
    #[test]
    fn changed_retained_text_metadata_and_positive_or_unknown_snapshot_fields_are_refused() {
        let (value, frame) = fixture();
        let packed = pack(&value, &frame).expect("original snapshot");
        let mut changed = frame.clone();
        let mut text = changed["read_coverage"][0]["retained_text"]["content_utf8"]
            .as_str()
            .expect("literal")
            .to_owned();
        text.replace_range(2048..2049, "Z");
        changed["read_coverage"][0]["retained_text"]["content_utf8"] = json!(text);
        assert!(restore(&packed, &changed).is_err());
        let mut changed = frame;
        changed["entries"][0]["result"]["sources"][0]["metadata"]["document_bytes"] = json!(2827);
        assert!(restore(&packed, &changed).is_err());
        let mut changed = packed;
        changed["execution_authority"] = json!(true);
        assert!(restore(&changed, &fixture().1).is_err());
        let mut changed = value;
        changed["future"] = json!(1);
        assert!(pack(&changed, &fixture().1).is_none());
    }
}
