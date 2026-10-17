//! Association of original normalized records; not replayed admission or authority.
use crate::{
    AllowedTools, BrainConfig, BrainProvider, BrainRecord, BrainRecordError, BrainRecordKind,
    BrainRecordScope, ToolArguments, ToolCall, ToolKind,
};
use kinetra_core::{InvocationId, SessionId, TaskId};
use runifold::model::{ContentPart, FinishReason, ModelRequest, ModelResponse};
use serde_json::json;

/// Original proposal association reconstructed without provider, clock renewal or execution.
/// Does not verify prior-turn budgets, offered state, deadline admission or device outcomes.
#[derive(Debug)]
pub struct BrainActionBinding {
    scope: BrainRecordScope,
    response: String,
    call: ToolCall,
    invocation: InvocationId,
    clock: String,
    attempt: u16,
    bound_at: u64,
}
impl BrainActionBinding {
    /// Associates independently reopened original root/request/response/decision/binding.
    /// Returns typed observable arguments only, not permission or an accepted live turn.
    /// # Errors
    /// Rejects mismatched scope/clock/attempt/time, model, kinds, ambiguous tools,
    /// raw arguments, changed proposal fields, private reasoning or authority claims.
    pub fn verify(
        root: &BrainRecord,
        request: &BrainRecord,
        response: &BrainRecord,
        decision: &BrainRecord,
        binding: &BrainRecord,
    ) -> Result<Self, BrainRecordError> {
        kinds(root, request, response, decision, binding)?;
        if root.payload()["representation"] != "runifold-normalized-v1"
            || root.payload()["raw_http"] != false
        {
            return Err(BrainRecordError::Binding);
        }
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
        let original: ModelRequest = serde_json::from_value(request.payload()["request"].clone())
            .map_err(BrainRecordError::Json)?;
        let normalized: ModelResponse =
            serde_json::from_value(response.payload().clone()).map_err(BrainRecordError::Json)?;
        if crate::brain_record_store::payload(&normalized, crate::MAX_RESPONSE_BYTES)?
            != *response.payload()
            || crate::brain_record_store::payload(&original, crate::MAX_CONTEXT_BYTES)?
                != request.payload()["request"]
            || original
                .tools
                .iter()
                .filter(|tool| tool.name == "invoke_skill")
                .count()
                != 1
            || original.model != config.reference()
            || normalized.model != original.model
            || normalized.finish_reason != FinishReason::ToolCalls
            || normalized.content.is_empty()
            || normalized.content.len() > 16
            || !normalized.warnings.is_empty()
            || crate::brain_record::reasoning_text(response.payload())
        {
            return Err(BrainRecordError::Binding);
        }
        let id = normalized
            .id
            .as_deref()
            .filter(|id| valid(id))
            .ok_or(BrainRecordError::Binding)?;
        let call = proposal(&normalized)?;
        if decision.payload() != &json!({"accepted":true,"response_id":id,"call_id":call.call_id()})
        {
            return Err(BrainRecordError::Binding);
        }
        let invocation = InvocationId::from_u128(identity(
            binding.payload()["invocation_id"]
                .as_str()
                .ok_or(BrainRecordError::Binding)?,
        )?);
        if binding.payload() != &action(id, &call, invocation)? {
            return Err(BrainRecordError::Binding);
        }
        Ok(Self {
            scope: BrainRecordScope::new(
                TaskId::from_u128(identity(&root.0.task)?),
                SessionId::from_u128(identity(&root.0.session)?),
            )?,
            response: id.into(),
            call,
            invocation,
            clock: binding.0.clock.clone(),
            attempt: binding.attempt(),
            bound_at: binding.recorded_nanos(),
        })
    }
    /// Returns independently bound original task/session; never authentication.
    #[must_use]
    pub const fn scope(&self) -> BrainRecordScope {
        self.scope
    }
    /// Returns original provider response identity.
    #[must_use]
    pub fn response_id(&self) -> &str {
        &self.response
    }
    /// Returns original provider call identity.
    #[must_use]
    pub fn call_id(&self) -> &str {
        self.call.call_id()
    }
    /// Returns the six validated original proposal arguments; not current state.
    #[must_use]
    pub fn arguments(&self) -> &ToolArguments {
        self.call.arguments()
    }
    /// Returns recorded worker invocation identity, still requiring independent worker evidence.
    #[must_use]
    pub const fn invocation_id(&self) -> InvocationId {
        self.invocation
    }

    /// Associates original worker input/output with the model's recorded feedback.
    /// Requires independently reopened complete worker command history. This proves
    /// byte association and a completed local write, never remote delivery, physical
    /// success, producer authentication, current permission or whole-model replay.
    /// Worker and model clocks are separate epochs and are not compared.
    /// # Errors
    /// Rejects incomplete history, substituted input/result, duplicate delivery,
    /// failed local write, changed scope or unaccepted model continuation.
    pub fn verify_worker_feedback(
        &self,
        close: &kinetra_protocol::TaskCommandCloseRecord,
        records: &[kinetra_protocol::TaskCommandRecord],
        input_index: u16,
        result: &BrainRecord,
        decision: &BrainRecord,
    ) -> Result<(), BrainRecordError> {
        use kinetra_protocol::TaskCommandEvent;
        close
            .require_closed_history(records)
            .map_err(|_| BrainRecordError::Binding)?;
        let mut source = None;
        let mut feedback = None;
        let mut written = false;
        for record in records.iter().filter(|r| r.input_index() == input_index) {
            if record.scope().task_id() != self.scope.task_id()
                || record.scope().session_id() != self.scope.session_id()
            {
                return Err(BrainRecordError::Binding);
            }
            match record.event() {
                TaskCommandEvent::Input {
                    bytes,
                    complete: true,
                } => source = Some(bytes),
                TaskCommandEvent::Response {
                    bytes,
                    original_input: None,
                } => feedback = Some(bytes),
                TaskCommandEvent::LocalWritePrepared => {}
                TaskCommandEvent::LocalWriteCompleted => written = true,
                _ => return Err(BrainRecordError::Binding),
            }
        }
        let original = self.worker_command()?;
        if source.map(Vec::as_slice) != Some(original.as_bytes()) || !written {
            return Err(BrainRecordError::Binding);
        }
        let feedback = feedback.ok_or(BrainRecordError::Binding)?;
        let mut at = self.bound_at;
        for (record, kind) in [
            (result, BrainRecordKind::ToolResult),
            (decision, BrainRecordKind::ToolResultDecision),
        ] {
            if record.kind() != kind
                || record.attempt() != self.attempt
                || record.0.clock != self.clock
                || record.0.task != format!("{:032x}", self.scope.task_id().as_u128())
                || record.0.session != format!("{:032x}", self.scope.session_id().as_u128())
                || record.recorded_nanos() < at
            {
                return Err(BrainRecordError::Binding);
            }
            at = record.recorded_nanos();
        }
        if result.payload()
            != &json!({"response_id":self.response_id(),"call_id":self.call_id(),"original_result":feedback})
            || decision.payload() != &json!({"accepted":true})
        {
            return Err(BrainRecordError::Binding);
        }
        Ok(())
    }
    pub(super) fn worker_command(&self) -> Result<String, BrainRecordError> {
        let ToolArguments::InvokeSkill {
            context_id,
            skill_id,
            entity_id,
            skill_revision,
            scene_revision,
            state_version,
        } = self.arguments()
        else {
            return Err(BrainRecordError::Binding);
        };
        let context = u64::try_from(context_id.as_u128()).map_err(|_| BrainRecordError::Binding)?;
        let hex = |s: &str| {
            s.bytes()
                .flat_map(|b| {
                    let digits = b"0123456789abcdef";
                    [
                        char::from(digits[usize::from(b >> 4)]),
                        char::from(digits[usize::from(b & 15)]),
                    ]
                })
                .collect::<String>()
        };
        Ok(format!(
            "invoke-once {:032x} {:032x} {} {} {:032x} {} {:032x} {:032x} {} {} {}\n",
            self.scope.task_id().as_u128(),
            self.scope.session_id().as_u128(),
            hex(self.response_id()),
            hex(self.call_id()),
            entity_id.as_u128(),
            context,
            self.invocation.as_u128(),
            skill_id.as_u128(),
            skill_revision.get(),
            scene_revision.get(),
            state_version.get()
        ))
    }
}
fn kinds(
    root: &BrainRecord,
    request: &BrainRecord,
    response: &BrainRecord,
    decision: &BrainRecord,
    binding: &BrainRecord,
) -> Result<(), BrainRecordError> {
    if root.kind() != BrainRecordKind::Root {
        return Err(BrainRecordError::Binding);
    }
    let mut at = root.recorded_nanos();
    for (record, kind) in [
        (request, BrainRecordKind::Request),
        (response, BrainRecordKind::Response),
        (decision, BrainRecordKind::Decision),
        (binding, BrainRecordKind::ActionBinding),
    ] {
        if record.kind() != kind
            || record.0.task != root.0.task
            || record.0.session != root.0.session
            || record.0.clock != root.0.clock
            || record.attempt() != request.attempt()
            || record.recorded_nanos() < at
        {
            return Err(BrainRecordError::Binding);
        }
        at = record.recorded_nanos();
    }
    Ok(())
}
fn proposal(response: &ModelResponse) -> Result<ToolCall, BrainRecordError> {
    let mut candidate = None;
    for part in &response.content {
        match part {
            ContentPart::ToolCall(call) => {
                if candidate.is_some() || !valid(&call.id) || call.name != "invoke_skill" {
                    return Err(BrainRecordError::Binding);
                }
                let raw = call
                    .raw_arguments
                    .clone()
                    .unwrap_or_else(|| call.arguments.to_string());
                if crate::json::decode(raw.as_bytes()).map_err(BrainRecordError::ModelBoundary)?
                    != call.arguments
                {
                    return Err(BrainRecordError::Binding);
                }
                candidate = Some(
                    AllowedTools::new(&[ToolKind::InvokeSkill])
                        .map_err(BrainRecordError::ModelBoundary)?
                        .parse(&call.name, &raw, &call.id)
                        .map_err(BrainRecordError::ModelBoundary)?,
                );
            }
            ContentPart::Text { .. } | ContentPart::Reasoning(_) => {}
            ContentPart::ProviderOpaque(_)
                if crate::brain::reasoning::encrypted_item(part, &response.model.provider) => {}
            _ => return Err(BrainRecordError::Binding),
        }
    }
    candidate.ok_or(BrainRecordError::Binding)
}
pub(super) fn action(
    response: &str,
    call: &ToolCall,
    invocation: InvocationId,
) -> Result<serde_json::Value, BrainRecordError> {
    let ToolArguments::InvokeSkill {
        context_id,
        skill_id,
        entity_id,
        skill_revision,
        scene_revision,
        state_version,
    } = call.arguments()
    else {
        return Err(BrainRecordError::Binding);
    };
    Ok(
        json!({"response_id":response,"call_id":call.call_id(),"invocation_id":format!("{:032x}",invocation.as_u128()),"arguments":{"context_id":format!("{:032x}",context_id.as_u128()),"skill_id":format!("{:032x}",skill_id.as_u128()),"entity_id":format!("{:032x}",entity_id.as_u128()),"skill_revision":skill_revision.get(),"scene_revision":scene_revision.get(),"state_version":state_version.get()},"execution_authority":false}),
    )
}
fn identity(s: &str) -> Result<u128, BrainRecordError> {
    if s.len() != 32
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(BrainRecordError::Binding);
    }
    u128::from_str_radix(s, 16)
        .ok()
        .filter(|n| *n != 0)
        .ok_or(BrainRecordError::Binding)
}
fn valid(s: &str) -> bool {
    !s.is_empty() && s.len() <= 256 && s.bytes().all(|b| b.is_ascii_graphic())
}
