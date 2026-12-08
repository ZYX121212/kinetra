//! Local development simulation session. Only bounded semantic commands cross IO.
use super::{AutonomousSim, OwnerError, setup};
use kinetra_core::{
    ClockId, PrincipalId, SessionId, TaskDeclaration, TaskId, TaskIdentity, TaskLimits,
    VisitAndReturnGoal, WorldEntityId,
};
use kinetra_protocol::{TaskCommandEvent as Event, TaskCommandReason as Reason};
use kinetra_runtime::TaskPlanPhase;
use std::{
    io::{self, BufRead, Write},
    sync::mpsc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[path = "brain_goal_feedback.rs"]
mod goal_feedback;
use goal_feedback::{finish_settlement_reporting, settled_reply};

#[derive(Debug)]
enum Command {
    State,
    Context,
    Memory(Box<str>),
    Record,
    Progress,
    Model,
    Invoke {
        entity: WorldEntityId,
        context: u64,
    },
    BoundInvoke {
        entity: WorldEntityId,
        context: u64,
        invocation: u128,
    },
    OnceInvoke(Box<super::brain_calls::Call>),
    Stop,
}
impl Command {
    fn parse(line: &str) -> Result<Self, OwnerError> {
        let fields: Vec<_> = line.split_ascii_whitespace().collect();
        match fields.as_slice() {
            ["record"] => Ok(Self::Record),
            ["model"] => Ok(Self::Model),
            ["state"] => Ok(Self::State),
            ["context"] => Ok(Self::Context),
            ["memory-hex", encoded]
                if encoded.is_ascii() && encoded.len() <= 512 && encoded.len() % 2 == 0 =>
            {
                let bytes = (0..encoded.len())
                    .step_by(2)
                    .map(|index| {
                        u8::from_str_radix(&encoded[index..index + 2], 16)
                            .map_err(|_| OwnerError::Scope)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let text = String::from_utf8(bytes).map_err(|_| OwnerError::Scope)?;
                kinetra_core::MemorySearchTerms::new(&text).map_err(|_| OwnerError::Scope)?;
                Ok(Self::Memory(text.into_boxed_str()))
            }

            ["memory", words @ ..] if line.len() <= 263 => {
                Ok(Self::Memory(words.join(" ").into_boxed_str()))
            }
            ["progress"] => Ok(Self::Progress),
            ["stop"] => Ok(Self::Stop),
            ["invoke", entity, context]
                if entity.len() == 32 && entity.bytes().all(|b| b.is_ascii_hexdigit()) =>
            {
                let entity = u128::from_str_radix(entity, 16).map_err(|_| OwnerError::Scope)?;
                let context = context.parse().map_err(|_| OwnerError::Scope)?;
                if entity == 0 || context == 0 {
                    return Err(OwnerError::Scope);
                }
                Ok(Self::Invoke {
                    entity: WorldEntityId::from_u128(entity),
                    context,
                })
            }
            ["invoke-bound", entity, context, invocation] => {
                let Self::Invoke { entity, context } =
                    Self::parse(&format!("invoke {entity} {context}"))?
                else {
                    return Err(OwnerError::Scope);
                };
                if invocation.len() != 32
                    || !invocation
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                {
                    return Err(OwnerError::Scope);
                }
                let invocation =
                    u128::from_str_radix(invocation, 16).map_err(|_| OwnerError::Scope)?;
                if invocation == 0 {
                    return Err(OwnerError::Scope);
                }
                Ok(Self::BoundInvoke {
                    entity,
                    context,
                    invocation,
                })
            }
            ["invoke-once", fields @ ..] => Ok(Self::OnceInvoke(Box::new(
                super::brain_calls::Call::parse(fields)?,
            ))),
            _ => Err(OwnerError::Scope),
        }
    }
}
struct Input {
    index: u16,
    received: kinetra_core::Timestamp,
    bytes: Vec<u8>,
    complete: bool,
    fault: Option<Reason>,
}
struct Envelope {
    input: Input,
    command: Result<Command, OwnerError>,
}
/// Operator-selected Sim stimulus; models cannot request or reset it.
struct SceneChange {
    enabled: bool,
    applied: bool,
}
impl SceneChange {
    fn apply(
        &mut self,
        owner: &mut AutonomousSim,
        at: kinetra_core::Timestamp,
    ) -> Result<bool, OwnerError> {
        if !self.enabled || self.applied {
            return Ok(false);
        }
        let active = owner.active.ok_or(OwnerError::Scope)?;
        if !matches!(
            owner.steps[active.slot].phase(),
            kinetra_runtime::MotionExecutionPhase::Active
                | kinetra_runtime::MotionExecutionPhase::AwaitingObservation
                | kinetra_runtime::MotionExecutionPhase::AwaitingVerification
        ) {
            return Ok(false);
        }
        // Actual motion must precede the changed observation; do not fake a failure.
        let observed = owner.feedback(at)?;
        if observed.velocity().is_stationary() {
            return Ok(false);
        }
        let anchor = owner.goal.home_anchor().state().pose();
        let moved = (observed.pose().x_meters() - anchor.x_meters()).abs()
            + (observed.pose().y_meters() - anchor.y_meters()).abs();
        if moved < 0.01 {
            return Ok(false);
        }
        let index = owner
            .entities()
            .iter()
            .position(|id| *id == active.entity)
            .filter(|index| *index < 2)
            .ok_or(OwnerError::Scope)?;
        let old = owner.truth[index];
        let changed = kinetra_core::PlanarPose::new(
            old.frame(),
            old.x_meters() + 0.1,
            old.y_meters(),
            old.heading_radians(),
        )
        .map_err(|_| OwnerError::Scope)?;
        let remaining = owner
            .task
            .declaration()
            .identity()
            .deadline()
            .as_nanos()
            .checked_sub(at.as_nanos())
            .ok_or(OwnerError::Scope)?;
        owner.truth[index] = changed;
        // The existing bounded catalog publishes a new source version; dispatch
        // detects the old selection and uses its original permitted fallback stop.
        if let Err(error) =
            owner.publish_truth(at, Duration::from_nanos(remaining.min(30_000_000_000)))
        {
            owner.cancel(at)?;
            return Err(error);
        }
        self.applied = true;
        Ok(true)
    }
}
fn ingress(
    tx: &mpsc::SyncSender<Envelope>,
    closed: &mpsc::SyncSender<kinetra_protocol::TaskCommandIngressEnd>,
    origin: Instant,
    clock: ClockId,
    wake_owner: &thread::Thread,
) {
    let input = io::stdin();
    let mut input = input.lock();
    for index in 0..64 {
        let mut bytes = Vec::with_capacity(1536);
        let mut fault = None;
        let mut source_error = None;
        loop {
            let available = match input.fill_buf() {
                Ok(bytes) => bytes,
                Err(error) => {
                    source_error = Some(OwnerError::Setup {
                        stage: "local ingress read",
                        source: Box::new(error),
                    });
                    fault = Some(Reason::ReadFailure);
                    break;
                }
            };
            if available.is_empty() {
                if bytes.is_empty() {
                    report_ingress(
                        closed,
                        index,
                        kinetra_protocol::TaskCommandIngressEndReason::Eof,
                        origin,
                        clock,
                    );
                    return;
                }
                fault = Some(Reason::IncompleteInput);
                break;
            }
            let n = available
                .iter()
                .position(|b| *b == b'\n')
                .map_or(available.len(), |n| n + 1);
            if bytes.len() + n > 1536 {
                bytes.extend_from_slice(&available[..1536 - bytes.len()]);
                fault = Some(Reason::IncompleteInput);
                break;
            }
            bytes.extend_from_slice(&available[..n]);
            input.consume(n);
            if bytes.last() == Some(&b'\n') {
                break;
            }
        }
        let received = crate::app::control_timestamp(origin, clock);
        let command = if let Some(error) = source_error {
            Err(error)
        } else if fault.is_some() {
            Err(OwnerError::Scope)
        } else {
            std::str::from_utf8(&bytes)
                .map_err(|_| OwnerError::Scope)
                .and_then(Command::parse)
        };
        let failed = command.is_err();
        if failed || index == 63 {
            let reason = if fault == Some(Reason::ReadFailure) {
                kinetra_protocol::TaskCommandIngressEndReason::ReadFailure
            } else if failed {
                kinetra_protocol::TaskCommandIngressEndReason::RejectedInput
            } else {
                kinetra_protocol::TaskCommandIngressEndReason::InputLimit
            };
            // Publish the finite original count before sending its final input.
            // A frame which never reaches the consumer remains a detectable count gap.
            report_ingress(closed, index + 1, reason, origin, clock);
        }
        let sent = tx.send(Envelope {
            input: Input {
                index,
                received,
                complete: fault.is_none(),
                fault,
                bytes,
            },
            command,
        });
        wake_owner.unpark();
        if sent.is_err() || failed {
            return;
        }
    }
}
fn report_ingress(
    closed: &mpsc::SyncSender<kinetra_protocol::TaskCommandIngressEnd>,
    produced: u16,
    reason: kinetra_protocol::TaskCommandIngressEndReason,
    origin: Instant,
    clock: ClockId,
) {
    if let Ok(end) = kinetra_protocol::TaskCommandIngressEnd::new(
        produced,
        crate::app::control_timestamp(origin, clock),
        reason,
    ) {
        let _ = closed.try_send(end);
    }
}
fn observe(
    evidence: &mut Option<super::evidence::EvidenceCapture>,
    input: &Input,
    event: Event,
    at: kinetra_core::Timestamp,
) -> Result<(), OwnerError> {
    if let Some(capture) = evidence.as_mut() {
        capture.command_record(input.index, input.received, at, event)?;
    }
    Ok(())
}
fn observe_input(
    evidence: &mut Option<super::evidence::EvidenceCapture>,
    input: &Input,
    at: kinetra_core::Timestamp,
) -> Result<(), OwnerError> {
    observe(
        evidence,
        input,
        Event::Input {
            bytes: input.bytes.clone(),
            complete: input.complete,
        },
        at,
    )
}
fn respond(
    evidence: &mut Option<super::evidence::EvidenceCapture>,
    input: &Input,
    result: &str,
    original: Option<u16>,
    now: &impl Fn() -> kinetra_core::Timestamp,
) -> Result<(), OwnerError> {
    observe(
        evidence,
        input,
        Event::Response {
            bytes: result.to_owned(),
            original_input: original,
        },
        now(),
    )?;
    observe(evidence, input, Event::LocalWritePrepared, now())?;
    if let Err(error) = emit(result) {
        // Preserve the original stdout failure if its failure record also cannot persist.
        let _ = observe(evidence, input, Event::LocalWriteFailed, now());
        return Err(error);
    }
    observe(evidence, input, Event::LocalWriteCompleted, now())
}

fn emit(value: &str) -> Result<(), OwnerError> {
    let mut output = io::stdout().lock();
    setup::build("local response", writeln!(output, "{value}"))?;
    setup::build("local response flush", output.flush())
}
fn progress(owner: &mut AutonomousSim, at: kinetra_core::Timestamp) -> Result<String, OwnerError> {
    let feedback = owner.feedback(at)?;
    let targets = owner.task.declaration().goal().targets();
    let remaining = targets
        .iter()
        .filter(|target| !owner.goal.visited(**target))
        .map(|target| format!("\"{:032x}\"", target.as_u128()))
        .collect::<Vec<_>>()
        .join(",");
    let visited = targets
        .iter()
        .filter(|target| owner.goal.visited(**target))
        .map(|target| format!("\"{:032x}\"", target.as_u128()))
        .collect::<Vec<_>>()
        .join(",");
    Ok(format!(
        "{{\"remaining_targets\":[{remaining}],\"visited_targets\":[{visited}],\"task_completed\":{},\"stopped\":{},\"stationary\":{},\"phase\":\"{:?}\",\"recoveries\":{},\"steps\":{},\"x\":{},\"y\":{},\"observed_at_nanos\":{}}}",
        owner.phase() == TaskPlanPhase::Completed && owner.goal.completion().is_some(),
        owner.phase() == TaskPlanPhase::Stopped,
        feedback.velocity().is_stationary(),
        owner.phase(),
        owner.task.used(kinetra_runtime::TaskWorkKind::Recovery),
        owner.retained_steps,
        feedback.pose().x_meters(),
        feedback.pose().y_meters(),
        feedback.observed_at().as_nanos()
    ))
}
fn declaration(at: kinetra_core::Timestamp, nonce: u128) -> Result<TaskDeclaration, OwnerError> {
    setup::build(
        "brain task",
        TaskDeclaration::new(
            setup::build(
                "brain identity",
                TaskIdentity::new(
                    TaskId::from_u128((nonce & u128::from(u64::MAX)).max(1)),
                    SessionId::from_u128(nonce),
                    PrincipalId::from_u128(3),
                    at,
                    setup::build("brain deadline", at.checked_add(Duration::from_secs(180)))?,
                ),
            )?,
            setup::build(
                "brain goal",
                VisitAndReturnGoal::new(
                    &[WorldEntityId::from_u128(4), WorldEntityId::from_u128(5)],
                    WorldEntityId::from_u128(6),
                ),
            )?,
            TaskLimits::SIMULATION,
        ),
    )
}
/// Runs only local simulation. No production transport/authentication claim.
#[expect(
    clippy::too_many_lines,
    reason = "bounded local command lifecycle and terminal cleanup remain visible"
)]
pub(crate) fn run(args: impl Iterator<Item = String>) -> Result<(), OwnerError> {
    let mut arguments: Vec<_> = args.take(11).collect();
    if arguments.len() > 10 {
        return Err(OwnerError::Scope);
    }
    let task_memory = arguments.iter().position(|arg| {
        matches!(
            arg.as_str(),
            "--record-task-memory" | "--record-task-progress-memory"
        )
    });
    let progress_memory =
        task_memory.is_some_and(|index| arguments[index] == "--record-task-progress-memory");
    if let Some(index) = task_memory {
        arguments.remove(index);
    }
    let context_robot = context_capture::take_robot(&mut arguments)?;
    let export_experience = arguments
        .iter()
        .position(|arg| arg == "--export-sim-experience");
    if let Some(index) = export_experience {
        arguments.remove(index);
    }
    let repository = if let Some(index) = arguments
        .iter()
        .position(|arg| arg == "--memory-repository")
    {
        let path = arguments.get(index + 1).ok_or(OwnerError::Scope)?;
        if !std::path::Path::new(path).is_absolute()
            || (export_experience.is_none() && task_memory.is_none())
        {
            return Err(OwnerError::Scope);
        }
        let path = std::path::PathBuf::from(path);
        arguments.drain(index..=index + 1);
        Some(path)
    } else {
        None
    };
    let scenario = arguments
        .iter()
        .position(|arg| arg == "--scene-change-once");
    if let Some(index) = scenario {
        arguments.remove(index);
    }
    let mut scene_change = SceneChange {
        enabled: scenario.is_some(),
        applied: false,
    };
    let mut destination = match arguments.as_slice() {
        [] => None,
        [flag, path]
            if flag == "--evidence-directory"
                && std::path::Path::new(path).is_absolute()
                && !std::path::Path::new(path).exists() =>
        {
            Some(std::path::PathBuf::from(path))
        }
        _ => return Err(OwnerError::Scope),
    };
    if export_experience.is_some() && (context_robot.is_none() || destination.is_none()) {
        return Err(OwnerError::Scope);
    }
    if task_memory.is_some()
        && (repository.is_none() || destination.is_none() || context_robot.is_none())
    {
        return Err(OwnerError::Scope);
    }
    let nonce = setup::build(
        "session epoch",
        SystemTime::now().duration_since(UNIX_EPOCH),
    )?
    .as_nanos();
    let clock = ClockId::new(nonce).ok_or(OwnerError::Scope)?;
    let origin = Instant::now();
    let now = || crate::app::control_timestamp(origin, clock);
    let at = now();
    let declaration = declaration(at, nonce)?;
    let mut owner = AutonomousSim::new(declaration)?;
    // Declared before evidence, Memory, commands or any physical work. Legacy
    // retained roots keep their original outcome-only verification policy.
    owner.goal_evidence = kinetra_protocol::TaskGoalEvidencePolicy::IndependentObservation;
    let mut evidence: Option<super::evidence::EvidenceCapture> = None;
    let context_queries = context_robot
        .map(|robot| context_capture::bind(&owner, robot, at))
        .transpose()?;
    let mut memory_queries = repository
        .as_ref()
        .map(|directory| {
            let scope = context_queries.as_ref().ok_or(OwnerError::Scope)?.scope();
            memory_query::Queries::bind(&owner, scope, directory.clone())
        })
        .transpose()?;
    let mut context_pending = None;
    let mut progress_preparation = None;
    let mut calls = super::brain_calls::Journal::new();
    let (tx, rx) = mpsc::sync_channel(1);
    let (end_tx, end_rx) = mpsc::sync_channel(1);
    let wake_owner = thread::current();
    thread::spawn(move || {
        ingress(&tx, &end_tx, origin, clock, &wake_owner);
        drop(tx);
        wake_owner.unpark();
    });
    emit(&format!(
        "{{\"session\":\"local_simulation\",\"goal_evidence_policy\":\"independent_owner_observation_v2\",\"task_id\":\"{:032x}\",\"session_id\":\"{nonce:032x}\",\"clock_id\":\"{nonce:032x}\",\"goal\":\"visit both landmarks in any order then return to original home\",\"targets\":[\"00000000000000000000000000000004\",\"00000000000000000000000000000005\"],\"home\":\"00000000000000000000000000000006\",\"deadline_seconds\":180,\"simulation_scenario\":\"{}\"}}",
        owner.task.declaration().identity().id().as_u128(),
        if scene_change.enabled {
            "scene_change_once"
        } else {
            "nominal"
        }
    ))?;
    let result = (|| {
        loop {
            if owner.active.is_none() {
                let revision = evidence
                    .as_ref()
                    .and_then(super::evidence::EvidenceCapture::progress_revision);
                if revision.is_some() && revision != progress_preparation {
                    if let Some(queries) = memory_queries.as_mut() {
                        let hint = evidence
                            .as_ref()
                            .and_then(super::evidence::EvidenceCapture::progress_prepared)
                            .ok_or(OwnerError::Scope)?;
                        if queries.prewarm(hint)? {
                            progress_preparation = revision;
                        }
                    }
                }
            }
            if now().as_nanos() >= owner.task.declaration().identity().deadline().as_nanos() {
                owner.cancel(now())?;
                if let Some(capture) = evidence.as_mut() {
                    capture.checkpoint(&owner)?;
                }
                return Err(OwnerError::Scope);
            }
            if let Some(queries) = memory_queries.as_mut() {
                if let Some((input, archive, deadline)) = queries.poll(&owner, now)? {
                    let delivered = match memory_query::deliver(
                        &mut evidence,
                        &owner,
                        &input,
                        &archive,
                        deadline,
                        &now,
                    ) {
                        Ok(delivered) => delivered,
                        Err(error) => {
                            let _ = owner.cancel(now());
                            return Err(error);
                        }
                    };
                    queries.delivered(&delivered);
                }
            }
            if let (Some(queries), Some(memory)) =
                (context_queries.as_ref(), memory_queries.as_mut())
            {
                match context_memory::poll(
                    &mut context_pending,
                    queries,
                    memory,
                    &mut owner,
                    &now,
                    evidence.as_ref(),
                ) {
                    Ok(Some((input, archive, deadline))) => {
                        if let Err(error) = context_memory::deliver(
                            &mut evidence,
                            &owner,
                            &input,
                            &archive,
                            deadline,
                            &now,
                        ) {
                            let _ = owner.cancel(now());
                            return Err(error);
                        }
                    }
                    Ok(None) => {}
                    Err(error) => {
                        let _ = owner.cancel(now());
                        return Err(error);
                    }
                }
            }
            let Envelope { input, command } = match rx.try_recv() {
                Ok(frame) => frame,
                Err(mpsc::TryRecvError::Empty) => {
                    // Ingress and ordinary Memory completions wake this idle
                    // thread. The finite fallback still detects missed/closed
                    // producers and original expiry; no actuator tick parks here.
                    thread::park_timeout(Duration::from_millis(10));
                    continue;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    if owner.phase() != TaskPlanPhase::Completed {
                        owner.cancel(now())?;
                    }
                    if let Some(capture) = evidence.as_mut() {
                        capture.checkpoint(&owner)?;
                    }
                    return Ok(());
                }
            };
            observe_input(&mut evidence, &input, now())?;
            let command = match command {
                Ok(command) => command,
                Err(error) => {
                    observe(
                        &mut evidence,
                        &input,
                        Event::Rejected(input.fault.unwrap_or(Reason::Malformed)),
                        now(),
                    )?;
                    owner.cancel(now())?;
                    if let Some(capture) = evidence.as_mut() {
                        capture.checkpoint(&owner)?;
                    }
                    return Err(error);
                }
            };
            if destination.is_some() && !matches!(command, Command::Record | Command::Stop) {
                owner.cancel(now())?;
                return Err(OwnerError::Scope);
            }
            if matches!(command, Command::Record) && destination.is_none() {
                observe(&mut evidence, &input, Event::Rejected(Reason::Scope), now())?;
                owner.cancel(now())?;
                if let Some(capture) = evidence.as_mut() {
                    capture.checkpoint(&owner)?;
                }
                return Err(OwnerError::Scope);
            }
            let mut call_index = None;
            let original_call = if let Command::OnceInvoke(call) = &command {
                Some(call.as_ref().clone())
            } else {
                None
            };
            if let Some(call) = &original_call {
                if let Err(error) = call.require_scope(&owner) {
                    observe(&mut evidence, &input, Event::Rejected(Reason::Scope), now())?;
                    return Err(error);
                }
                match calls.lookup(call) {
                    Ok(Some(original)) => {
                        respond(
                            &mut evidence,
                            &input,
                            original,
                            calls.original_input(call)?,
                            &now,
                        )?;
                        continue;
                    }
                    Err(_) => {
                        observe(
                            &mut evidence,
                            &input,
                            Event::Rejected(Reason::CallConflict),
                            now(),
                        )?;
                        respond(
                            &mut evidence,
                            &input,
                            "{\"proposal_rejected\":true,\"executed\":false,\"call_conflict\":true}",
                            None,
                            &now,
                        )?;
                        continue;
                    }
                    Ok(None) => {}
                }
                if let Err(error) = call.require_current(&owner) {
                    observe(
                        &mut evidence,
                        &input,
                        Event::Rejected(Reason::Context),
                        now(),
                    )?;
                    return Err(error);
                }
                let index = match calls.reserve_input(call.clone(), input.index) {
                    Ok(index) => index,
                    Err(error) => {
                        observe(
                            &mut evidence,
                            &input,
                            Event::Rejected(Reason::Capacity),
                            now(),
                        )?;
                        return Err(error);
                    }
                };
                if let Some(capture) = evidence.as_mut() {
                    capture.call_record(index, "request", &call.original(), now())?;
                }
                call_index = Some(index);
            }
            let command = if let Some(call) = &original_call {
                Command::BoundInvoke {
                    entity: call.entity,
                    context: call.context,
                    invocation: call.invocation,
                }
            } else {
                command
            };
            match command {
                Command::OnceInvoke(_) => return Err(OwnerError::Scope),
                Command::Record => {
                    let path = destination.take().ok_or(OwnerError::Scope)?;
                    let mut capture =
                        super::evidence::EvidenceCapture::new_session(&owner, clock, path)?;
                    if let Some(queries) = &context_queries {
                        capture.bind_context_scope(queries.scope())?;
                    }
                    if task_memory.is_some() {
                        capture.publish_task_memory(
                            &owner,
                            repository.as_deref().ok_or(OwnerError::Scope)?,
                        )?;
                        if progress_memory {
                            capture.enable_task_progress(
                                repository.as_deref().ok_or(OwnerError::Scope)?,
                            )?;
                        }
                    }
                    let prefix = capture.checkpoint(&owner)?;
                    evidence = Some(capture);
                    observe_input(&mut evidence, &input, now())?;
                    respond(
                        &mut evidence,
                        &input,
                        &format!(
                            "{{\"recording_ready\":true,\"task_prefix\":{prefix},\"world_source_count\":0}}"
                        ),
                        None,
                        &now,
                    )?;
                }
                Command::Model => {
                    if let Err(error) = owner
                        .task
                        .reserve_work(kinetra_runtime::TaskWorkKind::ModelCall, now())
                    {
                        observe(
                            &mut evidence,
                            &input,
                            Event::Rejected(Reason::Capacity),
                            now(),
                        )?;
                        return Err(setup::task_error(error));
                    }
                    emit_checkpoint(
                        "{\"model_attempt_reserved\":true}",
                        &owner,
                        &mut evidence,
                        &input,
                        &now,
                    )?;
                }
                Command::Stop => {
                    owner.cancel(now())?;
                    let result = progress(&mut owner, now())?;
                    emit_checkpoint(&result, &owner, &mut evidence, &input, &now)?;
                    return Ok(());
                }
                Command::Progress => {
                    if let Err(error) = owner
                        .task
                        .reserve_work(kinetra_runtime::TaskWorkKind::StateQuery, now())
                    {
                        observe(
                            &mut evidence,
                            &input,
                            Event::Rejected(Reason::Capacity),
                            now(),
                        )?;
                        return Err(setup::task_error(error));
                    }
                    let result = progress(&mut owner, now())?;
                    emit_checkpoint(&result, &owner, &mut evidence, &input, &now)?;
                }
                Command::Memory(text) => {
                    let queries = memory_queries.as_mut().ok_or(OwnerError::Scope)?;
                    if let Some((input, archive, deadline)) =
                        queries.begin(&mut owner, input, &text, now)?
                    {
                        let delivered = match memory_query::deliver(
                            &mut evidence,
                            &owner,
                            &input,
                            &archive,
                            deadline,
                            &now,
                        ) {
                            Ok(delivered) => delivered,
                            Err(error) => {
                                let _ = owner.cancel(now());
                                return Err(error);
                            }
                        };
                        queries.delivered(&delivered);
                    }
                }
                Command::Context => {
                    if memory_queries
                        .as_ref()
                        .is_some_and(|memory| memory.original().is_some())
                    {
                        if context_pending.is_some() {
                            owner.cancel(now())?;
                            return Err(OwnerError::Scope);
                        }
                        let queries = context_queries.as_ref().ok_or(OwnerError::Scope)?;
                        let memory = memory_queries.as_mut().ok_or(OwnerError::Scope)?;
                        match context_memory::begin(
                            queries,
                            memory,
                            &mut owner,
                            input,
                            &now,
                            evidence.as_ref(),
                        ) {
                            Ok(context_memory::Started::Pending(pending)) => {
                                context_pending = Some(pending);
                            }
                            Ok(context_memory::Started::Ready(input, archive, deadline)) => {
                                if let Err(error) = context_memory::deliver(
                                    &mut evidence,
                                    &owner,
                                    &input,
                                    &archive,
                                    deadline,
                                    &now,
                                ) {
                                    let _ = owner.cancel(now());
                                    return Err(error);
                                }
                            }
                            Err(error) => {
                                let _ = owner.cancel(now());
                                return Err(error);
                            }
                        }
                        continue;
                    }
                    let result = (|| {
                        let queries = context_queries.as_ref().ok_or(OwnerError::Scope)?;
                        let id = kinetra_core::ContextId::new(u128::from(input.index) + 1)
                            .map_err(|_| OwnerError::Scope)?;
                        let archive = context_capture::capture(
                            queries,
                            &mut owner,
                            id,
                            &now,
                            evidence.as_ref(),
                        )?;
                        let archive = context_capture::bounded(&archive)?;
                        let result = context_capture::response(&archive)?;
                        if let Some(capture) = evidence.as_mut() {
                            capture.context_record(input.index, &archive, &owner)?;
                        }
                        Ok(result)
                    })();
                    let result = match result {
                        Ok(result) => result,
                        Err(error) => {
                            // Preserve the original query/IO failure while closing the task.
                            let _ = owner.cancel(now());
                            let _ = observe(
                                &mut evidence,
                                &input,
                                Event::Rejected(Reason::Context),
                                now(),
                            );
                            return Err(error);
                        }
                    };
                    if let Err(error) =
                        emit_checkpoint(&result, &owner, &mut evidence, &input, &now)
                    {
                        // LocalWriteFailed already records delivery failure; do not add
                        // a second incompatible command disposition after a response.
                        let _ = owner.cancel(now());
                        return Err(error);
                    }
                }
                Command::State => {
                    if let Err(error) = owner.refresh_world(now(), Duration::from_secs(30)) {
                        observe(
                            &mut evidence,
                            &input,
                            Event::Rejected(Reason::Admission),
                            now(),
                        )?;
                        return Err(error);
                    }
                    let snapshot = owner.snapshot(now())?;
                    let feedback = progress(&mut owner, now())?;
                    let metadata = state_metadata::project(&owner, &snapshot, now())?;
                    let result = format!(
                        "{{\"context_id\":\"{:032x}\",\"skill_id\":\"{:032x}\",\"skill_revision\":1,\"scene_revision\":{},\"state_version\":{},\"next_invocation_id\":\"{:032x}\",\"entities\":[\"{:032x}\",\"{:032x}\",\"{:032x}\"],\"observation\":{metadata},\"feedback\":{feedback}}}",
                        owner.world_version,
                        owner.descriptor.skill_id().as_u128(),
                        owner.world_version,
                        snapshot.version().get(),
                        owner.step_id(owner.retained_steps, 4),
                        owner.entities()[0].as_u128(),
                        owner.entities()[1].as_u128(),
                        owner.entities()[2].as_u128()
                    );
                    emit_checkpoint(&result, &owner, &mut evidence, &input, &now)?;
                }
                Command::Invoke { entity, context }
                | Command::BoundInvoke {
                    entity, context, ..
                } => {
                    if context_pending.is_some() {
                        owner.cancel(now())?;
                        return Err(OwnerError::Scope);
                    }

                    if let Command::BoundInvoke { invocation, .. } = command {
                        if invocation != owner.step_id(owner.retained_steps, 4) {
                            owner.cancel(now())?;
                            if let Some(capture) = evidence.as_mut() {
                                capture.checkpoint(&owner)?;
                            }
                            observe(
                                &mut evidence,
                                &input,
                                Event::Rejected(Reason::Invocation),
                                now(),
                            )?;
                            return Err(OwnerError::Scope);
                        }
                    }
                    if context != owner.world_version || !owner.entities().contains(&entity) {
                        owner.cancel(now())?;
                        if let Some(capture) = evidence.as_mut() {
                            capture.checkpoint(&owner)?;
                        }
                        observe(
                            &mut evidence,
                            &input,
                            Event::Rejected(Reason::Context),
                            now(),
                        )?;
                        return Err(OwnerError::Scope);
                    }
                    let selected = match owner.selection(entity, now()) {
                        Ok(selected) => selected,
                        Err(error) => {
                            observe(
                                &mut evidence,
                                &input,
                                Event::Rejected(Reason::Admission),
                                now(),
                            )?;
                            return Err(error);
                        }
                    };
                    let mut deferred = Vec::with_capacity(64);
                    let mut duplicates = Vec::with_capacity(64);
                    match owner.start_step(selected, now()) {
                        Ok(()) => {}
                        Err(OwnerError::GoalAdmission(reason)) => {
                            observe(&mut evidence, &input, Event::Rejected(Reason::Goal), now())?;
                            let feedback = progress(&mut owner, now())?;
                            let result = format!(
                                "{{\"proposal_rejected\":true,\"executed\":false,\"goal_rejection\":\"{reason}\",\"feedback\":{feedback}}}"
                            );
                            finish_call(
                                &result,
                                &owner,
                                &mut evidence,
                                &mut calls,
                                call_index,
                                std::slice::from_ref(&input),
                                &now,
                            )?;
                            continue;
                        }
                        Err(error) => {
                            // Ambiguous active admission is not an idle recording point.
                            if owner.active.is_none() {
                                observe(
                                    &mut evidence,
                                    &input,
                                    Event::Rejected(Reason::Admission),
                                    now(),
                                )?;
                            }
                            return Err(error);
                        }
                    }
                    let mut stopping = false;
                    let mut invalid_during_motion = false;
                    let mut changed_scene = false;
                    let mut ingress_error = None;
                    for _ in 0..(super::MAX_CYCLES * 3 + 6) {
                        // A stop or lost parent remains independent of the model request.
                        if !stopping {
                            match rx.try_recv() {
                                Ok(Envelope {
                                    input: next,
                                    command: Ok(Command::Stop),
                                }) => {
                                    owner.cancel(now())?;
                                    stopping = true;
                                    deferred.push((
                                        next,
                                        Some(Event::ControlAccepted(Reason::CallerStop)),
                                    ));
                                }
                                Err(mpsc::TryRecvError::Disconnected) => {
                                    owner.cancel(now())?;
                                    stopping = true;
                                }
                                Ok(Envelope {
                                    input: next,
                                    command: Ok(Command::OnceInvoke(duplicate)),
                                }) if original_call.as_ref() == Some(duplicate.as_ref()) => {
                                    deferred.push((next, None));
                                }
                                Ok(Envelope {
                                    input: next,
                                    command,
                                }) => {
                                    ingress_error = command.err();
                                    owner.cancel(now())?;
                                    stopping = true;
                                    invalid_during_motion = true;
                                    let reason =
                                        next.fault.unwrap_or(Reason::UnexpectedDuringMotion);
                                    deferred.push((next, Some(Event::Rejected(reason))));
                                }
                                Err(mpsc::TryRecvError::Empty) => {}
                            }
                        }

                        if !stopping {
                            changed_scene |= scene_change.apply(&mut owner, now())?;
                        }
                        if owner.tick(now())? {
                            break;
                        }
                        thread::sleep(Duration::from_millis(10));
                    }
                    let settled = owner.settle_step(&now);
                    // A rejected goal still owns an original settled physical child.
                    // Retain it and report the rejection before returning the error.
                    if matches!(&settled, Err(error) if !matches!(error, OwnerError::Goal { .. } | OwnerError::GoalObservation { .. }))
                    {
                        return settled.map(|_| ());
                    }
                    let reporting = (|| {
                        let result = settled_reply(
                            &mut owner,
                            &mut evidence,
                            &settled,
                            changed_scene,
                            &now,
                        )?;
                        for (queued, event) in deferred {
                            observe_input(&mut evidence, &queued, now())?;
                            if let Some(event) = event {
                                observe(&mut evidence, &queued, event, now())?;
                            } else {
                                duplicates.push(queued);
                            }
                        }
                        duplicates.insert(0, input);
                        finish_call(
                            &result,
                            &owner,
                            &mut evidence,
                            &mut calls,
                            call_index,
                            &duplicates,
                            &now,
                        )
                    })();
                    finish_settlement_reporting(settled, reporting)?;
                    if invalid_during_motion {
                        return Err(ingress_error.unwrap_or(OwnerError::Scope));
                    }
                    if owner.phase() == TaskPlanPhase::Stopped {
                        return Ok(());
                    }
                }
            }
        }
    })();
    // Never block on ingress and never archive with an active or uncaptured step.
    let closure = if owner.active.is_none() {
        evidence
            .as_mut()
            .map(|capture| {
                if let Some(queries) = context_queries.as_ref() {
                    if let Some((input, archive)) = context_memory::close(
                        &mut context_pending,
                        queries,
                        &mut owner,
                        &now,
                        Some(capture),
                    )? {
                        capture.context_record(input.index, &archive, &owner)?;
                    }
                }
                if let Some(queries) = memory_queries.as_mut() {
                    if let Some((input, archive)) = queries.close(&owner, now())? {
                        capture.memory_record(input.index, &archive, &owner)?;
                    }
                }
                capture.close(&owner, end_rx.try_recv().ok(), now())?;
                if export_experience.is_some() && result.is_ok() {
                    let retention = super::evidence::retention_now()?;
                    if let Some(path) = &repository {
                        capture.export_sim_experience_to(&owner, retention, Some(path))?;
                    } else {
                        capture.export_sim_experience(&owner, retention)?;
                    }
                }
                Ok(())
            })
            .transpose()
    } else {
        Err(OwnerError::Scope)
    };
    match result {
        Err(error) => {
            let _ = closure;
            Err(error)
        }
        Ok(()) => closure.map(|_| ()),
    }
}

fn checkpoint_value(
    value: &str,
    owner: &AutonomousSim,
    evidence: &mut Option<super::evidence::EvidenceCapture>,
) -> Result<String, OwnerError> {
    if let Some(capture) = evidence.as_mut() {
        let prefix = capture.checkpoint(owner)?;
        let body = value.strip_suffix('}').ok_or(OwnerError::Scope)?;
        let count = owner.source.next_sequence().ok_or(OwnerError::Scope)?.get();
        Ok(format!(
            "{body},\"task_prefix\":{prefix},\"world_source_count\":{count}}}"
        ))
    } else {
        Ok(value.to_owned())
    }
}
fn emit_checkpoint(
    value: &str,
    owner: &AutonomousSim,
    evidence: &mut Option<super::evidence::EvidenceCapture>,
    input: &Input,
    now: &impl Fn() -> kinetra_core::Timestamp,
) -> Result<(), OwnerError> {
    let result = checkpoint_value(value, owner, evidence)?;
    respond(evidence, input, &result, None, now)
}
fn finish_call(
    value: &str,
    owner: &AutonomousSim,
    evidence: &mut Option<super::evidence::EvidenceCapture>,
    calls: &mut super::brain_calls::Journal,
    index: Option<usize>,
    inputs: &[Input],
    now: &impl Fn() -> kinetra_core::Timestamp,
) -> Result<(), OwnerError> {
    let result = checkpoint_value(value, owner, evidence)?;
    if let Some(index) = index {
        if let Some(capture) = evidence.as_mut() {
            capture.call_record(index, "result", &result, now())?;
        }
        calls.finish(index, result.clone())?;
    }
    let original = inputs.first().ok_or(OwnerError::Scope)?.index;
    for (n, input) in inputs.iter().enumerate() {
        respond(evidence, input, &result, (n > 0).then_some(original), now)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn operator_scene_change_requires_motion_keeps_original_budget_and_applies_only_once() {
        use super::super::tests::{at, finish, move_to, owner};
        for entity in [4, 5] {
            let mut owner = owner();
            owner
                .refresh_world(at(0), Duration::from_secs(30))
                .expect("truth");
            let original = owner.task.declaration().clone();
            let home = owner.goal.home_anchor().clone();
            let selected = owner
                .selection(WorldEntityId::from_u128(entity), at(0))
                .expect("selection");
            owner.start_step(selected, at(0)).expect("start");
            let mut change = SceneChange {
                enabled: true,
                applied: false,
            };
            assert!(!change.apply(&mut owner, at(0)).expect("not moving"));
            owner.tick(at(0)).expect("actual dispatch");
            assert!(
                !change
                    .apply(&mut owner, at(1_000_000))
                    .expect("insufficient motion")
            );
            let count = owner.source.events().len();
            assert!(
                change
                    .apply(&mut owner, at(100_000_000))
                    .expect("changed original source")
            );
            assert_eq!(owner.source.events().len(), count + 4);
            assert_eq!(owner.world_version, 2);
            assert!(!change.apply(&mut owner, at(100_000_000)).expect("one-shot"));
            let mut time = 100_000_000;
            let outcome = finish(&mut owner, &mut time);
            assert_eq!(
                outcome.settlement().kind(),
                kinetra_runtime::ChildSettlementKind::VerifiedFallback
            );
            assert!(
                outcome
                    .observation()
                    .expect("real stopped pose")
                    .velocity()
                    .is_stationary()
            );
            assert_eq!(owner.phase(), TaskPlanPhase::RecoveryReady);
            assert!(!owner.goal.visited(WorldEntityId::from_u128(entity)));
            assert_eq!(owner.task.declaration(), &original);
            assert_eq!(owner.goal.home_anchor(), &home);
            let result = move_to(&mut owner, WorldEntityId::from_u128(entity), &mut time);
            assert_eq!(
                result.settlement().kind(),
                kinetra_runtime::ChildSettlementKind::VerifiedSuccess
            );
            assert_eq!(owner.task.used(kinetra_runtime::TaskWorkKind::Recovery), 1);
            assert_eq!(
                owner
                    .task
                    .used(kinetra_runtime::TaskWorkKind::MotionAttempt),
                2
            );
            assert!(
                !change
                    .apply(&mut owner, at(time))
                    .expect("no new injection")
            );
        }
    }
    #[test]
    fn model_memory_hex_preserves_unicode_and_spaces_and_refuses_bad_bytes() {
        let terms = "历史  轨迹";
        let encoded: String = terms
            .as_bytes()
            .iter()
            .flat_map(|byte| {
                let digits = b"0123456789abcdef";
                [
                    char::from(digits[usize::from(byte >> 4)]),
                    char::from(digits[usize::from(byte & 15)]),
                ]
            })
            .collect();
        assert!(
            matches!(Command::parse(&format!("memory-hex {encoded}")), Ok(Command::Memory(text)) if &*text == terms)
        );
        for command in [
            "memory-hex 中中",
            "memory-hex 0",
            "memory-hex zz",
            "memory-hex ff",
            "memory-hex 0a",
            "memory-hex 00",
            "memory-hex 61 stop",
        ] {
            assert!(Command::parse(command).is_err(), "{command}");
        }
        assert!(Command::parse(&format!("memory-hex {}", "61".repeat(257))).is_err());
        assert!(matches!(Command::parse("memory"), Ok(Command::Memory(text)) if text.is_empty()));
    }
    #[test]
    fn local_commands_reject_coordinates_unknowns_and_zero_context() {
        for command in [
            "invoke 4 1",
            "invoke 00000000000000000000000000000000 1",
            "invoke 00000000000000000000000000000004 0",
            "velocity 1 1",
            "state extra",
            "context 0000000000000000000000000000004d",
        ] {
            assert!(Command::parse(command).is_err());
        }
        assert!(Command::parse("invoke 00000000000000000000000000000004 1").is_ok());
        assert!(matches!(Command::parse("stop"), Ok(Command::Stop)));
    }
}

#[path = "brain_state_metadata.rs"]
mod state_metadata;

#[path = "brain_context_capture.rs"]
mod context_capture;

#[path = "brain_memory_query.rs"]
mod memory_query;

#[path = "brain_context_memory.rs"]
mod context_memory;
