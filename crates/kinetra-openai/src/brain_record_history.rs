//! Finite closed original model history, reopened without a provider or new budget.
use crate::{
    BrainBudgetHistory, BrainBudgetTurn, BrainConfig, BrainJournalClose, BrainProvider,
    BrainRecord, BrainRecordError, BrainRecordKind, BrainRecordScope, MAX_CONTEXT_BYTES,
    MAX_OUTPUT_TOKENS,
};
use runifold::model::{ContentPart, Message, ModelRequest, ModelResponse, Role};
use serde_json::json;
use std::path::Path;
#[path = "brain_record_context.rs"]
mod context;
#[path = "brain_record_memory.rs"]
mod memory;
#[path = "brain_record_observation.rs"]
mod observation;
/// Original closed source set. Reading supplies no authentication or execution authority.
pub struct BrainClosedHistory {
    objects: Box<[BrainRecord]>,
    close: BrainJournalClose,
}
/// Independently checked original admission/message accounting; rejected or pending
/// tail decisions, original state authority and physical outcomes remain unevaluated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrainClosedEvidence {
    close: BrainJournalClose,
    admissions: u16,
    accepted: u16,
    feedback: u16,
    reserved: u64,
    reported: u64,
    original_tools: bool,
    input_estimates_recorded: bool,
}
impl BrainClosedHistory {
    /// Reopens only the bounded known names in an independently selected original end.
    /// Root bytes must match the separately selected root. Use on an ordinary thread.
    /// # Errors
    /// Rejects missing/changed/reordered sources, identity, extent or stage failures.
    pub fn read_from(
        root: &BrainRecord,
        close: &BrainRecord,
        directory: &Path,
        scope: BrainRecordScope,
        clock: kinetra_core::ClockId,
    ) -> Result<Self, BrainRecordError> {
        let members = crate::brain_record_close::members(close)?;
        let objects = members
            .into_iter()
            .map(|(kind, attempt)| {
                BrainRecord::read(&directory.join(name(kind, attempt)?), scope, clock)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let verified = BrainJournalClose::verify(close, &objects)?;
        if crate::brain_record_store::encode(&objects[0].0)?
            != crate::brain_record_store::encode(&root.0)?
        {
            return Err(BrainRecordError::Binding);
        }
        Ok(Self {
            objects: objects.into_boxed_slice(),
            close: verified,
        })
    }
    /// Returns original producer extent and explicit last stage, not task success.
    #[must_use]
    pub const fn closure(&self) -> BrainJournalClose {
        self.close
    }
    /// Borrows original objects; they are historical data and confer no permission.
    #[must_use]
    pub fn objects(&self) -> &[BrainRecord] {
        &self.objects
    }
    /// Locates an original finite stage; missing outcomes remain absent.
    #[must_use]
    pub fn record(&self, attempt: u16, kind: BrainRecordKind) -> Option<&BrainRecord> {
        self.objects
            .iter()
            .find(|r| r.attempt() == attempt && r.kind() == kind)
    }
    /// Checks all original requests against original messages, limits and reservations.
    /// Accounts accepted responses, including rejected proposals and opaque content.
    /// Stops message advancement at unconfirmed feedback. Producer closure preserves
    /// failure/pending tails; their local rejection/cancellation cause is not replayed.
    /// # Errors
    /// Rejects renewed counters/limits, missing checks, changed messages/tool snapshots,
    /// malformed accepted responses, repeated identities or inconsistent feedback.
    pub fn verify(&self) -> Result<BrainClosedEvidence, BrainRecordError> {
        let mut scan = self.scan()?;
        for attempt in 0..self.close.attempts() {
            scan.turn(self, attempt)?;
        }
        Ok(scan.evidence)
    }
    fn scan(&self) -> Result<Scan<'_>, BrainRecordError> {
        let root = &self.objects[0];
        crate::brain_record::profile::Mode::read(root)?;
        crate::brain::reservation::validate_root(root)?;
        crate::brain::window::recorded(root)?;
        if root.payload()["representation"] != "runifold-normalized-v1"
            || root.payload()["raw_http"] != false
        {
            return Err(BrainRecordError::Binding);
        }
        let context = root.payload()["original_context"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= MAX_CONTEXT_BYTES)
            .ok_or(BrainRecordError::Binding)?;
        Ok(Scan {
            messages: crate::brain::initial_messages(context),
            evidence: BrainClosedEvidence {
                close: self.close,
                admissions: 0,
                accepted: 0,
                feedback: 0,
                reserved: 0,
                reported: 0,
                original_tools: self.close.attempts() != 0,
                input_estimates_recorded: crate::brain::input_budget::recorded_profile(root)?,
            },
            accepted: Vec::new(),
            ids: Vec::new(),
            calls: Vec::new(),
            prior: root.recorded_nanos(),
            tool_calls: 0,
        })
    }
    /// Replays the original checked prefix without querying a service or executing an action.
    pub(crate) fn verified_messages_before(
        &self,
        next: u16,
    ) -> Result<Vec<Message>, BrainRecordError> {
        if next > self.close.attempts() {
            return Err(BrainRecordError::Binding);
        }
        let mut scan = self.scan()?;
        for attempt in 0..next {
            scan.turn(self, attempt)?;
        }
        Ok(scan.messages)
    }
    /// Associates every accepted navigation invocation with complete original Worker
    /// input/response/local-write evidence, in original model order. At least one
    /// completed navigation action is required. Cached duplicate
    /// deliveries are excluded from the count. Use on an ordinary non-control thread.
    /// First verifies the whole model admission/message history and Worker closure.
    /// This proves historical byte association only: not source authentication,
    /// observation freshness/authority, physical success or real provider execution.
    /// # Errors
    /// Rejects pending/unbound actions, missing/substituted feedback, reordered input,
    /// failed writes, and any original Worker invocation absent from model bindings.
    pub fn verify_worker_feedback(
        &self,
        close: &kinetra_protocol::TaskCommandCloseRecord,
        records: &[kinetra_protocol::TaskCommandRecord],
    ) -> Result<u16, BrainRecordError> {
        use kinetra_protocol::TaskCommandEvent;
        self.verify()?;
        close
            .require_closed_history(records)
            .map_err(|_| BrainRecordError::Binding)?;
        let mut associated = Vec::with_capacity(crate::MAX_MODEL_ATTEMPTS);
        for attempt in 0..self.close.attempts() {
            let Some(decision) = self.record(attempt, BrainRecordKind::Decision) else {
                continue;
            };
            if decision.payload()["accepted"] != true {
                continue;
            }
            let response = self
                .record(attempt, BrainRecordKind::Response)
                .ok_or(BrainRecordError::Binding)?;
            let value: ModelResponse = serde_json::from_value(response.payload().clone())
                .map_err(BrainRecordError::Json)?;
            if !value
                .content
                .iter()
                .any(|part| matches!(part,ContentPart::ToolCall(call) if call.name=="invoke_skill"))
            {
                continue;
            }
            let get = |kind| self.record(attempt, kind).ok_or(BrainRecordError::Binding);
            let request: ModelRequest =
                serde_json::from_value(get(BrainRecordKind::Request)?.payload()["request"].clone())
                    .map_err(BrainRecordError::Json)?;
            let call = value
                .content
                .iter()
                .find_map(|part| {
                    if let ContentPart::ToolCall(call) = part {
                        Some(call)
                    } else {
                        None
                    }
                })
                .ok_or(BrainRecordError::Binding)?;
            if crate::brain_record_tools::feedback_error(
                get(BrainRecordKind::Request)?,
                &request,
                call,
            )? {
                continue; // Original schema correction is data, not an accepted action.
            }
            let action = crate::BrainActionBinding::verify(
                &self.objects[0],
                get(BrainRecordKind::Request)?,
                response,
                decision,
                get(BrainRecordKind::ActionBinding)?,
            )?;
            let command = action.worker_command()?;
            let original = records.iter().filter_map(|record| {
                if matches!(record.event(),TaskCommandEvent::Input { bytes, complete:true } if bytes.as_slice()==command.as_bytes())
                    && original_response(records, record.input_index()) {
                    Some(record.input_index())
                } else { None }
            }).collect::<Vec<_>>();
            if original.len() != 1
                || associated
                    .last()
                    .is_some_and(|previous| *previous >= original[0])
            {
                return Err(BrainRecordError::Binding);
            }
            action.verify_worker_feedback(
                close,
                records,
                original[0],
                get(BrainRecordKind::ToolResult)?,
                get(BrainRecordKind::ToolResultDecision)?,
            )?;
            associated.push(original[0]);
        }
        require_worker_extent(records, &associated)?;
        u16::try_from(associated.len()).map_err(|_| BrainRecordError::Capacity)
    }
}
fn require_worker_extent(
    records: &[kinetra_protocol::TaskCommandRecord],
    associated: &[u16],
) -> Result<(), BrainRecordError> {
    use kinetra_protocol::TaskCommandEvent;
    for record in records {
        if let TaskCommandEvent::Input { bytes, .. } = record.event() {
            let verb = bytes
                .split(u8::is_ascii_whitespace)
                .find(|part| !part.is_empty());
            if matches!(verb, Some(b"invoke" | b"invoke-once"))
                    && !associated.contains(&record.input_index())
                    && !records.iter().any(|r| r.input_index()==record.input_index() && matches!(r.event(),
                        TaskCommandEvent::Response { original_input:Some(original), .. } if associated.contains(original)))
                {
                    return Err(BrainRecordError::Binding);
                }
        }
    }
    if associated.is_empty() {
        return Err(BrainRecordError::Binding);
    }
    Ok(())
}
fn original_response(records: &[kinetra_protocol::TaskCommandRecord], input: u16) -> bool {
    records.iter().any(|record| {
        record.input_index() == input
            && matches!(
                record.event(),
                kinetra_protocol::TaskCommandEvent::Response {
                    original_input: None,
                    ..
                }
            )
    })
}
impl BrainClosedEvidence {
    /// Producer end and explicit pending/failure status; not a physical result.
    #[must_use]
    pub const fn closure(self) -> BrainJournalClose {
        self.close
    }
    /// Original requests with checked message continuity and admission accounting.
    #[must_use]
    pub const fn admissions(self) -> u16 {
        self.admissions
    }
    /// Whether the original estimate profile and all admitted request estimates were verified.
    /// Legacy histories return false. Empty histories only validate the original profile.
    #[must_use]
    pub const fn input_estimates_recorded(self) -> bool {
        self.input_estimates_recorded
    }
    /// Accepted response accounting; absent or rejected decisions are excluded.
    #[must_use]
    pub const fn accepted_decisions(self) -> u16 {
        self.accepted
    }
    /// Original tool results whose continuation decision was accepted and checked.
    #[must_use]
    pub const fn confirmed_feedback(self) -> u16 {
        self.feedback
    }
    /// Original reservation, including failed or pending final admission.
    #[must_use]
    pub const fn reserved_tokens(self) -> u64 {
        self.reserved
    }
    /// Original reported usage committed by accepted responses only.
    #[must_use]
    pub const fn reported_tokens(self) -> u64 {
        self.reported
    }
    /// Whether consistent original tool snapshots exist for every original request.
    /// False is unknown, never renewed capability authority.
    #[must_use]
    pub const fn original_tools_recorded(self) -> bool {
        self.original_tools
    }
}
struct Scan<'a> {
    evidence: BrainClosedEvidence,
    messages: Vec<Message>,
    accepted: Vec<BrainBudgetTurn<'a>>,
    ids: Vec<String>,
    calls: Vec<String>,
    prior: u64,
    tool_calls: u64,
}
impl<'a> Scan<'a> {
    fn turn(
        &mut self,
        history: &'a BrainClosedHistory,
        attempt: u16,
    ) -> Result<(), BrainRecordError> {
        let root = &history.objects[0];
        let request = history
            .record(attempt, BrainRecordKind::Request)
            .ok_or(BrainRecordError::Binding)?;
        let first = history
            .record(0, BrainRecordKind::Request)
            .ok_or(BrainRecordError::Binding)?;
        if request.payload().get("original_tools") != first.payload().get("original_tools") {
            return Err(BrainRecordError::Binding);
        }
        self.evidence.original_tools &= crate::brain_record_tools::original(request)?.is_some();
        let normalized = admit(
            root,
            request,
            &self.messages,
            self.prior,
            self.evidence.reserved,
            self.tool_calls,
            first,
        )?;
        crate::brain_record_tools::offered(request, &normalized)?;
        self.evidence.admissions += 1;
        self.evidence.reserved = number(request, "admission_tokens")?;
        let Some(response) = history.record(attempt, BrainRecordKind::Response) else {
            return Ok(());
        };
        let Some(decision) = history.record(attempt, BrainRecordKind::Decision) else {
            return Ok(());
        };
        if decision.payload()["accepted"] != true {
            return Ok(());
        }
        self.response(history, request, &normalized, response, decision)
    }
    fn response(
        &mut self,
        history: &'a BrainClosedHistory,
        request: &'a BrainRecord,
        normalized: &ModelRequest,
        response: &'a BrainRecord,
        decision: &'a BrainRecord,
    ) -> Result<(), BrainRecordError> {
        let root = &history.objects[0];
        self.accepted
            .push(BrainBudgetTurn::new(request, response, decision));
        let budget = BrainBudgetHistory::verify(root, &self.accepted)?;
        let value: ModelResponse =
            serde_json::from_value(response.payload().clone()).map_err(BrainRecordError::Json)?;
        let id = value.id.as_deref().ok_or(BrainRecordError::Binding)?;
        if self.ids.iter().any(|old| old == id)
            || value
                .content
                .iter()
                .any(|p| !crate::brain_record::observable_content(p, &value.model.provider))
        {
            return Err(BrainRecordError::Binding);
        }
        if let Some(binding) = history.record(request.attempt(), BrainRecordKind::ActionBinding) {
            crate::BrainActionBinding::verify(root, request, response, decision, binding)?;
        }
        self.ids.push(id.to_owned());
        self.evidence.accepted += 1;
        self.evidence.reported = budget.reported_tokens();
        self.tool_calls = budget.tool_calls();
        self.messages.push(
            Message::new(Role::Assistant, value.content.clone())
                .map_err(|_| BrainRecordError::Binding)?,
        );
        self.prior = decision.recorded_nanos();
        if let Some(call) = value.content.iter().find_map(|p| {
            if let ContentPart::ToolCall(c) = p {
                Some(c)
            } else {
                None
            }
        }) {
            self.feedback(history, request, normalized, call, id)?;
        }
        crate::brain_record_store::payload(
            &self.messages,
            crate::brain_record::profile::Mode::read(root)?
                .history()
                .capacity(),
        )?;
        Ok(())
    }
    fn feedback(
        &mut self,
        history: &BrainClosedHistory,
        request: &BrainRecord,
        normalized: &ModelRequest,
        call: &runifold::model::ToolCall,
        id: &str,
    ) -> Result<(), BrainRecordError> {
        if self.calls.contains(&call.id) {
            return Err(BrainRecordError::Binding);
        }
        self.calls.push(call.id.clone());
        let is_error = crate::brain_record_tools::feedback_error(request, normalized, call)?;
        let Some(result) = history.record(request.attempt(), BrainRecordKind::ToolResult) else {
            return Ok(());
        };
        let text = result.payload()["original_result"]
            .as_str()
            .filter(|s| s.len() <= MAX_CONTEXT_BYTES)
            .ok_or(BrainRecordError::Binding)?;
        if result.payload() != &json!({"response_id":id,"call_id":call.id,"original_result":text}) {
            return Err(BrainRecordError::Binding);
        }
        let Some(confirm) = history.record(request.attempt(), BrainRecordKind::ToolResultDecision)
        else {
            return Ok(());
        };
        if confirm.payload()["accepted"] != true {
            return Ok(());
        }
        let checked = confirm.checked_nanos().ok_or(BrainRecordError::Binding)?;
        if checked < result.recorded_nanos()
            || checked >= number(&history.objects[0], "deadline_nanos")?
            || confirm.payload() != &json!({"accepted":true})
        {
            return Err(BrainRecordError::Binding);
        }
        self.messages.push(
            crate::brain::feedback_message(&call.id, &call.name, text, is_error)
                .map_err(BrainRecordError::ModelBoundary)?,
        );
        self.prior = confirm.recorded_nanos();
        self.evidence.feedback += 1;
        Ok(())
    }
}
fn name(kind: BrainRecordKind, attempt: u16) -> Result<String, BrainRecordError> {
    if kind == BrainRecordKind::Root {
        return Ok("root.json".into());
    }
    let suffix = match kind {
        BrainRecordKind::Request => "request",
        BrainRecordKind::Response => "response",
        BrainRecordKind::Decision => "decision",
        BrainRecordKind::ProviderFailure => "provider-failure",
        BrainRecordKind::InvocationAborted => "aborted",
        BrainRecordKind::ActionBinding => "action-binding",
        BrainRecordKind::ToolResult => "tool-result",
        BrainRecordKind::ToolResultDecision => "tool-result-decision",
        _ => return Err(BrainRecordError::Binding),
    };
    if attempt as usize >= crate::MAX_MODEL_ATTEMPTS {
        return Err(BrainRecordError::Capacity);
    }
    Ok(format!("attempt-{attempt:02}-{suffix}.json"))
}
fn number(record: &BrainRecord, key: &str) -> Result<u64, BrainRecordError> {
    record.payload()[key]
        .as_u64()
        .ok_or(BrainRecordError::Binding)
}
fn admit(
    root: &BrainRecord,
    record: &BrainRecord,
    messages: &[Message],
    prior: u64,
    reserved: u64,
    tools: u64,
    first: &BrainRecord,
) -> Result<ModelRequest, BrainRecordError> {
    let deadline = number(root, "deadline_nanos")?;
    let checked = record.checked_nanos().ok_or(BrainRecordError::Binding)?;
    crate::brain_record::profile::request(root, record)?;
    let maximum = number(first, "maximum_tokens")?;
    if checked < prior
        || checked >= deadline
        || maximum == 0
        || number(record, "maximum_tokens")? != maximum
    {
        return Err(BrainRecordError::Binding);
    }
    let request: ModelRequest = serde_json::from_value(record.payload()["request"].clone())
        .map_err(BrainRecordError::Json)?;
    crate::brain::input_budget::verify(root, record, &request)?;
    crate::brain::window::verify(root, &request, messages)?;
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
    let original = crate::brain_record_store::payload(&request, MAX_CONTEXT_BYTES)?;
    let reserved = reserved
        .checked_add(crate::brain::reservation::verify(root, record, &request)?)
        .ok_or(BrainRecordError::Capacity)?;
    if request.model != config.reference()
        || request.generation.max_output_tokens != Some(MAX_OUTPUT_TOKENS)
        || original != record.payload()["request"]
        || reserved > maximum
        || number(record, "admission_tokens")? != reserved
        || number(record, "admission_turns")? != u64::from(record.attempt()) + 1
        || number(record, "admission_tool_calls")? != tools
    {
        return Err(BrainRecordError::Binding);
    }
    Ok(request)
}
