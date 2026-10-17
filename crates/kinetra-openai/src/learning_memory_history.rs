//! Closed normalized-model/read-only Worker feedback association, never authentication.
use crate::{
    BrainClosedHistory, BrainRecordError, BrainRecordKind, LearningMemoryBinding, ToolArguments,
    ToolKind,
};
use kinetra_core::TaskBudgetContract;
use runifold::model::{ContentPart, ModelRequest, ModelResponse};
impl BrainClosedHistory {
    /// Associates confirmed learning Memory feedback with independently selected Worker replies.
    /// Checks the entire closed model history first and consumes replies in model order.
    /// Each projected result must appear in the next normalized request with an accepted response.
    /// Raw replies must come from the caller's independently retained source set; this
    /// proves normalized conversation delivery, not a real provider, physical truth,
    /// source authentication, observation freshness or learned transfer.
    /// # Errors
    /// Rejects legacy roots, wrong original task, missing/repeated/extra replies,
    /// unconfirmed results, changed projections or inconsistent original model charges.
    pub fn verify_learning_memory_feedback(
        &self,
        original: &kinetra_core::DanceTaskDeclaration,
        scope: kinetra_core::MemoryScope,
        replies: &[String],
    ) -> Result<u16, BrainRecordError> {
        self.verify()?;
        let mut binding = LearningMemoryBinding::new(original.clone(), scope)
            .map_err(|_| BrainRecordError::Binding)?;
        let root = self.objects().first().ok_or(BrainRecordError::Binding)?;
        let mode = crate::brain_record::profile::Mode::read(root)?;
        if !matches!(
            mode,
            crate::brain_record::profile::Mode::LearningMemory
                | crate::brain_record::profile::Mode::LearningMemoryCompact
        ) || root.0.task != format!("{:032x}", binding.original().identity().id().as_u128())
            || root.0.session
                != format!("{:032x}", binding.original().identity().session().as_u128())
            || replies.is_empty()
            || replies.len() > crate::MAX_MODEL_ATTEMPTS
        {
            return Err(BrainRecordError::Binding);
        }
        let mut used = 0usize;
        for attempt in 0..self.closure().attempts() {
            let Some(decision) = self.record(attempt, BrainRecordKind::Decision) else {
                continue;
            };
            if decision.payload()["accepted"] != true {
                continue;
            }
            let response: ModelResponse = serde_json::from_value(
                self.record(attempt, BrainRecordKind::Response)
                    .ok_or(BrainRecordError::Binding)?
                    .payload()
                    .clone(),
            )
            .map_err(BrainRecordError::Json)?;
            let Some(call) = response.content.iter().find_map(|part| {
                if let ContentPart::ToolCall(call) = part {
                    Some(call)
                } else {
                    None
                }
            }) else {
                continue;
            };
            if call.name != ToolKind::ReadMemory.name() {
                continue;
            }
            let request = self
                .record(attempt, BrainRecordKind::Request)
                .ok_or(BrainRecordError::Binding)?;
            let normalized: ModelRequest =
                serde_json::from_value(request.payload()["request"].clone())
                    .map_err(BrainRecordError::Json)?;
            if crate::brain_record_tools::feedback_error(request, &normalized, call)? {
                continue;
            }
            let terms = crate::AllowedTools::new(&[ToolKind::ReadMemory])
                .map_err(BrainRecordError::ModelBoundary)?
                .parse(
                    &call.name,
                    call.raw_arguments
                        .as_deref()
                        .unwrap_or(&call.arguments.to_string()),
                    &call.id,
                )
                .map_err(BrainRecordError::ModelBoundary)?;
            let ToolArguments::ReadMemory(terms) = terms.arguments() else {
                return Err(BrainRecordError::Binding);
            };
            if self
                .record(attempt, BrainRecordKind::ToolResultDecision)
                .is_none_or(|r| r.payload()["accepted"] != true)
            {
                return Err(BrainRecordError::Binding);
            }
            let raw = replies.get(used).ok_or(BrainRecordError::Binding)?;
            let wire =
                crate::json::decode(raw.as_bytes()).map_err(BrainRecordError::ModelBoundary)?;
            if wire["status"]["model_calls"].as_u64() != Some(u64::from(attempt) + 1) {
                return Err(BrainRecordError::Binding);
            }
            let projected = match mode {
                crate::brain_record::profile::Mode::LearningMemoryCompact => {
                    binding.project_compact(raw, terms)
                }
                _ => binding.project(raw, terms),
            }
            .map_err(|_| BrainRecordError::Binding)?;
            let recorded = self
                .record(attempt, BrainRecordKind::ToolResult)
                .ok_or(BrainRecordError::Binding)?;
            if recorded.payload()["call_id"] != call.id
                || recorded.payload()["original_result"] != projected
            {
                return Err(BrainRecordError::Binding);
            }
            require_next(self, attempt, call, &projected)?;
            used += 1;
        }
        if used != replies.len() {
            return Err(BrainRecordError::Binding);
        }
        u16::try_from(used).map_err(|_| BrainRecordError::Capacity)
    }
}

fn require_next(
    history: &BrainClosedHistory,
    attempt: u16,
    call: &runifold::model::ToolCall,
    projected: &str,
) -> Result<(), BrainRecordError> {
    let next = attempt.checked_add(1).ok_or(BrainRecordError::Capacity)?;
    let next_request = history
        .record(next, BrainRecordKind::Request)
        .ok_or(BrainRecordError::Binding)?;
    let next_request: ModelRequest =
        serde_json::from_value(next_request.payload()["request"].clone())
            .map_err(BrainRecordError::Json)?;
    let message = crate::brain::feedback_message(&call.id, &call.name, projected, false)
        .map_err(BrainRecordError::ModelBoundary)?;
    if !next_request.messages.contains(&message)
        || history.record(next, BrainRecordKind::Response).is_none()
        || history
            .record(next, BrainRecordKind::Decision)
            .is_none_or(|d| d.payload()["accepted"] != true)
    {
        return Err(BrainRecordError::Binding);
    }
    Ok(())
}
