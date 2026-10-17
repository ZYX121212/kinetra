//! Navigation planning bytes and consumed context; no observation authority.
use super::BrainClosedHistory;
use crate::{BrainActionBinding, BrainRecord, BrainRecordError, BrainRecordKind};
use kinetra_protocol::{TaskCommandCloseRecord, TaskCommandEvent, TaskCommandRecord};
use runifold::model::{ContentPart, ModelRequest, ModelResponse};
use serde_json::Value;

impl BrainClosedHistory {
    /// Associates every navigation read-state result with unique original Worker
    /// state response bytes and its next invocation's six arguments and identity.
    /// Requires complete original model/Worker feedback history. Each observation
    /// is consumed once; only model-budget inputs may intervene before invocation.
    /// Supports `read_state`/`invoke_skill` and recorded schema corrections only.
    /// Use on an ordinary non-control thread. Metadata is preserved as original
    /// bytes: source authenticity, freshness, geometry truth, current authority,
    /// physical success and real provider execution are not evaluated here.
    /// # Errors
    /// Rejects missing/unconfirmed/ambiguous/reordered observations, altered body,
    /// reused/unconsumed context, mismatched arguments or intervening Worker work.
    pub fn verify_worker_observations(
        &self,
        close: &TaskCommandCloseRecord,
        records: &[TaskCommandRecord],
    ) -> Result<u16, BrainRecordError> {
        self.verify_observations(close, records, None, None)
    }
    /// Associates original Memory tool results, Worker delivery, independent query
    /// archives, fresh navigation observations and every original action.
    /// Full task and robot scope must come from independently selected sources.
    /// Archives are finite historical records, never authentication, current state,
    /// restored authority, provider execution or physical success evidence.
    /// Requires every supplied query and Worker Memory input exactly once. Only
    /// model-budget inputs can intervene before each state-consuming action.
    /// # Errors
    /// Rejects missing/foreign/reordered/undelivered query data, altered projection,
    /// unconsumed state, reused archives, hidden reads and mismatched task/scope.
    pub fn verify_worker_memory_observations(
        &self,
        close: &TaskCommandCloseRecord,
        records: &[TaskCommandRecord],
        original: &kinetra_core::TaskDeclaration,
        scope: kinetra_core::MemoryScope,
        queries: &[kinetra_protocol::MemoryQueryArchive],
    ) -> Result<u16, BrainRecordError> {
        if queries.is_empty() {
            return Err(BrainRecordError::Binding);
        }
        let mut memory = super::memory::Association::new(self, records, original, scope, queries)?;
        self.verify_observations(close, records, Some(&mut memory), None)
    }
    /// Associates every original Context/Memory tool result with independently supplied
    /// complete archives, actual Worker delivery and subsequent fresh state-consuming actions.
    /// Reopened context never renews state, authenticates sources or restores authority.
    /// Every query is consumed once; nested Memory references must identify earlier delivered reads.
    /// # Errors
    /// Rejects foreign/missing/reordered/undelivered records, altered projections, hidden reads,
    /// unlinked/future Memory references and actions without fresh original state.
    pub fn verify_worker_context_observations(
        &self,
        close: &TaskCommandCloseRecord,
        records: &[TaskCommandRecord],
        original: &kinetra_core::TaskDeclaration,
        scope: kinetra_core::MemoryScope,
        memory_queries: &[kinetra_protocol::MemoryQueryArchive],
        context_queries: &[kinetra_protocol::ContextQueryArchive],
    ) -> Result<u16, BrainRecordError> {
        let mut memory =
            super::memory::Association::new(self, records, original, scope, memory_queries)?;
        let mut context = super::context::Association::new(original, scope, context_queries)?;
        self.verify_observations(close, records, Some(&mut memory), Some(&mut context))
    }
    fn verify_observations(
        &self,
        close: &TaskCommandCloseRecord,
        records: &[TaskCommandRecord],
        mut memory: Option<&mut super::memory::Association<'_>>,
        mut context: Option<&mut super::context::Association<'_>>,
    ) -> Result<u16, BrainRecordError> {
        let actions = self.verify_worker_feedback(close, records)?;
        let mut pending = None;
        let mut prior = None;
        let mut count = 0;
        for attempt in 0..self.closure().attempts() {
            let Some(decision) = self.record(attempt, BrainRecordKind::Decision) else {
                continue;
            };
            if decision.payload()["accepted"] != true {
                continue;
            }
            let get = |kind| self.record(attempt, kind).ok_or(BrainRecordError::Binding);
            let Some(call) = recorded_call(self, attempt)? else {
                continue;
            };
            match call.name.as_str() {
                "read_state" => {
                    if pending.is_some() {
                        return Err(BrainRecordError::Binding);
                    }
                    let body = confirmed_body(
                        get(BrainRecordKind::ToolResult)?,
                        get(BrainRecordKind::ToolResultDecision)?,
                    )?;
                    let input = observation_input(records, body)?;
                    if prior.is_some_and(|old| input <= old) {
                        return Err(BrainRecordError::Binding);
                    }
                    pending = Some((
                        input,
                        crate::json::decode(body.as_bytes())
                            .map_err(BrainRecordError::ModelBoundary)?,
                    ));
                }
                "read_memory" => {
                    if pending.is_some() {
                        return Err(BrainRecordError::Binding);
                    }
                    let body = confirmed_body(
                        get(BrainRecordKind::ToolResult)?,
                        get(BrainRecordKind::ToolResultDecision)?,
                    )?;
                    let input = memory
                        .as_deref_mut()
                        .ok_or(BrainRecordError::Binding)?
                        .read(records, &call, body)?;
                    if prior.is_some_and(|old| input <= old) {
                        return Err(BrainRecordError::Binding);
                    }
                    prior = Some(input);
                }
                "read_context" => {
                    if pending.is_some() {
                        return Err(BrainRecordError::Binding);
                    }
                    let body = confirmed_body(
                        get(BrainRecordKind::ToolResult)?,
                        get(BrainRecordKind::ToolResultDecision)?,
                    )?;
                    let input = context
                        .as_deref_mut()
                        .ok_or(BrainRecordError::Binding)?
                        .read(
                            records,
                            &call,
                            body,
                            memory.as_deref().ok_or(BrainRecordError::Binding)?,
                        )?;
                    if prior.is_some_and(|old| input <= old) {
                        return Err(BrainRecordError::Binding);
                    }
                    prior = Some(input);
                }
                "invoke_skill" => {
                    let (input, state) = pending.take().ok_or(BrainRecordError::Binding)?;
                    prior = Some(observed_action(self, records, attempt, input, &state)?);
                    count += 1;
                }
                _ => return Err(BrainRecordError::Binding),
            }
        }
        if let Some(memory) = memory {
            memory.finish(records)?;
        }
        if let Some(context) = context {
            context.finish(records)?;
        }
        if pending.is_some() || count != actions {
            return Err(BrainRecordError::Binding);
        }
        Ok(count)
    }
}
fn recorded_call(
    history: &BrainClosedHistory,
    attempt: u16,
) -> Result<Option<runifold::model::ToolCall>, BrainRecordError> {
    let get = |kind| {
        history
            .record(attempt, kind)
            .ok_or(BrainRecordError::Binding)
    };
    let response = get(BrainRecordKind::Response)?;
    let normalized: ModelResponse =
        serde_json::from_value(response.payload().clone()).map_err(BrainRecordError::Json)?;
    let Some(call) = normalized.content.into_iter().find_map(|part| match part {
        ContentPart::ToolCall(call) => Some(call),
        _ => None,
    }) else {
        return Ok(None);
    };
    let request = get(BrainRecordKind::Request)?;
    let typed: ModelRequest = serde_json::from_value(request.payload()["request"].clone())
        .map_err(BrainRecordError::Json)?;
    if crate::brain_record_tools::feedback_error(request, &typed, &call)? {
        return Ok(None);
    }
    Ok(Some(call))
}
fn observed_action(
    history: &BrainClosedHistory,
    records: &[TaskCommandRecord],
    attempt: u16,
    input: u16,
    state: &Value,
) -> Result<u16, BrainRecordError> {
    let get = |kind| {
        history
            .record(attempt, kind)
            .ok_or(BrainRecordError::Binding)
    };
    let request = get(BrainRecordKind::Request)?;
    let response = get(BrainRecordKind::Response)?;
    let decision = get(BrainRecordKind::Decision)?;
    let binding = get(BrainRecordKind::ActionBinding)?;
    let action =
        BrainActionBinding::verify(&history.objects()[0], request, response, decision, binding)?;
    match_context(state, binding)?;
    let command = action.worker_command()?;
    let action_input = records.iter().find(|r| matches!(r.event(),TaskCommandEvent::Input{bytes,complete:true} if bytes.as_slice()==command.as_bytes()))
                        .ok_or(BrainRecordError::Binding)?.input_index();
    if input >= action_input || records.iter().any(|r| {
        r.input_index() > input
            && r.input_index() < action_input
            && matches!(r.event(),TaskCommandEvent::Input{bytes,..} if bytes.as_slice()!=b"model\n")
    }) {
        return Err(BrainRecordError::Binding);
    }
    Ok(action_input)
}
fn confirmed_body<'a>(
    result: &'a BrainRecord,
    decision: &BrainRecord,
) -> Result<&'a str, BrainRecordError> {
    if decision.payload()["accepted"] != true {
        return Err(BrainRecordError::Binding);
    }
    result.payload()["original_result"]
        .as_str()
        .ok_or(BrainRecordError::Binding)
}
fn observation_input(records: &[TaskCommandRecord], body: &str) -> Result<u16, BrainRecordError> {
    let mut candidates = records.iter().filter_map(|r| match r.event() {
        TaskCommandEvent::Response {
            bytes,
            original_input: None,
        } if bytes == body => Some(r.input_index()),
        _ => None,
    });
    let index = candidates.next().ok_or(BrainRecordError::Binding)?;
    if candidates.next().is_some() || !records.iter().any(|r| r.input_index()==index
        && matches!(r.event(),TaskCommandEvent::Input { bytes,complete:true } if bytes.as_slice()==b"state\n"))
        || !records.iter().any(|r| r.input_index()==index && matches!(r.event(),TaskCommandEvent::LocalWriteCompleted)) {
        return Err(BrainRecordError::Binding);
    }
    Ok(index)
}
fn match_context(state: &Value, binding: &BrainRecord) -> Result<(), BrainRecordError> {
    let arguments = &binding.payload()["arguments"];
    for key in [
        "context_id",
        "skill_id",
        "skill_revision",
        "scene_revision",
        "state_version",
    ] {
        if state.get(key) != arguments.get(key) || state.get(key).is_none() {
            return Err(BrainRecordError::Binding);
        }
    }
    if state["next_invocation_id"] != binding.payload()["invocation_id"]
        || !state["entities"]
            .as_array()
            .is_some_and(|values| values.iter().any(|v| v == &arguments["entity_id"]))
    {
        return Err(BrainRecordError::Binding);
    }
    Ok(())
}
