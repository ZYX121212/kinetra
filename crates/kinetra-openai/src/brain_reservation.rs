//! Versioned token reservations; complete request bytes remain a separate capacity gate.
use crate::{BrainRecord, BrainRecordError, MAX_INPUT_TOKENS, MAX_OUTPUT_TOKENS};
use runifold::model::ModelRequest;
use serde_json::{Value, json};

pub(crate) const fn current_tokens() -> u64 {
    MAX_INPUT_TOKENS + MAX_OUTPUT_TOKENS
}
pub(crate) fn profile() -> Value {
    json!({"version":1,"method":"per-response-token-limits-v1",
        "max_reported_input_tokens":MAX_INPUT_TOKENS,"max_output_tokens":MAX_OUTPUT_TOKENS,
        "reserved_tokens_per_admission":current_tokens()})
}
pub(crate) fn request_record() -> Value {
    json!({"profile":profile(),"tokens":current_tokens()})
}
// Missing profile means original byte+output accounting, not upgraded old evidence.
pub(crate) fn validate_root(root: &BrainRecord) -> Result<bool, BrainRecordError> {
    match root.payload().get("reservation_profile") {
        None => Ok(false),
        Some(value) if *value == profile() => Ok(true),
        Some(_) => Err(BrainRecordError::Binding),
    }
}
pub(crate) fn verify(
    root: &BrainRecord,
    original: &BrainRecord,
    request: &ModelRequest,
) -> Result<u64, BrainRecordError> {
    if validate_root(root)? {
        if original.payload().get("reservation") != Some(&request_record()) {
            return Err(BrainRecordError::Binding);
        }
        return Ok(current_tokens());
    }
    if original.payload().get("reservation").is_some() {
        return Err(BrainRecordError::Binding);
    }
    let bytes = u64::try_from(
        serde_json::to_vec(request)
            .map_err(BrainRecordError::Json)?
            .len(),
    )
    .map_err(|_| BrainRecordError::Capacity)?;
    bytes
        .checked_add(MAX_OUTPUT_TOKENS)
        .ok_or(BrainRecordError::Capacity)
}
