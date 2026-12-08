//! Original messages and accepted, offered tool feedback; no live continuation.
use crate::{
    BrainBudgetHistory, BrainBudgetTurn, BrainRecord, BrainRecordError, BrainRecordKind,
    MAX_CONTEXT_BYTES,
};
use runifold::model::{ContentPart, Message, ModelRequest, ModelResponse, Role};
use serde_json::json;

/// Original accepted turn with its original feedback and feedback decision.
/// For a terminal response without a tool call, both feedback objects must be absent.
#[derive(Clone, Copy)]
pub struct BrainContinuationTurn<'a> {
    request: &'a BrainRecord,
    response: &'a BrainRecord,
    decision: &'a BrainRecord,
    feedback: Option<(&'a BrainRecord, &'a BrainRecord)>,
}
impl<'a> BrainContinuationTurn<'a> {
    /// Selects objects; selection itself grants no permission and verifies nothing.
    #[must_use]
    pub const fn new(
        request: &'a BrainRecord,
        response: &'a BrainRecord,
        decision: &'a BrainRecord,
        feedback: Option<(&'a BrainRecord, &'a BrainRecord)>,
    ) -> Self {
        Self {
            request,
            response,
            decision,
            feedback,
        }
    }
}
/// Verified finite accepted prefix including original budget and message continuity.
/// Does not prove producer completeness, source authentication, state freshness,
/// original capability authority, rejected proposals or real provider execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrainContinuationHistory {
    budget: BrainBudgetHistory,
}
impl BrainContinuationHistory {
    /// Verifies messages from the original root context, without a provider, ledger,
    /// new clock, restored conversation or execution permission. Only successfully
    /// parsed tools actually offered in the original request are supported.
    /// # Errors
    /// Rejects changed/omitted original messages or versioned window references,
    /// repeated identities, missing feedback,
    /// wrong scope/order, expired original feedback checks and budget violations.
    pub fn verify(
        root: &BrainRecord,
        turns: &[BrainContinuationTurn<'_>],
    ) -> Result<Self, BrainRecordError> {
        if turns.is_empty() || turns.len() > crate::MAX_MODEL_ATTEMPTS {
            return Err(BrainRecordError::Capacity);
        }
        let budget_turns: Vec<_> = turns
            .iter()
            .map(|t| BrainBudgetTurn::new(t.request, t.response, t.decision))
            .collect();
        let budget = BrainBudgetHistory::verify(root, &budget_turns)?;
        let context = root.payload()["original_context"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= MAX_CONTEXT_BYTES)
            .ok_or(BrainRecordError::Binding)?;
        let deadline = root.payload()["deadline_nanos"]
            .as_u64()
            .ok_or(BrainRecordError::Binding)?;
        let mut messages = crate::brain::initial_messages(context);
        let mut responses = Vec::new();
        let mut calls = Vec::new();
        let mut prior = root.recorded_nanos();
        for t in turns {
            if t.request.payload().get("original_tools")
                != turns[0].request.payload().get("original_tools")
            {
                return Err(BrainRecordError::Binding);
            }
            let request: ModelRequest =
                serde_json::from_value(t.request.payload()["request"].clone())
                    .map_err(BrainRecordError::Json)?;
            crate::brain::window::verify(root, &request, &messages)?;
            if t.request.checked_nanos().is_none_or(|at| at < prior) {
                return Err(BrainRecordError::Binding);
            }
            let response: ModelResponse = serde_json::from_value(t.response.payload().clone())
                .map_err(BrainRecordError::Json)?;
            let id = response.id.as_deref().ok_or(BrainRecordError::Binding)?;
            if responses.iter().any(|prior| prior == id)
                || response
                    .content
                    .iter()
                    .any(|p| !crate::brain_record::observable_content(p, &response.model.provider))
            {
                return Err(BrainRecordError::Binding);
            }
            responses.push(id.to_owned());
            messages.push(
                Message::new(Role::Assistant, response.content.clone())
                    .map_err(|_| BrainRecordError::Binding)?,
            );
            if let Some(call) = response.content.iter().find_map(|p| {
                if let ContentPart::ToolCall(c) = p {
                    Some(c)
                } else {
                    None
                }
            }) {
                if calls.contains(&call.id) {
                    return Err(BrainRecordError::Binding);
                }
                calls.push(call.id.clone());
                let (feedback, decision) = t.feedback.ok_or(BrainRecordError::Binding)?;
                verify_feedback(root, t, feedback, decision, deadline)?;
                let result = feedback.payload()["original_result"]
                    .as_str()
                    .filter(|s| s.len() <= MAX_CONTEXT_BYTES)
                    .ok_or(BrainRecordError::Binding)?;
                if feedback.payload()
                    != &json!({"response_id":id,"call_id":call.id,"original_result":result})
                {
                    return Err(BrainRecordError::Binding);
                }
                let is_error =
                    crate::brain_record_tools::feedback_error(t.request, &request, call)?;
                messages.push(
                    crate::brain::feedback_message(&call.id, &call.name, result, is_error)
                        .map_err(BrainRecordError::ModelBoundary)?,
                );
                prior = decision.recorded_nanos();
            } else {
                if t.feedback.is_some() {
                    return Err(BrainRecordError::Binding);
                }
                prior = t.decision.recorded_nanos();
            }
            crate::brain_record_store::payload(
                &messages,
                crate::brain_record::profile::Mode::read(root)?
                    .history()
                    .capacity(),
            )?;
        }
        Ok(Self { budget })
    }
    /// Original budget accounting for this selected prefix.
    #[must_use]
    pub const fn budget(self) -> BrainBudgetHistory {
        self.budget
    }
}
fn verify_feedback(
    root: &BrainRecord,
    turn: &BrainContinuationTurn<'_>,
    feedback: &BrainRecord,
    decision: &BrainRecord,
    deadline: u64,
) -> Result<(), BrainRecordError> {
    for (record, kind) in [
        (feedback, BrainRecordKind::ToolResult),
        (decision, BrainRecordKind::ToolResultDecision),
    ] {
        if record.kind() != kind
            || record.0.task != root.0.task
            || record.0.session != root.0.session
            || record.0.clock != root.0.clock
            || record.attempt() != turn.request.attempt()
        {
            return Err(BrainRecordError::Binding);
        }
    }
    if feedback.recorded_nanos() < turn.decision.recorded_nanos()
        || decision
            .checked_nanos()
            .is_none_or(|at| at < feedback.recorded_nanos() || at >= deadline)
        || decision.payload() != &json!({"accepted":true})
    {
        return Err(BrainRecordError::Binding);
    }
    Ok(())
}
