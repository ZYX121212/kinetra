//! Versioned candidate estimate over the complete normalized request; not a tokenizer.
use crate::{
    BrainRecord, BrainRecordError, MAX_CONTEXT_BYTES, MAX_INPUT_TOKENS, MAX_OUTPUT_TOKENS,
    OpenAiError,
};
use runifold::model::ModelRequest;
use serde_json::{Value, json};

pub(crate) fn profile() -> Value {
    json!({"version":1,"method":"normalized-json-ascii-quarter-utf8-third-v1",
        "max_estimated_input_tokens":MAX_INPUT_TOKENS,"max_reported_input_tokens":MAX_INPUT_TOKENS,
        "max_output_tokens":MAX_OUTPUT_TOKENS})
}
#[derive(Clone, Copy)]
struct Estimate {
    bytes: u64,
    tokens: u64,
}
impl Estimate {
    fn from_serialized(input: &[u8]) -> Result<Self, OpenAiError> {
        if input.len() > MAX_CONTEXT_BYTES {
            return Err(OpenAiError::Capacity);
        }
        let bytes = u64::try_from(input.len()).map_err(|_| OpenAiError::Capacity)?;
        let ascii = u64::try_from(input.iter().filter(|b| b.is_ascii()).count())
            .map_err(|_| OpenAiError::Capacity)?;
        let tokens = ascii
            .div_ceil(4)
            .checked_add((bytes - ascii).div_ceil(3))
            .ok_or(OpenAiError::Capacity)?;
        if tokens > MAX_INPUT_TOKENS {
            return Err(OpenAiError::Capacity);
        }
        Ok(Self { bytes, tokens })
    }
    fn record(self) -> Value {
        json!({"profile":profile(),"normalized_request_bytes":self.bytes,"estimated_input_tokens":self.tokens})
    }
}
pub(crate) fn request_record(request: &ModelRequest) -> Result<Value, OpenAiError> {
    Ok(
        Estimate::from_serialized(&serde_json::to_vec(request).map_err(OpenAiError::Json)?)?
            .record(),
    )
}
pub(crate) fn recorded_profile(root: &BrainRecord) -> Result<bool, BrainRecordError> {
    match root.payload().get("input_budget_profile") {
        None => Ok(false),
        Some(value) if *value == profile() => Ok(true),
        Some(_) => Err(BrainRecordError::Binding),
    }
}
pub(crate) fn verify(
    root: &BrainRecord,
    original: &BrainRecord,
    request: &ModelRequest,
) -> Result<bool, BrainRecordError> {
    let recorded = recorded_profile(root)?;
    match (recorded, original.payload().get("input_budget")) {
        (false, None) => Ok(false),
        (true, Some(value))
            if *value == request_record(request).map_err(BrainRecordError::ModelBoundary)? =>
        {
            Ok(true)
        }
        _ => Err(BrainRecordError::Binding),
    }
}
