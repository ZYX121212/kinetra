//! Original accepted-turn budget prefix, with no renewed budget or clock.
use crate::{
    BrainConfig, BrainProvider, BrainRecord, BrainRecordError, BrainRecordKind, MAX_CONTEXT_BYTES,
    MAX_INPUT_TOKENS, MAX_MODEL_ATTEMPTS, MAX_OUTPUT_TOKENS, MAX_RESPONSE_BYTES,
};
use runifold::model::{ContentPart, FinishReason, ModelRequest, ModelResponse};
use serde_json::json;

/// Original accepted request/response/decision objects, independently reopened.
#[derive(Clone, Copy)]
pub struct BrainBudgetTurn<'a> {
    request: &'a BrainRecord,
    response: &'a BrainRecord,
    decision: &'a BrainRecord,
}
impl<'a> BrainBudgetTurn<'a> {
    /// Selects original objects only; construction does not verify or authorize them.
    #[must_use]
    pub const fn new(
        request: &'a BrainRecord,
        response: &'a BrainRecord,
        decision: &'a BrainRecord,
    ) -> Self {
        Self {
            request,
            response,
            decision,
        }
    }
}
/// Verified accounting prefix; does not establish full producer history, state
/// offers, message continuation, private model reasoning or execution permission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrainBudgetHistory {
    attempts: u16,
    reserved_tokens: u64,
    reported_tokens: u64,
    tool_calls: u64,
    input_estimates_recorded: bool,
}
impl BrainBudgetHistory {
    /// Checks an explicitly selected contiguous accepted-turn prefix starting at zero.
    /// Uses original recorded limits and actual admission-check instants; never samples
    /// a new clock, restores a ledger or treats missing old metadata as verified.
    /// # Errors
    /// Rejects gaps, scope/model/time changes, missing original checks, renewed limits,
    /// changed snapshots, arithmetic overflow, excess output/reported tokens or expiry.
    pub fn verify(
        root: &BrainRecord,
        turns: &[BrainBudgetTurn<'_>],
    ) -> Result<Self, BrainRecordError> {
        if root.kind() != BrainRecordKind::Root
            || turns.is_empty()
            || turns.len() > MAX_MODEL_ATTEMPTS
        {
            return Err(BrainRecordError::Binding);
        }
        let deadline = number(root, "deadline_nanos")?;
        let provider = match root.payload()["provider"].as_str() {
            Some("OpenAi") => BrainProvider::OpenAi,
            Some("DeepSeek") => BrainProvider::DeepSeek,
            _ => return Err(BrainRecordError::Binding),
        };
        let config = BrainConfig::new(
            provider,
            root.payload()["model"]
                .as_str()
                .ok_or(BrainRecordError::Binding)?,
        )
        .map_err(BrainRecordError::ModelBoundary)?;
        let mut history = Self {
            attempts: 0,
            reserved_tokens: 0,
            reported_tokens: 0,
            tool_calls: 0,
            input_estimates_recorded: crate::brain::input_budget::recorded_profile(root)?,
        };
        let mut at = root.recorded_nanos();
        let maximum = number(turns[0].request, "maximum_tokens")?;
        crate::brain_record::profile::Mode::read(root)?.check_maximum(maximum)?;
        for turn in turns {
            crate::brain_record::profile::request(root, turn.request)?;
            check_scope(root, turn, history.attempts)?;
            let begin = turn
                .request
                .checked_nanos()
                .ok_or(BrainRecordError::Binding)?;
            let decision = turn
                .decision
                .checked_nanos()
                .ok_or(BrainRecordError::Binding)?;
            if begin < at
                || begin >= deadline
                || turn.request.recorded_nanos() > turn.response.recorded_nanos()
                || decision < turn.response.recorded_nanos()
                || decision >= deadline
            {
                return Err(BrainRecordError::Binding);
            }
            let request: ModelRequest =
                serde_json::from_value(turn.request.payload()["request"].clone())
                    .map_err(BrainRecordError::Json)?;
            let response: ModelResponse = serde_json::from_value(turn.response.payload().clone())
                .map_err(BrainRecordError::Json)?;
            if crate::brain_record_store::payload(&request, MAX_CONTEXT_BYTES)?
                != turn.request.payload()["request"]
                || crate::brain_record_store::payload(&response, MAX_RESPONSE_BYTES)?
                    != *turn.response.payload()
                || request.model != config.reference()
                || response.model != request.model
                || request.generation.max_output_tokens != Some(MAX_OUTPUT_TOKENS)
                || crate::brain_record::reasoning_text(turn.response.payload())
                || number(turn.request, "maximum_tokens")? != maximum
            {
                return Err(BrainRecordError::Binding);
            }
            crate::brain::input_budget::verify(root, turn.request, &request)?;
            history.reserved_tokens = add(
                history.reserved_tokens,
                crate::brain::reservation::verify(root, turn.request, &request)?,
            )?;
            history.attempts += 1;
            if history.reserved_tokens > maximum
                || number(turn.request, "admission_turns")? != u64::from(history.attempts)
                || number(turn.request, "admission_tokens")? != history.reserved_tokens
                || number(turn.request, "admission_tool_calls")? != history.tool_calls
            {
                return Err(BrainRecordError::Binding);
            }
            if crate::brain::window::requires_tool(root)
                && response
                    .content
                    .iter()
                    .filter(|part| matches!(part, ContentPart::ToolCall(_)))
                    .count()
                    != 1
            {
                return Err(BrainRecordError::Binding);
            }
            history.accept(&response, turn.decision, maximum)?;
            at = turn.decision.recorded_nanos();
        }
        Ok(history)
    }
    fn accept(
        &mut self,
        response: &ModelResponse,
        decision: &BrainRecord,
        maximum: u64,
    ) -> Result<(), BrainRecordError> {
        if response
            .content
            .iter()
            .any(|p| !crate::brain_record::observable_content(p, &response.model.provider))
            || response.content.is_empty()
            || response.content.len() > 16
            || !response.warnings.is_empty()
            || crate::brain_record::reasoning_text(decision.payload())
        {
            return Err(BrainRecordError::Binding);
        }
        let id = response
            .id
            .as_deref()
            .filter(|s| valid(s))
            .ok_or(BrainRecordError::Binding)?;
        let calls = response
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
        if calls.len() > 1
            || !matches!(
                response.finish_reason,
                FinishReason::Stop | FinishReason::ToolCalls
            )
            || (calls.len() == 1) != (response.finish_reason == FinishReason::ToolCalls)
            || calls.first().is_some_and(|call| !valid(&call.id))
        {
            return Err(BrainRecordError::Binding);
        }
        if decision.payload()
            != &json!({"accepted":true,"response_id":id,"call_id":calls.first().map(|call|call.id.as_str())})
        {
            return Err(BrainRecordError::Binding);
        }
        self.reported_tokens = add(
            self.reported_tokens,
            add(response.usage.input_tokens, response.usage.output_tokens)?,
        )?;
        if self.reported_tokens > maximum
            || response.usage.input_tokens > MAX_INPUT_TOKENS
            || response.usage.output_tokens > MAX_OUTPUT_TOKENS
        {
            return Err(BrainRecordError::Binding);
        }
        self.tool_calls += u64::from(!calls.is_empty());
        Ok(())
    }
    /// Whether the original versioned estimate profile and request estimates were verified.
    /// Legacy records return false; no estimate is invented for an old accepted prefix.
    #[must_use]
    pub const fn input_estimates_recorded(self) -> bool {
        self.input_estimates_recorded
    }
    /// Number of original accepted turns in this prefix, not a complete producer count.
    #[must_use]
    pub const fn attempts(self) -> u16 {
        self.attempts
    }
    /// Original cumulative reservation charged before provider calls.
    #[must_use]
    pub const fn reserved_tokens(self) -> u64 {
        self.reserved_tokens
    }
    /// Cumulative provider-reported tokens, independently limited.
    #[must_use]
    pub const fn reported_tokens(self) -> u64 {
        self.reported_tokens
    }
    /// Original accepted tool-call count, not execution count.
    #[must_use]
    pub const fn tool_calls(self) -> u64 {
        self.tool_calls
    }
}
fn number(record: &BrainRecord, key: &str) -> Result<u64, BrainRecordError> {
    record.payload()[key]
        .as_u64()
        .ok_or(BrainRecordError::Binding)
}
fn add(a: u64, b: u64) -> Result<u64, BrainRecordError> {
    a.checked_add(b).ok_or(BrainRecordError::Capacity)
}
fn valid(s: &str) -> bool {
    !s.is_empty() && s.len() <= 256 && s.bytes().all(|b| b.is_ascii_graphic())
}
fn check_scope(
    root: &BrainRecord,
    turn: &BrainBudgetTurn<'_>,
    attempt: u16,
) -> Result<(), BrainRecordError> {
    for (record, kind) in [
        (turn.request, BrainRecordKind::Request),
        (turn.response, BrainRecordKind::Response),
        (turn.decision, BrainRecordKind::Decision),
    ] {
        if record.kind() != kind
            || record.attempt() != attempt
            || record.0.task != root.0.task
            || record.0.session != root.0.session
            || record.0.clock != root.0.clock
        {
            return Err(BrainRecordError::Binding);
        }
    }
    Ok(())
}
