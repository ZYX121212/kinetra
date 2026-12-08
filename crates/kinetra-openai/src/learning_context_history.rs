//! Closed normalized-model/learning Context association; no authority or execution.
use crate::{BrainClosedHistory, BrainRecordError, BrainRecordKind, ToolArguments, ToolKind};
use kinetra_core::{DanceTaskDeclaration, TaskBudgetContract};
use runifold::model::{ContentPart, ModelResponse, ToolCall};

impl BrainClosedHistory {
    /// Associates original learning Context replies with a closed model conversation.
    /// Every result must match the pure full projection and appear in the next normalized
    /// request with an accepted response. Replies are independently supplied in model order;
    /// this proves normalized consumption, not a real provider, current freshness, source
    /// authentication, physical truth, learning transfer or execution permission.
    /// Configured Memory tool results require separate Memory/source-scope verification.
    /// # Errors
    /// Rejects old profiles, foreign tasks, unconfirmed/missing/extra/repeated replies,
    /// changed projections, non-increasing original charges or missing next acceptance.
    pub fn verify_learning_context_feedback(
        &self,
        original: &DanceTaskDeclaration,
        replies: &[String],
    ) -> Result<u16, BrainRecordError> {
        self.verify_context_outcomes(
            original,
            replies,
            crate::brain_record::profile::Mode::LearningContext,
        )
    }
    /// Associates complete Context and explicit refusal outcomes under a v2 history root.
    /// Every exact original result must occur in the next accepted normalized request.
    /// The count includes unavailable outcomes and proves neither availability, provider
    /// execution, current sources, wall expiry nor physical success or authority.
    /// # Errors
    /// Rejects old/mixed roots and the same scope, charge, result and continuation
    /// substitutions as the v1 complete-only verifier.
    pub fn verify_learning_context_results(
        &self,
        original: &DanceTaskDeclaration,
        replies: &[String],
    ) -> Result<u16, BrainRecordError> {
        self.verify_context_outcomes(
            original,
            replies,
            crate::brain_record::profile::Mode::LearningContextWindow,
        )
    }
    /// Associates original Context outcomes under the explicit v3 rejection-only profile.
    /// Rejected malformed/unoffered calls are not Worker queries or execution evidence.
    /// # Errors
    /// Rejects old/mixed profiles and the original scope, source, charge and continuation faults.
    pub fn verify_learning_context_recovery_results(
        &self,
        original: &DanceTaskDeclaration,
        replies: &[String],
    ) -> Result<u16, BrainRecordError> {
        self.verify_context_outcomes(
            original,
            replies,
            crate::brain_record::profile::Mode::LearningContextRecovery,
        )
    }
    fn verify_context_outcomes(
        &self,
        original: &DanceTaskDeclaration,
        replies: &[String],
        mode: crate::brain_record::profile::Mode,
    ) -> Result<u16, BrainRecordError> {
        self.verify()?;
        let root = self.objects().first().ok_or(BrainRecordError::Binding)?;
        if crate::brain_record::profile::Mode::read(root)? != mode
            || root.0.task != format!("{:032x}", original.identity().id().as_u128())
            || root.0.session != format!("{:032x}", original.identity().session().as_u128())
            || replies.is_empty()
            || replies.len() > crate::MAX_MODEL_ATTEMPTS
        {
            return Err(BrainRecordError::Binding);
        }
        let mut used = 0usize;
        let mut prior_query = 0_u64;
        for attempt in 0..self.closure().attempts() {
            let Some(call) = context_call(self, attempt)? else {
                continue;
            };
            let raw = replies.get(used).ok_or(BrainRecordError::Binding)?;
            let result = self
                .record(attempt, BrainRecordKind::ToolResult)
                .ok_or(BrainRecordError::Binding)?;
            let recorded_text = result.payload()["original_result"]
                .as_str()
                .ok_or(BrainRecordError::Binding)?;
            let refused_delivery = if mode.is_evidence() {
                crate::learning_context_delivery::recorded(raw, original, recorded_text)
                    .map_err(|_| BrainRecordError::Binding)?
            } else {
                None
            };
            let delivery_refused = refused_delivery.is_some();
            let projected = if let Some((text, elapsed)) = refused_delivery {
                let decision = self
                    .record(attempt, BrainRecordKind::Decision)
                    .ok_or(BrainRecordError::Binding)?;
                if result
                    .recorded_nanos()
                    .checked_sub(decision.recorded_nanos())
                    .is_none_or(|recorded| elapsed > recorded)
                {
                    return Err(BrainRecordError::Binding);
                }
                text
            } else {
                if mode.history().is_learning() {
                    crate::learning_context_result_feedback(raw, original)
                } else {
                    crate::learning_context_tool_feedback(raw, original)
                }
                .map_err(|_| BrainRecordError::Binding)?
            };
            let wire =
                crate::json::decode(raw.as_bytes()).map_err(BrainRecordError::ModelBoundary)?;
            let query = wire["query_ordinal"]
                .as_u64()
                .ok_or(BrainRecordError::Binding)?;
            if query <= prior_query
                || wire["status"]["model_calls"].as_u64() != Some(u64::from(attempt) + 1)
            {
                return Err(BrainRecordError::Binding);
            }
            if self
                .record(attempt, BrainRecordKind::ToolResultDecision)
                .is_none_or(|record| record.payload()["accepted"] != true)
                || result.payload()["call_id"] != call.id
                || result.payload()["original_result"] != projected
            {
                return Err(BrainRecordError::Binding);
            }
            let delivered =
                if mode.is_evidence() && wire["health"] == "Prepared" && !delivery_refused {
                    if root.payload()["message_window_profile"]
                        == crate::brain::window::learning_evidence_thin_profile()
                        || root.payload()["message_window_profile"]
                            == crate::brain::window::learning_evidence_recovery_profile()
                        || crate::brain::window::requires_tool(root)
                    {
                        crate::learning_context_feedback::project_recorded_decision(&projected)
                            .map_err(|_| BrainRecordError::Binding)?
                    } else {
                        crate::learning_context_decision_feedback(raw, original)
                            .map_err(|_| BrainRecordError::Binding)?
                    }
                } else {
                    projected
                };
            crate::learning_memory_history::require_next(self, attempt, &call, &delivered)?;
            prior_query = query;
            used += 1;
        }
        if used != replies.len() {
            return Err(BrainRecordError::Binding);
        }
        u16::try_from(used).map_err(|_| BrainRecordError::Capacity)
    }
}
fn context_call(
    history: &BrainClosedHistory,
    attempt: u16,
) -> Result<Option<ToolCall>, BrainRecordError> {
    if history
        .record(attempt, BrainRecordKind::Decision)
        .is_none_or(|record| record.payload()["accepted"] != true)
    {
        return Ok(None);
    }
    let response: ModelResponse = serde_json::from_value(
        history
            .record(attempt, BrainRecordKind::Response)
            .ok_or(BrainRecordError::Binding)?
            .payload()
            .clone(),
    )
    .map_err(BrainRecordError::Json)?;
    let Some(call) = response.content.into_iter().find_map(|part| match part {
        ContentPart::ToolCall(call) => Some(call),
        _ => None,
    }) else {
        return Ok(None);
    };
    if call.name != ToolKind::ReadContext.name() {
        return Ok(None);
    }
    if crate::brain_record::profile::Mode::read(
        history.objects().first().ok_or(BrainRecordError::Binding)?,
    )?
    .rules()
    .proposals
        == crate::tools::ProposalMode::RejectUnknown
    {
        let recorded = history
            .record(attempt, BrainRecordKind::Request)
            .ok_or(BrainRecordError::Binding)?;
        let request = serde_json::from_value(recorded.payload()["request"].clone())
            .map_err(BrainRecordError::Json)?;
        if crate::brain_record_tools::feedback_error(recorded, &request, &call)? {
            return Ok(None);
        }
    }
    let parsed = crate::AllowedTools::new(&[ToolKind::ReadContext])
        .map_err(BrainRecordError::ModelBoundary)?
        .parse(
            &call.name,
            call.raw_arguments
                .as_deref()
                .unwrap_or(&call.arguments.to_string()),
            &call.id,
        )
        .map_err(BrainRecordError::ModelBoundary)?;
    if !matches!(
        parsed.arguments(),
        ToolArguments::Query(ToolKind::ReadContext)
    ) {
        return Err(BrainRecordError::Binding);
    }
    Ok(Some(call))
}

#[path = "learning_evidence_history.rs"]
mod evidence_history;
pub use evidence_history::LearningEvidenceConsumption;

pub(crate) use evidence_history::accepted_call as accepted_evidence_call;
