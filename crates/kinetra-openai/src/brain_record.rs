//! Task-scoped, finite non-control records; no resumption or execution authority.
use crate::{BrainConfig, ModelTurn, OpenAiError, brain_record_store as store};
use kinetra_core::{ClockId, InvocationId, SessionId, TaskId};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    error::Error,
    fmt,
    path::{Path, PathBuf},
    time::Instant,
};

#[path = "brain_record_profile.rs"]
pub(super) mod profile;

/// Independent caller-bound task/session identity; never authentication.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrainRecordScope {
    task: TaskId,
    session: SessionId,
}
impl BrainRecordScope {
    /// Validates nonzero original identities; no device or task permission is created.
    /// # Errors
    /// Rejects reserved zero identities.
    pub fn new(task: TaskId, session: SessionId) -> Result<Self, BrainRecordError> {
        if task.as_u128() == 0 || session.as_u128() == 0 {
            return Err(BrainRecordError::Binding);
        }
        Ok(Self { task, session })
    }
    /// Returns the original immutable task identity.
    #[must_use]
    pub const fn task_id(self) -> TaskId {
        self.task
    }
    /// Returns the original immutable session identity.
    #[must_use]
    pub const fn session_id(self) -> SessionId {
        self.session
    }
}
/// Original record stage, not execution progress or physical success.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BrainRecordKind {
    /// Original binding, context and recorder deadline.
    Root,
    /// Original producer end and exact ordered object manifest; never task success.
    Close,
    /// Full normalized Runifold request, durably stored before provider invocation.
    Request,
    /// Full permitted normalized response, before proposal acceptance.
    Response,
    /// Provider failure category; provider messages/headers are excluded.
    ProviderFailure,
    /// Original local cancellation/expiry after recording, before provider entry.
    InvocationAborted,
    /// Original accepted/rejected adapter decision.
    Decision,
    /// Original trusted caller's tool result, before conversation continuation.
    ToolResult,
    /// Immutable model proposal to original worker invocation binding, before submission.
    ActionBinding,
    /// Original acceptance/rejection of that tool-result delivery.
    ToolResultDecision,
}
/// Typed recording fault; its original IO/JSON/join cause remains available.
#[derive(Debug)]
pub enum BrainRecordError {
    /// Task, session, clock, model, context, or original deadline differs.
    Binding,
    /// Fixed record or attempt ceiling was exceeded.
    Capacity,
    /// Recording is poisoned or its original attempt stage is wrong.
    State,
    /// Noncanonical original file bytes or unsupported version.
    Noncanonical,
    /// Plain or unsupported reasoning content cannot cross the recording boundary.
    UnrecordableReasoning,
    /// An immutable original file operation failed; partial files remain.
    Io {
        /// Original file operation stage.
        stage: &'static str,
        /// Original platform IO failure.
        cause: std::io::Error,
    },
    /// Normalized JSON failed to encode or decode.
    Json(serde_json::Error),
    /// Bounded unique-object decoding failed.
    ModelBoundary(OpenAiError),
    /// No Tokio runtime is present for the dedicated recording worker.
    NoRuntime,
    /// Recording handoff exceeded five seconds; its original worker may still finish.
    Timeout,
    /// Dedicated blocking worker failed; continuation remains poisoned.
    Worker(tokio::task::JoinError),
}
impl fmt::Display for BrainRecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { stage, cause } => write!(f, "model recording {stage}: {cause}"),
            Self::Json(_) => f.write_str("model recording JSON rejected"),
            Self::ModelBoundary(_) => f.write_str("model recording object rejected"),
            other => write!(f, "model recording rejected: {other:?}"),
        }
    }
}
impl Error for BrainRecordError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { cause, .. } => Some(cause),
            Self::Json(e) => Some(e),
            Self::ModelBoundary(e) => Some(e),
            Self::Worker(e) => Some(e),
            _ => None,
        }
    }
}
#[derive(Debug)]
enum Phase {
    Closed,
    Ready,
    Request,
    Response,
    Tool {
        response: String,
        call: crate::ToolCall,
    },
    BoundTool {
        response: String,
        call: crate::ToolCall,
    },
    ToolResult,
    Failed,
}
/// One original recording owner, finite to 24 attempts and exclusive new files.
/// All IO/sync/reopen work runs on Tokio blocking workers. Cancellation during
/// a write poisons continuation even if the worker finishes its original file.
/// This is normalized object evidence, not raw HTTP, producer authentication,
/// hardware success, durable idempotent task resumption or a complete task journal.
pub struct BrainCallJournal {
    directory: PathBuf,
    scope: BrainRecordScope,
    clock: ClockId,
    start: Instant,
    deadline: Instant,
    config: BrainConfig,
    context: String,
    attempts: u16,
    phase: Phase,
    entries: Vec<crate::brain_record_close::Entry>,
    publication_uncertain: bool,
    profile: profile::Mode,
}
impl BrainCallJournal {
    /// Creates an exclusive recording root before any recorded provider call.
    /// Caller independently selects task/session and a fresh recorder clock epoch.
    /// # Errors
    /// Rejects context, expired deadline, existing destinations, IO or lost workers.
    pub async fn create(
        scope: BrainRecordScope,
        clock: ClockId,
        config: &BrainConfig,
        context: &str,
        deadline: Instant,
        directory: &Path,
    ) -> Result<Self, BrainRecordError> {
        Self::create_profile(
            scope,
            clock,
            config,
            context,
            deadline,
            directory,
            profile::Mode::Navigation,
        )
        .await
    }
    /// Creates a bounded learning recorder with the original 250,000 token ceiling.
    /// Learning requests require an exact learning tool snapshot; legacy roots stay capped
    /// at their original navigation limit. This supplies no task or device authority.
    /// # Errors
    /// Rejects the same identity, context, deadline, exclusive path and IO failures as `create`.
    pub async fn create_learning(
        scope: BrainRecordScope,
        clock: ClockId,
        config: &BrainConfig,
        context: &str,
        deadline: Instant,
        directory: &Path,
    ) -> Result<Self, BrainRecordError> {
        Self::create_profile(
            scope,
            clock,
            config,
            context,
            deadline,
            directory,
            profile::Mode::Learning,
        )
        .await
    }
    /// Creates a distinct learning-memory recording root without upgrading legacy roots.
    /// Uses the same original learning budget and read-only Memory tool family.
    /// # Errors
    /// Rejects identity, context, deadline, existing destination and recording IO faults.
    pub async fn create_learning_memory(
        scope: BrainRecordScope,
        clock: ClockId,
        config: &BrainConfig,
        context: &str,
        deadline: Instant,
        directory: &Path,
    ) -> Result<Self, BrainRecordError> {
        Self::create_profile(
            scope,
            clock,
            config,
            context,
            deadline,
            directory,
            profile::Mode::LearningMemory,
        )
        .await
    }
    /// Creates an explicit compact-v2 learning Memory root, preserving original limits.
    /// Use with [`crate::LearningMemoryBinding::project_compact`]; v1 roots and their
    /// deterministic projections remain readable without reinterpretation.
    /// # Errors
    /// Rejects invalid identity, context, deadline, existing destination and recording IO.
    pub async fn create_learning_memory_compact(
        scope: BrainRecordScope,
        clock: ClockId,
        config: &BrainConfig,
        context: &str,
        deadline: Instant,
        directory: &Path,
    ) -> Result<Self, BrainRecordError> {
        Self::create_profile(
            scope,
            clock,
            config,
            context,
            deadline,
            directory,
            profile::Mode::LearningMemoryCompact,
        )
        .await
    }
    /// Creates an explicit learning-Context root without upgrading older profiles.
    /// The original learning budget and tool family remain bounded; the root grants
    /// neither Worker work nor execution permission.
    /// # Errors
    /// Rejects identity, context, deadline, existing destination or recording IO faults.
    pub async fn create_learning_context(
        scope: BrainRecordScope,
        clock: ClockId,
        config: &BrainConfig,
        context: &str,
        deadline: Instant,
        directory: &Path,
    ) -> Result<Self, BrainRecordError> {
        Self::create_profile(
            scope,
            clock,
            config,
            context,
            deadline,
            directory,
            profile::Mode::LearningContext,
        )
        .await
    }
    /// Creates the explicit v2 learning Context root with bounded source-linked history.
    /// Old v1 Context roots retain their original message/storage representation.
    /// # Errors
    /// Rejects invalid scope/context/deadline, existing paths and recording failures.
    pub async fn create_learning_context_window(
        scope: BrainRecordScope,
        clock: ClockId,
        config: &BrainConfig,
        context: &str,
        deadline: Instant,
        directory: &Path,
    ) -> Result<Self, BrainRecordError> {
        Self::create_profile(
            scope,
            clock,
            config,
            context,
            deadline,
            directory,
            profile::Mode::LearningContextWindow,
        )
        .await
    }
    /// Creates the explicit v3 Context root for non-executing unknown-tool rejections.
    /// New roots declare lossless window v7 and the original model budget.
    /// Closed legacy v3/window-v6 roots remain unchanged and replayable.
    /// # Errors
    /// Rejects invalid scope/context/deadline, existing paths and recording failures.
    pub async fn create_learning_context_recovery(
        scope: BrainRecordScope,
        clock: ClockId,
        config: &BrainConfig,
        context: &str,
        deadline: Instant,
        directory: &Path,
    ) -> Result<Self, BrainRecordError> {
        Self::create_profile(
            scope,
            clock,
            config,
            context,
            deadline,
            directory,
            profile::Mode::LearningContextRecovery,
        )
        .await
    }
    /// Creates an explicit v4 root and selected decision-state and current-offer window v25.
    /// Does not enable devices, renew original budgets or authenticate source data.
    /// # Errors
    /// Rejects invalid recording scope/context/deadline and existing output paths.
    pub async fn create_learning_evidence(
        scope: BrainRecordScope,
        clock: ClockId,
        config: &BrainConfig,
        context: &str,
        deadline: Instant,
        directory: &Path,
    ) -> Result<Self, BrainRecordError> {
        Self::create_profile(
            scope,
            clock,
            config,
            context,
            deadline,
            directory,
            profile::Mode::LearningEvidence,
        )
        .await
    }
    /// Creates an explicit v5 task with charged private research-document reads.
    /// Original task/model budgets, source time and all execution boundaries remain unchanged.
    /// # Errors
    /// Rejects foreign tools/scope, malformed original task/context and expired deadlines.
    pub async fn create_learning_research(
        scope: BrainRecordScope,
        clock: ClockId,
        config: &BrainConfig,
        context: &str,
        deadline: Instant,
        directory: &Path,
    ) -> Result<Self, BrainRecordError> {
        Self::create_profile(
            scope,
            clock,
            config,
            context,
            deadline,
            directory,
            profile::Mode::LearningResearch,
        )
        .await
    }
    /// Creates an explicit v6 task with charged, explicitly selected source excerpts.
    /// Original task/model budgets, source time and all execution boundaries remain unchanged.
    /// # Errors
    /// Rejects foreign tools/scope, malformed original task/context and expired deadlines.
    pub async fn create_learning_reference(
        scope: BrainRecordScope,
        clock: ClockId,
        config: &BrainConfig,
        context: &str,
        deadline: Instant,
        directory: &Path,
    ) -> Result<Self, BrainRecordError> {
        Self::create_profile(
            scope,
            clock,
            config,
            context,
            deadline,
            directory,
            profile::Mode::LearningReference,
        )
        .await
    }
    /// Creates an explicit v7 task requiring review of all fetched sources with charged, explicitly selected source excerpts.
    /// Original task/model budgets, source time and all execution boundaries remain unchanged.
    /// # Errors
    /// Rejects foreign tools/scope, malformed original task/context and expired deadlines.
    pub async fn create_learning_reference_review(
        scope: BrainRecordScope,
        clock: ClockId,
        config: &BrainConfig,
        context: &str,
        deadline: Instant,
        directory: &Path,
    ) -> Result<Self, BrainRecordError> {
        Self::create_profile(
            scope,
            clock,
            config,
            context,
            deadline,
            directory,
            profile::Mode::LearningReferenceReview,
        )
        .await
    }
    async fn create_profile(
        scope: BrainRecordScope,
        clock: ClockId,
        config: &BrainConfig,
        context: &str,
        deadline: Instant,
        directory: &Path,
        profile: profile::Mode,
    ) -> Result<Self, BrainRecordError> {
        tokio::runtime::Handle::try_current().map_err(|_| BrainRecordError::NoRuntime)?;
        let start = Instant::now();
        let lifetime = deadline
            .checked_duration_since(start)
            .ok_or(BrainRecordError::Binding)?;
        if context.is_empty() || context.len() > crate::MAX_CONTEXT_BYTES || lifetime.is_zero() {
            return Err(BrainRecordError::Capacity);
        }
        let mut root = json!({"provider":format!("{:?}",config.provider()),"model":config.model(),"original_context":context,"deadline_nanos":u64::try_from(lifetime.as_nanos()).map_err(|_|BrainRecordError::Capacity)?,"representation":"runifold-normalized-v1","raw_http":false,"input_budget_profile":crate::brain::input_budget::profile(),"reservation_profile":crate::brain::reservation::profile(),"message_window_profile":crate::brain::window::profile()});
        profile.annotate(&mut root);
        annotate_window_profile(profile, &mut root);
        let mut journal = Self {
            directory: directory.to_owned(),
            scope,
            clock,
            start,
            deadline,
            config: config.clone(),
            context: context.into(),
            attempts: 0,
            phase: Phase::Failed,
            entries: Vec::with_capacity(crate::brain_record_close::MAX_RECORDS),
            publication_uncertain: false,
            profile,
        };
        let dir = journal.directory.clone();
        blocking(move || store::initialize(&dir)).await?;
        journal
            .write("root.json".into(), BrainRecordKind::Root, 0, root)
            .await?;
        journal.phase = Phase::Ready;
        Ok(journal)
    }
    /// Returns the immutable original task/session scope.
    #[must_use]
    pub const fn scope(&self) -> BrainRecordScope {
        self.scope
    }
    /// Returns the independent original recorder clock identity.
    #[must_use]
    pub const fn clock_id(&self) -> ClockId {
        self.clock
    }
    /// Returns consumed request attempts, including recording/provider failures.
    #[must_use]
    pub const fn attempts(&self) -> u16 {
        self.attempts
    }
    /// Returns whether recording failure or cancellation prevented continuation.
    #[must_use]
    pub fn is_poisoned(&self) -> bool {
        matches!(
            self.phase,
            Phase::Failed | Phase::Request | Phase::Response | Phase::ToolResult
        )
    }
    pub(super) fn binding(
        &self,
        scope: Option<BrainRecordScope>,
        config: &BrainConfig,
        context: &str,
        deadline: Instant,
        maximum_tokens: u64,
        rules: profile::ConversationRules,
    ) -> Result<(), BrainRecordError> {
        self.profile.check_maximum(maximum_tokens)?;
        if rules != self.profile.rules()
            || scope != Some(self.scope)
            || config.provider() != self.config.provider()
            || config.model() != self.config.model()
            || context != self.context
            || deadline != self.deadline
        {
            return Err(BrainRecordError::Binding);
        }
        if self.is_poisoned() || matches!(self.phase, Phase::Closed) {
            return Err(BrainRecordError::State);
        }
        Ok(())
    }
    pub(super) async fn request(
        &mut self,
        request: &runifold::model::ModelRequest,
        context: &runifold::model::ModelCallContext,
        usage: runifold::Usage,
        maximum_tokens: u64,
        checked: Instant,
        original_tools: &crate::AllowedTools,
    ) -> Result<(), BrainRecordError> {
        self.profile.check_maximum(maximum_tokens)?;
        self.profile.check_tools(original_tools)?;
        if !matches!(self.phase, Phase::Ready)
            || self.attempts as usize >= crate::MAX_MODEL_ATTEMPTS
            || usage.turns != u64::from(self.attempts) + 1
        {
            return Err(BrainRecordError::State);
        }
        self.phase = Phase::Failed;
        self.attempts += 1;
        let original = store::payload(request, crate::MAX_CONTEXT_BYTES)?;
        let payload = json!({"request":original,"runifold_invocation":context.invocation_id().to_string(),"runifold_run":context.run_id().map(|id|id.to_string()),"admission_turns":usage.turns,"admission_tokens":usage.tokens,"admission_tool_calls":usage.tool_calls,"maximum_tokens":maximum_tokens,"original_tools":original_tools.schemas(),"input_budget":crate::brain::input_budget::request_record(request).map_err(BrainRecordError::ModelBoundary)?,"reservation":crate::brain::reservation::request_record()});
        self.write_at(
            self.name("request"),
            BrainRecordKind::Request,
            self.attempts - 1,
            payload,
            Some(checked),
        )
        .await?;
        self.phase = Phase::Request;
        Ok(())
    }
    pub(super) async fn response(
        &mut self,
        response: &runifold::model::ModelResponse,
    ) -> Result<(), BrainRecordError> {
        if !matches!(self.phase, Phase::Request) {
            return Err(BrainRecordError::State);
        }
        self.phase = Phase::Failed;
        if response.content.iter().any(|part| {
            matches!(part,runifold::model::ContentPart::Reasoning(r) if r.text.is_some())
                || crate::brain::reasoning::unsupported_recording(part, &response.model.provider)
        }) {
            return Err(BrainRecordError::UnrecordableReasoning);
        }
        let payload = store::payload(response, crate::MAX_RESPONSE_BYTES)?;
        if reasoning_text(&payload) {
            return Err(BrainRecordError::UnrecordableReasoning);
        }
        self.write(
            self.name("response"),
            BrainRecordKind::Response,
            self.attempts - 1,
            payload,
        )
        .await?;
        self.phase = Phase::Response;
        Ok(())
    }
    pub(super) async fn abort(&mut self, reason: &'static str) -> Result<(), BrainRecordError> {
        if !matches!(self.phase, Phase::Request) {
            return Err(BrainRecordError::State);
        }
        self.phase = Phase::Failed;
        self.write(
            self.name("aborted"),
            BrainRecordKind::InvocationAborted,
            self.attempts - 1,
            json!({"reason":reason,"provider_entered":false}),
        )
        .await
    }
    pub(super) async fn provider_failure(
        &mut self,
        kind: &runifold::model::ModelErrorKind,
    ) -> Result<(), BrainRecordError> {
        if !matches!(self.phase, Phase::Request) {
            return Err(BrainRecordError::State);
        }
        self.phase = Phase::Failed;
        self.write(
            self.name("provider-failure"),
            BrainRecordKind::ProviderFailure,
            self.attempts - 1,
            json!({"category":kind}),
        )
        .await
    }
    pub(super) async fn decision(
        &mut self,
        result: &Result<ModelTurn, OpenAiError>,
        checked: Instant,
    ) -> Result<(), BrainRecordError> {
        if !matches!(self.phase, Phase::Response) {
            return Err(BrainRecordError::State);
        }
        self.phase = Phase::Failed;
        let (data, next) = match result {
            Ok(turn) => {
                let response = turn.response_id().to_owned();
                let call = turn.tool_call().cloned();
                let next = call.as_ref().map_or(Phase::Ready, |c| Phase::Tool {
                    response: response.clone(),
                    call: c.clone(),
                });
                (
                    json!({"accepted":true,"response_id":response,"call_id":call.as_ref().map(crate::ToolCall::call_id)}),
                    next,
                )
            }
            Err(error) => (
                json!({"accepted":false,"rejection":rejection(error)}),
                Phase::Failed,
            ),
        };
        self.write_at(
            self.name("decision"),
            BrainRecordKind::Decision,
            self.attempts - 1,
            data,
            Some(checked),
        )
        .await?;
        self.phase = next;
        Ok(())
    }
    /// Durably binds the exact accepted invocation proposal before worker submission.
    /// The invocation must come from the independently observed worker state. This
    /// records causality only; it grants no permission and never resumes an action.
    /// # Errors
    /// Rejects a foreign/changed turn, non-invocation tool, zero identity, repeated
    /// binding, failed IO or cancellation. Failed publication poisons continuation.
    pub async fn bind_action(
        &mut self,
        turn: &ModelTurn,
        invocation: InvocationId,
    ) -> Result<(), BrainRecordError> {
        let Phase::Tool { response, call } = &self.phase else {
            return Err(BrainRecordError::State);
        };
        if response != turn.response_id()
            || turn.tool_call() != Some(call)
            || invocation.as_u128() == 0
        {
            return Err(BrainRecordError::Binding);
        }
        let payload = crate::brain_record_binding::action(response, call, invocation)?;
        let response = response.clone();
        let call = call.clone();
        self.phase = Phase::Failed;
        self.write(
            self.name("action-binding"),
            BrainRecordKind::ActionBinding,
            self.attempts - 1,
            payload,
        )
        .await?;
        self.phase = Phase::BoundTool { response, call };
        Ok(())
    }
    pub(super) async fn tool_result(
        &mut self,
        call_id: &str,
        result: &str,
    ) -> Result<(), BrainRecordError> {
        let (Phase::Tool { response, call } | Phase::BoundTool { response, call }) = &self.phase
        else {
            return Err(BrainRecordError::State);
        };
        if matches!(&self.phase, Phase::Tool { .. })
            && matches!(call.arguments(), crate::ToolArguments::InvokeSkill { .. })
        {
            return Err(BrainRecordError::State);
        }
        if call.call_id() != call_id {
            return Err(BrainRecordError::Binding);
        }
        if result.len() > crate::MAX_CONTEXT_BYTES {
            return Err(BrainRecordError::Capacity);
        }
        let payload =
            json!({"response_id":response,"call_id":call.call_id(),"original_result":result});
        self.phase = Phase::Failed;
        self.write(
            self.name("tool-result"),
            BrainRecordKind::ToolResult,
            self.attempts - 1,
            payload,
        )
        .await?;
        self.phase = Phase::ToolResult;
        Ok(())
    }
    pub(super) async fn tool_decision(
        &mut self,
        result: &Result<(), OpenAiError>,
        checked: Instant,
    ) -> Result<(), BrainRecordError> {
        if !matches!(self.phase, Phase::ToolResult) {
            return Err(BrainRecordError::State);
        }
        self.phase = Phase::Failed;
        let data = match result {
            Ok(()) => json!({"accepted":true}),
            Err(e) => json!({"accepted":false,"rejection":rejection(e)}),
        };
        self.write_at(
            self.name("tool-result-decision"),
            BrainRecordKind::ToolResultDecision,
            self.attempts - 1,
            data,
            Some(checked),
        )
        .await?;
        if result.is_ok() {
            self.phase = Phase::Ready;
        }
        Ok(())
    }
    /// Ends this original producer once, retaining exact ordered original objects.
    /// Pending provider/feedback outcomes remain explicitly pending; no task success,
    /// resumption or authentication is established. Call after stopping device work.
    /// # Errors
    /// Rejects repeat close, uncertain publication, incomplete counts/stages or IO.
    pub async fn close(&mut self, end: crate::BrainJournalEnd) -> Result<(), BrainRecordError> {
        if matches!(self.phase, Phase::Closed) || self.publication_uncertain {
            return Err(BrainRecordError::State);
        }
        crate::brain_record_close::check_entries(&self.entries, self.attempts)?;
        let data = json!({"producer_closed":true,"end":end,"attempts":self.attempts,"records":self.entries});
        self.phase = Phase::Closed;
        self.write(
            "close.json".into(),
            BrainRecordKind::Close,
            self.attempts.saturating_sub(1),
            data,
        )
        .await
    }
    fn name(&self, suffix: &str) -> String {
        format!("attempt-{:02}-{suffix}.json", self.attempts - 1)
    }
    async fn write(
        &mut self,
        name: String,
        kind: BrainRecordKind,
        attempt: u16,
        payload: Value,
    ) -> Result<(), BrainRecordError> {
        self.write_at(name, kind, attempt, payload, None).await
    }
    async fn write_at(
        &mut self,
        name: String,
        kind: BrainRecordKind,
        attempt: u16,
        payload: Value,
        checked: Option<Instant>,
    ) -> Result<(), BrainRecordError> {
        if kind != BrainRecordKind::Close
            && self.entries.len() >= crate::brain_record_close::MAX_RECORDS
        {
            return Err(BrainRecordError::Capacity);
        }
        let checked_nanos = checked
            .map(|at| {
                at.checked_duration_since(self.start)
                    .ok_or(BrainRecordError::Binding)
                    .and_then(|d| {
                        u64::try_from(d.as_nanos()).map_err(|_| BrainRecordError::Capacity)
                    })
            })
            .transpose()?;
        let at_nanos = u64::try_from(self.start.elapsed().as_nanos())
            .map_err(|_| BrainRecordError::Capacity)?;
        let frame = store::Frame {
            version: 1,
            task: format!("{:032x}", self.scope.task.as_u128()),
            session: format!("{:032x}", self.scope.session.as_u128()),
            clock: format!("{:032x}", self.clock.get()),
            at_nanos,
            attempt,
            kind,
            checked_nanos,
            payload,
        };
        let dir = self.directory.clone();
        let scope = self.scope;
        let clock = self.clock;
        let entry = crate::brain_record_close::Entry::from_frame(&frame)?;
        self.publication_uncertain = true;
        blocking(move || store::publish(&dir, &name, &frame, scope, clock)).await?;
        self.publication_uncertain = false;
        if kind != BrainRecordKind::Close {
            self.entries.push(entry);
        }
        Ok(())
    }
}
pub(super) fn observable_content(part: &runifold::model::ContentPart, provider: &str) -> bool {
    match part {
        runifold::model::ContentPart::Text { .. } | runifold::model::ContentPart::ToolCall(_) => {
            true
        }
        runifold::model::ContentPart::Reasoning(r) => r.text.is_none(),
        runifold::model::ContentPart::ProviderOpaque(_) => {
            crate::brain::reasoning::encrypted_item(part, provider)
        }
        _ => false,
    }
}
pub(super) fn reasoning_text(value: &Value) -> bool {
    match value {
        Value::Array(v) => v.iter().any(reasoning_text),
        Value::Object(v) => {
            // Namespaced provider data may carry plaintext reasoning outside the
            // normalized ReasoningPart. Permit opaque signatures, never its body.
            let tagged = ["type", "kind"].iter().any(|key| {
                v.get(*key).and_then(Value::as_str).is_some_and(|tag| {
                    tag.contains("reasoning") || tag.contains("chain_of_thought")
                })
            });
            (tagged
                && ["text", "content", "delta", "summary"].iter().any(|key| {
                    v.get(*key)
                        .is_some_and(|body| !body.is_null() && body != "" && body != &json!([]))
                }))
                || v.iter().any(|(k, x)| {
                    matches!(
                        k.as_str(),
                        "reasoning_content" | "reasoning_text" | "chain_of_thought"
                    ) && !x.is_null()
                        || k == "summary" && x.as_array().is_some_and(|a| !a.is_empty())
                        || reasoning_text(x)
                })
        }
        _ => false,
    }
}
fn rejection(e: &OpenAiError) -> &'static str {
    match e {
        OpenAiError::Cancelled => "cancelled",
        OpenAiError::Deadline => "deadline",
        OpenAiError::Capacity => "capacity",
        OpenAiError::ToolIdentity => "tool_identity",
        OpenAiError::ParallelTools => "parallel_tools",
        OpenAiError::InvalidTool => "invalid_tool",
        OpenAiError::InvalidResponse => "invalid_response",
        OpenAiError::PendingTool => "pending_tool",
        OpenAiError::UncertainResponse => "uncertain_response",
        _ => "boundary_failure",
    }
}

async fn blocking(
    work: impl FnOnce() -> Result<(), BrainRecordError> + Send + 'static,
) -> Result<(), BrainRecordError> {
    tokio::runtime::Handle::try_current().map_err(|_| BrainRecordError::NoRuntime)?;
    let worker = tokio::task::spawn_blocking(work);
    tokio::time::timeout(std::time::Duration::from_secs(5), worker)
        .await
        .map_err(|_| BrainRecordError::Timeout)?
        .map_err(BrainRecordError::Worker)?
}

fn current_review_profile(history: crate::brain::window::HistoryMode) -> Option<Value> {
    use crate::brain::window::{self, HistoryMode};
    match history {
        HistoryMode::LearningReviewCorrection => Some(window::learning_review_correction_profile()),
        HistoryMode::LearningCandidateBudget => Some(window::learning_candidate_budget_profile()),
        HistoryMode::LearningCandidateMaterial => {
            Some(window::learning_candidate_material_profile())
        }
        HistoryMode::LearningReferenceAlternatives => {
            Some(window::learning_reference_alternatives_profile())
        }
        HistoryMode::LearningReferenceRole => Some(window::learning_reference_role_profile()),
        HistoryMode::LearningSearchOutcome => Some(window::learning_search_outcome_profile()),
        HistoryMode::LearningCandidateReference => {
            Some(window::learning_candidate_reference_profile())
        }
        HistoryMode::LearningEvidencePairs => Some(window::learning_evidence_pairs_profile()),
        HistoryMode::LearningSearchBalance => Some(window::learning_search_balance_profile()),
        HistoryMode::LearningReviewDuplicates => Some(window::learning_review_duplicates_profile()),
        HistoryMode::LearningResearchChoice => Some(window::learning_research_choice_profile()),
        HistoryMode::LearningStrictTools => Some(window::learning_strict_tools_profile()),
        _ => None,
    }
}
fn annotate_window_profile(profile: profile::Mode, root: &mut Value) {
    if profile.history().is_learning() {
        root["message_window_profile"] = crate::brain::window::learning_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningFeedbackCompact {
        root["message_window_profile"] = crate::brain::window::learning_feedback_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningEvidence {
        root["message_window_profile"] = crate::brain::window::learning_evidence_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningEvidenceDictionary {
        root["message_window_profile"] =
            crate::brain::window::learning_evidence_dictionary_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningEvidenceStream {
        root["message_window_profile"] = crate::brain::window::learning_evidence_stream_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningEvidenceNotes {
        root["message_window_profile"] = crate::brain::window::learning_evidence_notes_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningEvidenceOffers {
        root["message_window_profile"] = crate::brain::window::learning_evidence_offers_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningEvidenceThin {
        root["message_window_profile"] = crate::brain::window::learning_evidence_thin_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningEvidenceRecovery {
        root["message_window_profile"] = crate::brain::window::learning_evidence_recovery_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningEvidenceRequired {
        root["message_window_profile"] = crate::brain::window::learning_evidence_required_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningEvidenceProgress {
        root["message_window_profile"] = crate::brain::window::learning_evidence_progress_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningEvidenceReadView {
        root["message_window_profile"] =
            crate::brain::window::learning_evidence_read_view_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningEvidenceContextLedger {
        root["message_window_profile"] =
            crate::brain::window::learning_evidence_context_ledger_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningEvidenceSourceStage {
        root["message_window_profile"] =
            crate::brain::window::learning_evidence_source_stage_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningEvidenceToolPurpose {
        root["message_window_profile"] =
            crate::brain::window::learning_evidence_tool_purpose_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningEvidenceQueryContract {
        root["message_window_profile"] =
            crate::brain::window::learning_evidence_query_contract_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningEvidenceSharedMetadata {
        root["message_window_profile"] =
            crate::brain::window::learning_evidence_shared_metadata_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningResearchWindow {
        root["message_window_profile"] =
            crate::brain::window::learning_evidence_research_window_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningNativeSelections {
        root["message_window_profile"] = crate::brain::window::learning_native_selections_profile();
    }
    if let Some(value) = current_review_profile(profile.history()) {
        root["message_window_profile"] = value;
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningSourceHandles {
        root["message_window_profile"] = crate::brain::window::learning_source_handles_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningReadBudget {
        root["message_window_profile"] = crate::brain::window::learning_read_budget_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningLiteralSource {
        root["message_window_profile"] = crate::brain::window::learning_literal_source_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningSearchScope {
        root["message_window_profile"] = crate::brain::window::learning_search_scope_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningResearchDecision {
        root["message_window_profile"] = crate::brain::window::learning_research_decision_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningReviewArguments {
        root["message_window_profile"] = crate::brain::window::learning_review_arguments_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningDocumentProgress {
        root["message_window_profile"] = crate::brain::window::learning_document_progress_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningReviewedSources {
        root["message_window_profile"] = crate::brain::window::learning_reviewed_sources_profile();
    }
    if profile.history() == crate::brain::window::HistoryMode::LearningRetainedReference {
        root["message_window_profile"] =
            crate::brain::window::learning_retained_reference_profile();
    }
}
