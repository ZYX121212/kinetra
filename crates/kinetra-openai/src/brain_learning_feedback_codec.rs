//! Reversible columnar timing data. Originals remain in the closed model journal.
use super::{OpenAiError, Value, digest, json};
const FIELDS: [&str; 7] = [
    "available_transit_ms",
    "cue_index",
    "minimum_angular_ms",
    "minimum_linear_ms",
    "necessary_transit_ms",
    "previous_release_ms",
    "strictly_after_previous_release",
];
fn keys(v: &Value, fields: &[&str]) -> bool {
    crate::learning_context_feedback::keys(v, fields).is_ok()
}
fn bounded(v: &Value) -> Result<(), OpenAiError> {
    if serde_json::to_vec(v).map_err(OpenAiError::Json)?.len() > crate::MAX_CONTEXT_BYTES {
        return Err(OpenAiError::Capacity);
    }
    Ok(())
}
fn rows_valid(rows: &[Value]) -> bool {
    (1..=6).contains(&rows.len())
        && rows.iter().enumerate().all(|(i, row)| {
            let Some(a) = row.as_array() else {
                return false;
            };
            a.len() == FIELDS.len()
                && (a[0].is_null() || a[0].as_u64().is_some())
                && a[1].as_u64() == Some(i as u64)
                && a[2..5]
                    .iter()
                    .all(|n| n.as_f64().is_some_and(|v| v.is_finite() && v >= 0.0))
                && a[5].as_u64().is_some()
                && a[6].is_boolean()
        })
}
fn eligible(original: &Value) -> bool {
    keys(
        original,
        &[
            "candidate_feasibility",
            "candidate_timing",
            "executed",
            "proposal_rejected",
            "reason",
            "status",
            "task_completed",
        ],
    ) && original["executed"] == false
        && original["proposal_rejected"] == true
        && original["task_completed"] == false
        && original["reason"].is_string()
        && original["candidate_timing"]["rule"].is_string()
        && original["candidate_feasibility"]["rule"].is_string()
        && original["candidate_feasibility"]["execution_authority"] == false
        && original["candidate_feasibility"]["necessary_not_sufficient"] == true
        && original["candidate_feasibility"]["trial_required"] == true
        && original["candidate_timing"]["profile"] == "planar-necessary-timing-v1"
        && original["candidate_timing"]["execution_authority"] == false
        && original["candidate_timing"]["necessary_not_sufficient"] == true
        && original["candidate_timing"]["trial_required"] == true
}
pub(super) fn compact(original: &Value) -> Result<Value, OpenAiError> {
    compact_with(original, None)
}
pub(super) fn compact_with(
    original: &Value,
    source: Option<(usize, &Value)>,
) -> Result<Value, OpenAiError> {
    bounded(original)?;
    if let Some((_, prior)) = source {
        bounded(prior)?;
    }
    if !eligible(original) {
        return Ok(original.clone());
    }
    let Some(segments) = original["candidate_timing"]["segments"].as_array() else {
        return Ok(original.clone());
    };
    if !(1..=6).contains(&segments.len()) || segments.iter().any(|s| !keys(s, &FIELDS)) {
        return Ok(original.clone());
    }
    let rows: Vec<Value> = segments
        .iter()
        .map(|s| Value::Array(FIELDS.iter().map(|k| s[*k].clone()).collect()))
        .collect();
    if !rows_valid(&rows) {
        return Ok(original.clone());
    }
    let mut value = original.clone();
    value["candidate_timing"]["segments"] = json!({"columns":FIELDS,"rows":rows});
    if let Some((turn, prior)) = source {
        for kind in ["candidate_timing", "candidate_feasibility"] {
            if eligible(prior)
                && original[kind]["rule"].is_string()
                && original[kind]["rule"] == prior[kind]["rule"]
            {
                value[kind]["rule"] =
                    json!({"from_candidate_turn":turn,"field":format!("{kind}.rule")});
            }
        }
    }

    let packed = json!({"tool_result_projection":"learning-candidate-feedback-lossless-v1","historical_only":true,"execution_authority":false,"original_result_sha256":digest(original)?,"value":value});
    if serde_json::to_vec(&packed)
        .map_err(OpenAiError::Json)?
        .len()
        >= serde_json::to_vec(original)
            .map_err(OpenAiError::Json)?
            .len()
    {
        return Ok(original.clone());
    }
    bounded(&packed)?;
    Ok(packed)
}
pub(super) fn expand(packed: &Value) -> Result<Value, OpenAiError> {
    expand_with(packed, None)
}
pub(super) fn expand_with(
    packed: &Value,
    source: Option<(usize, &Value)>,
) -> Result<Value, OpenAiError> {
    bounded(packed)?;
    if let Some((_, prior)) = source {
        bounded(prior)?;
    }
    if !keys(
        packed,
        &[
            "tool_result_projection",
            "historical_only",
            "execution_authority",
            "original_result_sha256",
            "value",
        ],
    ) || packed["tool_result_projection"] != "learning-candidate-feedback-lossless-v1"
        || packed["historical_only"] != true
        || packed["execution_authority"] != false
    {
        return Err(OpenAiError::InvalidResponse);
    }
    let table = &packed["value"]["candidate_timing"]["segments"];
    if !keys(table, &["columns", "rows"]) || table["columns"] != json!(FIELDS) {
        return Err(OpenAiError::InvalidResponse);
    }
    let rows = table["rows"]
        .as_array()
        .ok_or(OpenAiError::InvalidResponse)?;
    if !rows_valid(rows) {
        return Err(OpenAiError::InvalidResponse);
    }
    let segments: Vec<Value> = rows
        .iter()
        .map(|row| {
            Value::Object(
                FIELDS
                    .iter()
                    .zip(row.as_array().expect("validated row"))
                    .map(|(k, v)| ((*k).into(), v.clone()))
                    .collect(),
            )
        })
        .collect();
    let mut original = packed["value"].clone();
    original["candidate_timing"]["segments"] = json!(segments);
    for kind in ["candidate_timing", "candidate_feasibility"] {
        let reference = &original[kind]["rule"];
        if reference.is_object() {
            let (turn, prior) = source.ok_or(OpenAiError::InvalidResponse)?;
            if !eligible(prior)
                || !keys(reference, &["from_candidate_turn", "field"])
                || reference["from_candidate_turn"] != json!(turn)
                || reference["field"] != format!("{kind}.rule")
                || !prior[kind]["rule"].is_string()
            {
                return Err(OpenAiError::InvalidResponse);
            }
            original[kind]["rule"] = prior[kind]["rule"].clone();
        }
    }

    bounded(&original)?;
    if digest(&original)? != packed["original_result_sha256"]
        || compact_with(&original, source)? != *packed
    {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok(original)
}
