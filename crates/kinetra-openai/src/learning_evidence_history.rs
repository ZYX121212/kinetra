//! Explicit v4 normalized delivery: decision metadata and exact individually charged slices.
use super::{
    BrainClosedHistory, BrainRecordError, BrainRecordKind, ContentPart, DanceTaskDeclaration,
    ModelResponse, ToolArguments, ToolCall, ToolKind,
};
use kinetra_core::MemoryScope;
use runifold::model::ModelRequest;

/// Confirmed normalized outcomes, never full-document consumption or execution evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LearningEvidenceConsumption {
    contexts: u16,
    reads: u16,
    available: u16,
    memory: u16,
}
impl LearningEvidenceConsumption {
    /// Context outcomes delivered as decisions or explicit refusals.
    #[must_use]
    pub const fn contexts(self) -> u16 {
        self.contexts
    }
    /// Original independently charged read outcomes, including refusals.
    #[must_use]
    pub const fn reads(self) -> u16 {
        self.reads
    }
    /// Exact source slices delivered; this does not imply complete documents.
    #[must_use]
    pub const fn available_slices(self) -> u16 {
        self.available
    }
    /// Original direct scoped Memory queries delivered, distinct from evidence reads.
    #[must_use]
    pub const fn memory_reads(self) -> u16 {
        self.memory
    }
}
impl BrainClosedHistory {
    /// Verifies explicit v4/v5 Context decisions and original charged Context-evidence outcomes.
    /// Original results must match the journal; the root-versioned decision view
    /// and exact charged slices must enter the next accepted normalized request.
    /// A bounded source window may retain the complete original reply instead of
    /// its optional compact projection; both require exact field/byte identity.
    /// A selected Context view does not imply complete packet/metadata consumption.
    /// Independently supply all raw sources in their respective model order, and
    /// the operator-selected Memory scope when direct Memory queries occurred.
    /// Counters are strictly increasing across Context, Memory and evidence reads.
    /// This proves neither real provider transport, full source consumption, current
    /// repository access, source authentication, fresh observations nor physical success.
    /// # Errors
    /// Rejects non-evidence roots, missing/extra/replayed sources, foreign tasks or selections,
    /// changed bytes/metadata, unconfirmed feedback and absent next model acceptance.
    pub fn verify_learning_evidence_results(
        &self,
        original: &DanceTaskDeclaration,
        contexts: &[String],
        reads: &[String],
        memory: Option<(MemoryScope, &[String])>,
    ) -> Result<LearningEvidenceConsumption, BrainRecordError> {
        let mode = evidence_mode(self)?;
        let count = self.verify_context_outcomes(original, contexts, mode)?;
        if reads.len() > crate::MAX_MODEL_ATTEMPTS {
            return Err(BrainRecordError::Capacity);
        }
        let mut c = 0;
        let mut r = 0;
        let mut m = 0;
        let mut available = 0;
        let mut prepared = None;
        let mut prior_query = 0;
        for attempt in 0..self.closure().attempts() {
            let Some(call) = accepted_call(self, attempt)? else {
                continue;
            };
            let raw = match call.name.as_str() {
                "read_context" => {
                    let raw = contexts.get(c).ok_or(BrainRecordError::Binding)?;
                    c += 1;
                    raw
                }
                "read_memory" => {
                    let raw = memory
                        .and_then(|(_, raw)| raw.get(m))
                        .ok_or(BrainRecordError::Binding)?;
                    m += 1;
                    raw
                }
                "read_evidence" => {
                    let raw = reads.get(r).ok_or(BrainRecordError::Binding)?;
                    r += 1;
                    raw
                }
                _ => continue,
            };
            let wire =
                crate::json::decode(raw.as_bytes()).map_err(BrainRecordError::ModelBoundary)?;
            let query = wire["query_ordinal"]
                .as_u64()
                .ok_or(BrainRecordError::Binding)?;
            if query <= prior_query || wire["status"]["model_calls"] != u64::from(attempt) + 1 {
                return Err(BrainRecordError::Binding);
            }
            prior_query = query;
            if call.name == "read_context" {
                prepared = next_prepared(self, original, attempt, raw, prepared)?;
            }
            if call.name != "read_evidence" {
                continue;
            }
            let parsed = crate::AllowedTools::new(&[ToolKind::ReadEvidence])
                .map_err(BrainRecordError::ModelBoundary)?
                .parse(
                    &call.name,
                    call.raw_arguments
                        .as_deref()
                        .unwrap_or(&call.arguments.to_string()),
                    &call.id,
                )
                .map_err(BrainRecordError::ModelBoundary)?;
            let ToolArguments::ReadEvidence(selection) = parsed.arguments() else {
                return Err(BrainRecordError::Binding);
            };
            let projected = crate::learning_context_evidence_result_feedback(
                raw,
                prepared.ok_or(BrainRecordError::Binding)?,
                original,
                selection,
            )
            .map_err(|_| BrainRecordError::Binding)?;
            let result = self
                .record(attempt, BrainRecordKind::ToolResult)
                .ok_or(BrainRecordError::Binding)?;
            if self
                .record(attempt, BrainRecordKind::ToolResultDecision)
                .is_none_or(|v| v.payload()["accepted"] != true)
                || result.payload()["call_id"] != call.id
                || result.payload()["original_result"] != projected
            {
                return Err(BrainRecordError::Binding);
            }
            crate::learning_memory_history::require_next(self, attempt, &call, &projected)?;
            available += usize::from(wire["health"] == "Prepared");
        }
        if c != contexts.len() || r != reads.len() || memory.is_some_and(|(_, raw)| raw.len() != m)
        {
            return Err(BrainRecordError::Binding);
        }
        if m > 0 {
            let (scope, raw) = memory.ok_or(BrainRecordError::Binding)?;
            self.verify_learning_memory_feedback(original, scope, raw)?;
        }
        Ok(LearningEvidenceConsumption {
            contexts: count,
            reads: u16::try_from(r).map_err(|_| BrainRecordError::Capacity)?,
            available: u16::try_from(available).map_err(|_| BrainRecordError::Capacity)?,
            memory: u16::try_from(m).map_err(|_| BrainRecordError::Capacity)?,
        })
    }
}
pub(crate) fn accepted_call(
    history: &BrainClosedHistory,
    attempt: u16,
) -> Result<Option<ToolCall>, BrainRecordError> {
    if history
        .record(attempt, BrainRecordKind::Decision)
        .is_none_or(|r| r.payload()["accepted"] != true)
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
    let Some(call) = response.content.into_iter().find_map(|v| {
        if let ContentPart::ToolCall(c) = v {
            Some(c)
        } else {
            None
        }
    }) else {
        return Ok(None);
    };
    let recorded = history
        .record(attempt, BrainRecordKind::Request)
        .ok_or(BrainRecordError::Binding)?;
    let request: ModelRequest = serde_json::from_value(recorded.payload()["request"].clone())
        .map_err(BrainRecordError::Json)?;
    if crate::brain_record_tools::feedback_error(recorded, &request, &call)? {
        return Ok(None);
    }
    Ok(Some(
        crate::brain::window::resolve_source_call(&request, &call)
            .map_err(BrainRecordError::ModelBoundary)?,
    ))
}

fn next_prepared<'a>(
    history: &BrainClosedHistory,
    original: &DanceTaskDeclaration,
    attempt: u16,
    raw: &'a str,
    previous: Option<&'a str>,
) -> Result<Option<&'a str>, BrainRecordError> {
    let result = history
        .record(attempt, BrainRecordKind::ToolResult)
        .ok_or(BrainRecordError::Binding)?;
    let text = result.payload()["original_result"]
        .as_str()
        .ok_or(BrainRecordError::Binding)?;
    if crate::learning_context_delivery::recorded(raw, original, text)
        .map_err(|_| BrainRecordError::Binding)?
        .is_some()
    {
        Ok(None)
    } else if crate::json::decode(raw.as_bytes()).map_err(BrainRecordError::ModelBoundary)?["health"]
        == "Prepared"
    {
        Ok(Some(raw))
    } else {
        Ok(previous)
    }
}

fn evidence_mode(
    history: &BrainClosedHistory,
) -> Result<crate::brain_record::profile::Mode, BrainRecordError> {
    let mode = crate::brain_record::profile::Mode::read(
        history.objects().first().ok_or(BrainRecordError::Binding)?,
    )?;
    if mode.is_evidence() {
        Ok(mode)
    } else {
        Err(BrainRecordError::Binding)
    }
}
