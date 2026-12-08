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
        if !mode.supports_memory_history()
            || root.0.task != format!("{:032x}", binding.original().identity().id().as_u128())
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
            let projected = project_memory(mode, &mut binding, raw, terms)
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

fn project_memory(
    mode: crate::brain_record::profile::Mode,
    binding: &mut LearningMemoryBinding,
    raw: &str,
    terms: &kinetra_core::MemorySearchTerms,
) -> Result<String, crate::LearningMemoryFeedbackError> {
    match mode {
        crate::brain_record::profile::Mode::LearningMemoryCompact
        | crate::brain_record::profile::Mode::LearningContext
        | crate::brain_record::profile::Mode::LearningContextWindow
        | crate::brain_record::profile::Mode::LearningContextRecovery
        | crate::brain_record::profile::Mode::LearningEvidence
        | crate::brain_record::profile::Mode::LearningResearch
        | crate::brain_record::profile::Mode::LearningReference
        | crate::brain_record::profile::Mode::LearningReferenceReview => {
            binding.project_compact(raw, terms)
        }
        _ => binding.project(raw, terms),
    }
}

fn selected_next(
    history: &BrainClosedHistory,
    call: &runifold::model::ToolCall,
    projected: &str,
) -> Option<String> {
    if call.name == "read_context"
        && history.objects().first().is_some_and(|root| {
            root.payload()["message_window_profile"]
                == crate::brain::window::learning_evidence_thin_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_evidence_recovery_profile()
                || crate::brain::window::requires_tool(root)
        })
    {
        crate::learning_context_feedback::project_thin_decision(projected).ok()
    } else if call.name == "read_evidence"
        && history.objects().first().is_some_and(|root| {
            root.payload()["message_window_profile"]
                == crate::brain::window::learning_evidence_read_view_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_evidence_context_ledger_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_evidence_source_stage_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_evidence_tool_purpose_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_evidence_decision_state_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_evidence_compact_decision_state_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_evidence_query_contract_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_evidence_shared_metadata_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_evidence_research_window_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_native_selections_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_retained_reference_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_reviewed_sources_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_document_progress_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_review_arguments_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_research_decision_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_search_scope_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_literal_source_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_read_budget_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_source_handles_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_strict_tools_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_research_choice_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_review_duplicates_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_review_correction_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_candidate_budget_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_candidate_material_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_reference_alternatives_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_reference_role_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_search_outcome_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_candidate_reference_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_evidence_pairs_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_search_balance_profile()
        })
    {
        crate::learning_context_feedback::project_recorded_reference_read(projected).ok()
    } else {
        None
    }
}
pub(crate) fn require_next(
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
    let selected = selected_next(history, call, projected);
    // Some bounded source windows retain the complete original evidence reply
    // when their progress codec cannot interpret that source format. Proving
    // every original field is stronger than matching its optional compact view;
    // neither path may substitute source bytes, identity or next acceptance.
    let full_evidence =
        if call.name == "read_evidence" && selected.is_some() && bounded_source_history(history) {
            Some(
                crate::brain::feedback_message(&call.id, &call.name, projected, false)
                    .map_err(BrainRecordError::ModelBoundary)?,
            )
        } else {
            None
        };
    let projected = selected.as_deref().unwrap_or(projected);
    let message = crate::brain::feedback_message(&call.id, &call.name, projected, false)
        .map_err(BrainRecordError::ModelBoundary)?;
    let compact = history.objects().first().is_some_and(|root| {
        root.payload()["message_window_profile"] == crate::brain::window::learning_compact_profile()
            || root.payload()["message_window_profile"]
                == crate::brain::window::learning_feedback_profile()
            || root.payload()["message_window_profile"]
                == crate::brain::window::learning_evidence_dictionary_profile()
            || root.payload()["message_window_profile"]
                == crate::brain::window::learning_evidence_stream_profile()
            || root.payload()["message_window_profile"]
                == crate::brain::window::learning_evidence_notes_profile()
            || root.payload()["message_window_profile"]
                == crate::brain::window::learning_evidence_offers_profile()
            || (root.payload()["message_window_profile"]
                == crate::brain::window::learning_evidence_thin_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_evidence_recovery_profile()
                || crate::brain::window::requires_tool(root))
    });
    let exact = exact_next_message(history, &next_request, &message, compact, next)
        || full_evidence.as_ref().is_some_and(|original| {
            exact_next_message(history, &next_request, original, compact, next)
        });
    if !exact
        || history.record(next, BrainRecordKind::Response).is_none()
        || history
            .record(next, BrainRecordKind::Decision)
            .is_none_or(|d| d.payload()["accepted"] != true)
    {
        return Err(BrainRecordError::Binding);
    }
    Ok(())
}

fn bounded_source_history(history: &BrainClosedHistory) -> bool {
    history.objects().first().is_some_and(|root| {
        root.payload()["message_window_profile"]
            == crate::brain::window::learning_source_handles_profile()
            || root.payload()["message_window_profile"]
                == crate::brain::window::learning_strict_tools_profile()
            || root.payload()["message_window_profile"]
                == crate::brain::window::learning_research_choice_profile()
            || root.payload()["message_window_profile"]
                == crate::brain::window::learning_review_duplicates_profile()
            || root.payload()["message_window_profile"]
                == crate::brain::window::learning_review_correction_profile()
            || root.payload()["message_window_profile"]
                == crate::brain::window::learning_candidate_budget_profile()
            || root.payload()["message_window_profile"]
                == crate::brain::window::learning_candidate_material_profile()
            || root.payload()["message_window_profile"]
                == crate::brain::window::learning_reference_alternatives_profile()
            || root.payload()["message_window_profile"]
                == crate::brain::window::learning_reference_role_profile()
            || root.payload()["message_window_profile"]
                == crate::brain::window::learning_search_outcome_profile()
            || root.payload()["message_window_profile"]
                == crate::brain::window::learning_candidate_reference_profile()
            || root.payload()["message_window_profile"]
                == crate::brain::window::learning_evidence_pairs_profile()
            || root.payload()["message_window_profile"]
                == crate::brain::window::learning_search_balance_profile()
            || root.payload()["message_window_profile"]
                == crate::brain::window::learning_read_budget_profile()
    })
}

fn restored_search_request(
    history: &BrainClosedHistory,
    request: &ModelRequest,
    next: u16,
) -> Result<Option<ModelRequest>, BrainRecordError> {
    if !history.objects().first().is_some_and(|root| {
        root.payload()["message_window_profile"]
            == crate::brain::window::learning_search_outcome_profile()
    }) || !crate::brain::window::search_outcome_has_reference(request)
    {
        return Ok(None);
    }
    let messages = history.verified_messages_before(next)?;
    let mut restored = request.clone();
    restored.messages = crate::brain::window::search_outcome_restore(request, &messages)
        .map_err(BrainRecordError::ModelBoundary)?;
    Ok(Some(restored))
}
fn exact_next_message(
    history: &BrainClosedHistory,
    next_request: &ModelRequest,
    message: &runifold::model::Message,
    compact: bool,
    next: u16,
) -> bool {
    let Ok(restored) = restored_search_request(history, next_request, next) else {
        return false;
    };
    restored_message_contains(
        history,
        restored.as_ref().unwrap_or(next_request),
        message,
        compact,
    )
}
fn restored_message_contains(
    history: &BrainClosedHistory,
    next_request: &ModelRequest,
    message: &runifold::model::Message,
    compact: bool,
) -> bool {
    next_request.messages.contains(message)
        || (history.objects().first().is_some_and(|root| {
            root.payload()["message_window_profile"]
                == crate::brain::window::learning_document_progress_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_review_arguments_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_research_decision_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_search_scope_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_literal_source_profile()
                || bounded_source_history(history)
        }) && crate::brain::window::document_progress_contains(&next_request.messages, message))
        || (history.objects().first().is_some_and(|root| {
            root.payload()["message_window_profile"]
                == crate::brain::window::learning_retained_reference_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_reviewed_sources_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_document_progress_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_review_arguments_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_research_decision_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_search_scope_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_literal_source_profile()
                || bounded_source_history(history)
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_native_selections_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_evidence_research_window_profile()
        }) && crate::brain::window::research_read_window_contains(
            &next_request.messages,
            message,
        ))
        || (history.objects().first().is_some_and(|root| {
            root.payload()["message_window_profile"]
                == crate::brain::window::learning_evidence_shared_metadata_profile()
        }) && crate::brain::window::shared_metadata_contains(&next_request.messages, message))
        || (history.objects().first().is_some_and(|root| {
            root.payload()["message_window_profile"]
                == crate::brain::window::learning_evidence_compact_decision_state_profile()
                || root.payload()["message_window_profile"]
                    == crate::brain::window::learning_evidence_query_contract_profile()
        }) && crate::brain::window::compact_decision_state_contains(
            &next_request.messages,
            message,
        ))
        || (history.objects().first().is_some_and(|root| {
            root.payload()["message_window_profile"]
                == crate::brain::window::learning_evidence_decision_state_profile()
        }) && crate::brain::window::decision_state_contains(&next_request.messages, message))
        || (compact
            && next_request.messages.iter().any(|candidate| {
                let mut restored = candidate.clone();
                let [runifold::model::ContentPart::ToolResult(result)] =
                    restored.content.as_mut_slice()
                else {
                    return false;
                };
                let [runifold::model::ContentPart::Text { text }] = result.content.as_mut_slice()
                else {
                    return false;
                };
                let decoded = if history.objects().first().is_some_and(|root| {
                    root.payload()["message_window_profile"]
                        == crate::brain::window::learning_evidence_dictionary_profile()
                        || root.payload()["message_window_profile"]
                            == crate::brain::window::learning_evidence_stream_profile()
                        || root.payload()["message_window_profile"]
                            == crate::brain::window::learning_evidence_notes_profile()
                        || root.payload()["message_window_profile"]
                            == crate::brain::window::learning_evidence_offers_profile()
                        || (root.payload()["message_window_profile"]
                            == crate::brain::window::learning_evidence_thin_profile()
                            || root.payload()["message_window_profile"]
                                == crate::brain::window::learning_evidence_recovery_profile()
                            || crate::brain::window::requires_tool(root))
                }) {
                    crate::brain::window::exact_evidence_value(text)
                } else {
                    crate::json::decode(text.as_bytes())
                };
                let Ok(value) = decoded else {
                    return false;
                };
                let Ok(value) = crate::brain::window::expand_learning_result(&value) else {
                    return false;
                };
                let Ok(original) = serde_json::to_string(&value) else {
                    return false;
                };
                *text = original;
                restored == *message
            }))
}
