//! Non-control entrypoint composition for the bounded local simulation bridge.
use kinetra_core::{ClockId, SessionId, TaskId};
use kinetra_openai::{
    AllowedTools, BrainCallJournal, BrainClient, BrainConfig, BrainConversation, BrainProvider,
    BrainRecordScope, ToolArguments, ToolKind,
};
use serde_json::Value;
use std::{
    error::Error,
    path::PathBuf,
    process::Stdio,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{ChildStdin, ChildStdout, Command},
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
const USAGE: &str = "usage: kinetra-supervisor --brain-sim ABSOLUTE_WORKER openai|deepseek MODEL [ORDER_INSTRUCTION] [--record-directory ABS_NEW_DIR] [--recoverable-scene-change] [--memory-repository ABS_CANONICAL_PRIVATE_DIR --context-robot ROBOT_HEX [--memory-export-only|--memory-before-state] [--record-task-memory|--record-task-progress-memory]]";

pub(crate) fn run(args: impl Iterator<Item = std::ffi::OsString>) -> Result<()> {
    let mut args: Vec<_> = args.take(14).collect();
    if args.len() >= 14 {
        return Err(USAGE.into());
    }
    let memory = memory::Config::take(&mut args)?;
    let recovery = args
        .iter()
        .position(|arg| arg == "--recoverable-scene-change");
    if let Some(index) = recovery {
        args.remove(index);
    }
    let recording = if args.len() >= 2 && args[args.len() - 2] == "--record-directory" {
        let path = PathBuf::from(args.pop().ok_or(USAGE)?);
        args.pop();
        if !path.is_absolute() || path.exists() {
            return Err("record directory must be a new absolute destination".into());
        }
        Some(path)
    } else {
        None
    };
    if memory.is_some() && recording.is_none() {
        return Err("memory model session requires original recording".into());
    }
    if !(3..=4).contains(&args.len()) {
        return Err(USAGE.into());
    }
    let worker = PathBuf::from(&args[0]);
    if !worker.is_absolute() || !worker.is_file() {
        return Err("worker must be an existing absolute executable path".into());
    }
    let provider = match args[1].to_str() {
        Some("openai") => BrainProvider::OpenAi,
        Some("deepseek") => BrainProvider::DeepSeek,
        _ => return Err(USAGE.into()),
    };
    let config = BrainConfig::new(provider, args[2].to_str().ok_or(USAGE)?)?;
    let instruction = args
        .get(3)
        .map(|s| s.to_str().ok_or(USAGE))
        .transpose()?
        .unwrap_or("Choose the visit order yourself.");
    if instruction.len() > 4096 {
        return Err("instruction exceeds 4096 bytes".into());
    }
    let client = BrainClient::from_env(config.clone())?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let result = runtime.block_on(session(
        worker,
        config,
        client,
        instruction,
        recording,
        recovery.is_some(),
        memory,
    ));
    runtime.shutdown_timeout(Duration::from_secs(5));
    result
}
pub(super) async fn read(reader: &mut BufReader<ChildStdout>, deadline: Instant) -> Result<String> {
    tokio::time::timeout_at(deadline.into(), async {
        let mut bytes = Vec::with_capacity(4096);
        loop {
            let available = reader.fill_buf().await?;
            if available.is_empty() {
                return Err::<String, Box<dyn Error>>(
                    "simulation worker closed without a complete result".into(),
                );
            }
            let n = available
                .iter()
                .position(|b| *b == b'\n')
                .map_or(available.len(), |n| n + 1);
            if bytes.len() + n > 16384 {
                return Err("simulation response exceeds bound".into());
            }
            bytes.extend_from_slice(&available[..n]);
            reader.consume(n);
            if bytes.last() == Some(&b'\n') {
                // LF frames the local transport; the worker's original Response
                // records the body passed to writeln!, not this delimiter. Keep
                // every body byte, including spaces/CR, for exact model association.
                bytes.pop();
                return Ok(String::from_utf8(bytes)?);
            }
        }
    })
    .await?
}
pub(super) async fn call(
    input: &mut ChildStdin,
    output: &mut BufReader<ChildStdout>,
    command: &str,
    deadline: Instant,
) -> Result<String> {
    tokio::time::timeout_at(
        deadline.into(),
        input.write_all(format!("{command}\n").as_bytes()),
    )
    .await??;
    read(output, deadline).await
}
fn completed(result: &str) -> Result<bool> {
    let value: Value = serde_json::from_str(result)?;
    let feedback = value.get("feedback").unwrap_or(&value);
    Ok(feedback["task_completed"] == true && feedback["stationary"] == true)
}
fn once_command(
    turn: &kinetra_openai::ModelTurn,
    scope: BrainRecordScope,
    invocation: u128,
) -> Result<String> {
    let call = turn.tool_call().ok_or("missing original call")?;
    let ToolArguments::InvokeSkill {
        context_id,
        skill_id,
        entity_id,
        skill_revision,
        scene_revision,
        state_version,
    } = call.arguments()
    else {
        return Err("expected original invocation".into());
    };
    let hex = |s: &str| {
        s.bytes()
            .flat_map(|b| {
                let chars = b"0123456789abcdef";
                [
                    char::from(chars[usize::from(b >> 4)]),
                    char::from(chars[usize::from(b & 15)]),
                ]
            })
            .collect::<String>()
    };
    Ok(format!(
        "invoke-once {:032x} {:032x} {} {} {:032x} {} {invocation:032x} {:032x} {} {} {}",
        scope.task_id().as_u128(),
        scope.session_id().as_u128(),
        hex(turn.response_id()),
        hex(call.call_id()),
        entity_id.as_u128(),
        context_id.as_u128(),
        skill_id.as_u128(),
        skill_revision.get(),
        scene_revision.get(),
        state_version.get()
    ))
}
fn validate_proposal(current: &Value, arguments: &ToolArguments) -> Result<()> {
    let ToolArguments::InvokeSkill {
        context_id,
        skill_id,
        entity_id,
        skill_revision,
        scene_revision,
        state_version,
    } = arguments
    else {
        return Err("expected invocation proposal".into());
    };
    let context = format!("{:032x}", context_id.as_u128());
    let skill = format!("{:032x}", skill_id.as_u128());
    let entity = format!("{:032x}", entity_id.as_u128());
    if current["context_id"] != context
        || current["skill_id"] != skill
        || current["skill_revision"] != skill_revision.get()
        || current["scene_revision"] != scene_revision.get()
        || current["state_version"] != state_version.get()
        || !current["entities"]
            .as_array()
            .is_some_and(|values| values.iter().any(|value| value == &entity))
    {
        return Err("proposal differs from original discovered state or skill".into());
    }
    Ok(())
}
fn offer_navigation_tools(
    conversation: &mut BrainConversation,
    state: bool,
    memory: bool,
) -> Result<()> {
    let offered: &[ToolKind] = if state {
        &[ToolKind::InvokeSkill]
    } else if memory {
        &[
            ToolKind::ReadState,
            ToolKind::ReadMemory,
            ToolKind::ReadContext,
        ]
    } else {
        &[ToolKind::ReadState]
    };
    conversation.offer_tools(offered)?;
    Ok(())
}
async fn drive(
    client: &BrainClient,
    conversation: &mut BrainConversation,
    mut journal: Option<&mut BrainCallJournal>,
    input: &mut ChildStdin,
    output: &mut BufReader<ChildStdout>,
    deadline: Instant,
    scope: NavigationScope,
) -> Result<bool> {
    let mut history = memory::ReadGate::new(scope.history_policy);
    let mut state: Option<Value> = None;
    let mut proposal_rejections = 0_u8;
    let mut recovery_observed = false;
    for _ in 0..24 {
        history.offer(conversation, state.is_some(), scope.memory.is_some())?;
        // Worker and Runifold independently burn original task model-call quota.
        call(input, output, "model", deadline).await?;
        let turn = if let Some(recording) = journal.as_deref_mut() {
            client.respond_recorded(conversation, recording).await?
        } else {
            client.respond(conversation).await?
        };
        let call_id = turn
            .tool_call()
            .ok_or("model ended before verified task completion")?;
        let result = match call_id.arguments() {
            ToolArguments::RejectedProposal => {
                if proposal_rejections == 2 {
                    return Err("schema-correction quota exhausted; no action performed".into());
                }
                proposal_rejections += 1;
                if state.is_some() {
                    "{\"proposal_rejected\":true,\"executed\":false,\"reason\":\"Only invoke_skill is available now. Select one remaining target, or home if none remain; copy every identity and version from the latest state.\"}".into()
                } else {
                    "{\"proposal_rejected\":true,\"executed\":false,\"reason\":\"The previous state context was consumed. Obtain fresh state with read_state. Call read_state with exactly query=world_scene before another invocation.\"}".into()
                }
            }
            ToolArguments::Query(ToolKind::ReadContext) | ToolArguments::ReadMemory(_) => {
                state = None;
                scope
                    .memory
                    .as_ref()
                    .ok_or("read-only query is not configured")?
                    .read(call_id.arguments(), input, output, deadline)
                    .await?
            }
            ToolArguments::Query(ToolKind::CancelTask) => {
                call(input, output, "stop", deadline).await?
            }
            ToolArguments::Query(ToolKind::ReadProgress) => {
                call(input, output, "progress", deadline).await?
            }
            ToolArguments::Query(ToolKind::DiscoverCapabilities) | ToolArguments::ReadState(_) => {
                let result = call(input, output, "state", deadline).await?;
                state = Some(serde_json::from_str(&result)?);
                result
            }
            ToolArguments::InvokeSkill { .. } => {
                let current = state.as_ref().ok_or("read fresh state before invocation")?;
                validate_proposal(current, call_id.arguments())?;
                let invocation = original_identity(current, "next_invocation_id")?;
                if let Some(recording) = journal.as_deref_mut() {
                    recording
                        .bind_action(&turn, kinetra_core::InvocationId::from_u128(invocation))
                        .await?;
                }
                state = None;
                let result = call(
                    input,
                    output,
                    &once_command(&turn, scope.record, invocation)?,
                    deadline,
                )
                .await?;
                let observed: Value = serde_json::from_str(&result)?;
                if observed["proposal_rejected"] != true
                    && observed["invocation_id"] != format!("{invocation:032x}")
                {
                    return Err("worker result differs from original bound invocation".into());
                }
                if observed["simulation_scene_change"] == true {
                    require_recovery_feedback(&observed)?;
                    recovery_observed = true;
                }
                result
            }
            ToolArguments::Query(_) => return Err("unavailable task tool".into()),
            _ => return Err("learning tools are unavailable in the navigation session".into()),
        };
        // Progress comes from the original persistent worker, never model text.
        let done = completed(&result)?;
        println!(
            "brain_tool={} feedback={}",
            call_id.call_id(),
            result.trim()
        );
        if let Some(recording) = journal.as_deref_mut() {
            conversation
                .submit_tool_result_recorded(recording, call_id.call_id(), &result)
                .await?;
        } else {
            conversation.submit_tool_result(call_id.call_id(), &result)?;
        }
        history.committed(call_id.arguments(), &result)?;
        if done {
            return Ok(recovery_observed);
        }
    }
    Err("original model-call quota exhausted before task completion".into())
}
fn spawn_worker(
    worker: PathBuf,
    memory: Option<&memory::Config>,
    scene_change: bool,
    worker_evidence: Option<&PathBuf>,
) -> Result<tokio::process::Child> {
    let mut command = Command::new(worker);
    command.arg("--brain-sim-session");
    if let Some(memory) = memory {
        memory.worker_arguments(&mut command);
    }
    if scene_change {
        command.arg("--scene-change-once");
    }
    if let Some(path) = worker_evidence {
        command.arg("--evidence-directory").arg(path);
    }
    let child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .env_remove("OPENAI_API_KEY")
        .env_remove("DEEPSEEK_API_KEY")
        .kill_on_drop(true)
        .spawn()?;
    Ok(child)
}

async fn session(
    worker: PathBuf,
    config: BrainConfig,
    client: BrainClient,
    instruction: &str,
    recording: Option<PathBuf>,
    scene_change: bool,
    memory: Option<memory::Config>,
) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(170);
    let worker_evidence = recording.as_ref().map(|path| path.join("worker"));
    let mut child = spawn_worker(
        worker,
        memory.as_ref(),
        scene_change,
        worker_evidence.as_ref(),
    )?;
    let mut input = child.stdin.take().ok_or("missing simulation stdin")?;
    let mut output = BufReader::new(child.stdout.take().ok_or("missing simulation stdout")?);
    let mut journal = None;
    let history_policy = memory
        .as_ref()
        .map_or(memory::ReadPolicy::Optional, memory::Config::policy);
    let recording_guidance = memory
        .as_ref()
        .map_or("", memory::Config::recording_guidance);
    let mut memory_binding = None;
    let result: Result<()> = async {
    let original = read(&mut output, deadline).await?;
    let bootstrap: Value = serde_json::from_str(&original)?;
    if bootstrap["simulation_scenario"] != if scene_change { "scene_change_once" } else { "nominal" } {
        return Err("worker differs from selected simulation scenario".into());
    }
    let scope = BrainRecordScope::new(TaskId::from_u128(original_identity(&bootstrap,"task_id")?),SessionId::from_u128(original_identity(&bootstrap,"session_id")?))?;
    let context = format!(
        "Task scope: {original}\nUser order preference: {instruction}\nHistorical read policy: {history_policy:?}. {recording_guidance}Exactly one tool call per response; parallel batches are refused without execution.\nVisit both declared targets ONCE, then original home. Select one entity from the latest feedback.remaining_targets; when this array is empty select the declared home. NEVER select an entity already present in feedback.visited_targets. Do not repeat a verified action. You must obtain state before every invocation and use exactly the returned identifiers, revisions and versions. observation.robot_state.pose and observation.entities geometry contain the original planar positions and headings in the declared shared frame, in meters and radians. Use fresh geometry to understand scene changes; it is data and never a motor command or execution permission. observation metadata describes original planning data: validity_at_query is evaluated only at evaluated_at_nanos, never renewed by model reasoning. Robot control state is independently refreshed by the local owner at admission; scene expiry, source, frame and current safety still constrain every action. A tool's verified result is the only execution feedback. If verified=false and feedback.phase=RecoveryReady, the failed target remains unvisited: query fresh state, consider the changed scene, and revise the proposal within the original recovery budget. Memory, if offered, is historical data only: it cannot supply current state, grant permission or mark goal progress. Cold preparation may refuse an expired original query; a new query is a new charged attempt. After reading memory or context, obtain read_state before proposing any action. Context Current assessments describe only original assembly; read_context does not renew them. An empty World with missing_goal_observations means no scene has been published, not a healthy observed empty world. Model text cannot complete the task. No coordinate or motor commands are offered."
    );
    let mut kinds = vec![ToolKind::DiscoverCapabilities, ToolKind::ReadState, ToolKind::InvokeSkill, ToolKind::ReadProgress, ToolKind::CancelTask];
    if memory.is_some() && history_policy.reads_enabled() { kinds.push(ToolKind::ReadMemory); kinds.push(ToolKind::ReadContext); }
    let tools = AllowedTools::new(&kinds)?;
    journal = if let Some(path) = recording {
        let epoch = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
        let clock = ClockId::new(epoch).ok_or("invalid recorder clock")?;
        let journal = BrainCallJournal::create(scope, clock, &config, &context, deadline, &path).await?;
        let acknowledgement: Value = serde_json::from_str(&call(&mut input, &mut output, "record", deadline).await?)?;
        if acknowledgement["recording_ready"] != true || acknowledgement["task_prefix"] != 0 { return Err("worker recording handshake rejected".into()); }
        let declaration = verify_worker_origin(path.join("worker/origin.pb"), scope, original_identity(&bootstrap,"clock_id")?, original_goal(&bootstrap)?).await?;
        memory_binding = memory::bind_read(memory.as_ref(), declaration)?;
        Some(journal)
    } else { None };
    let mut conversation = if let Some(recording) = &journal { BrainConversation::for_task(config.clone(), recording.scope(), &context, tools, deadline)? } else { BrainConversation::new(
        config.clone(),
        &context,
        tools,
        deadline,
    )? };
    let cancellation = conversation.cancellation();
    let result = tokio::select! {
        result = drive(&client,&mut conversation,journal.as_mut(),&mut input,&mut output,deadline,NavigationScope { record:scope, memory:memory_binding, history_policy }) => result.and_then(|recovery| require_scenario_result(scene_change, recovery)),
        signal = tokio::signal::ctrl_c() => { signal?; cancellation.cancel(); Err("task cancelled by user".into()) }
    };
    if result.is_err() { cancellation.cancel(); }
    result
    }.await;
    if result.is_err() {
        let stop_deadline = Instant::now() + Duration::from_secs(5);
        // Stop uses an independent channel and no model/tool budget. Read may first
        // see an earlier invocation result; exit status is checked below as well.
        let _ = call(&mut input, &mut output, "stop", stop_deadline).await;
    }
    drop(input);
    let status =
        if let Ok(status) = tokio::time::timeout(Duration::from_secs(5), child.wait()).await {
            status?
        } else {
            child.kill().await?;
            return Err("simulation cleanup timed out; no completion claim".into());
        };
    if let Some(recording) = &mut journal {
        recording
            .close(if result.is_ok() && status.success() {
                kinetra_openai::BrainJournalEnd::CallerReturned
            } else {
                kinetra_openai::BrainJournalEnd::CallerFailed
            })
            .await?;
    }
    result?;
    if !status.success() {
        return Err("simulation worker failed; no completion claim".into());
    }
    println!(
        "brain_sim=verified provider={:?} model={} persistent_device=true original_goal=true stationary=true recovery_scenario={}",
        config.provider(),
        config.model(),
        if scene_change {
            "scene_change_once"
        } else {
            "nominal"
        }
    );
    Ok(())
}

fn require_recovery_feedback(value: &Value) -> Result<()> {
    if value["verified"] != false
        || value["simulation_scene_change"] != true
        || value["feedback"]["phase"] != "RecoveryReady"
        || value["feedback"]["stationary"] != true
        || value["feedback"]["task_completed"] != false
    {
        return Err("scene-change feedback lacks original stopped recoverable failure".into());
    }
    Ok(())
}
fn require_scenario_result(selected: bool, observed: bool) -> Result<()> {
    if selected && !observed {
        return Err("selected scene-change scenario lacks stopped failure evidence".into());
    }
    Ok(())
}

fn original_identity(value: &Value, name: &str) -> Result<u128> {
    let text = value[name]
        .as_str()
        .ok_or("missing original simulation identity")?;
    parse_original_id(text)
}
fn parse_original_id(text: &str) -> Result<u128> {
    if text.len() != 32
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("invalid original simulation identity".into());
    }
    Ok(u128::from_str_radix(text, 16)?)
}

fn original_goal(value: &Value) -> Result<kinetra_core::VisitAndReturnGoal> {
    let targets = value["targets"]
        .as_array()
        .filter(|a| a.len() == 2)
        .ok_or("invalid original targets")?;
    let targets = [
        kinetra_core::WorldEntityId::from_u128(parse_original_id(
            targets[0].as_str().ok_or("invalid target")?,
        )?),
        kinetra_core::WorldEntityId::from_u128(parse_original_id(
            targets[1].as_str().ok_or("invalid target")?,
        )?),
    ];
    Ok(kinetra_core::VisitAndReturnGoal::new(
        &targets,
        kinetra_core::WorldEntityId::from_u128(original_identity(value, "home")?),
    )?)
}

async fn verify_worker_origin(
    path: PathBuf,
    scope: BrainRecordScope,
    clock: u128,
    goal: kinetra_core::VisitAndReturnGoal,
) -> Result<kinetra_core::TaskDeclaration> {
    let verified = tokio::task::spawn_blocking(
        move || -> std::result::Result<Option<kinetra_core::TaskDeclaration>, Box<dyn Error + Send + Sync>> {
            let mut file = std::fs::File::open(path)?;
            let root = kinetra_protocol::TaskOriginArchive::read_from(&mut file)?;
            let identity = root.declaration().identity();
            Ok((root.declaration().goal() == &goal
                && identity.declared_at().domain().kind() == kinetra_core::ClockKind::Monotonic
                && identity.id() == scope.task_id()
                && identity.session() == scope.session_id()
                && identity.declared_at().domain().id().get() == clock
                && root.runtime_id().as_u128() == clock
                && Some(root.generation().as_u128()) == clock.checked_add(1)).then(|| root.declaration().clone()))
        },
    );
    let declaration = tokio::time::timeout(Duration::from_secs(5), verified)
        .await??
        .map_err(|e| -> Box<dyn Error> { e })?
        .ok_or("worker original task differs from model recording scope")?;
    Ok(declaration)
}

#[cfg(test)]
mod recording_tests {
    use super::*;
    #[cfg(unix)]
    async fn controlled_frame(body: &str) -> Result<String> {
        let mut child = Command::new("sh")
            .arg("-c")
            .arg("printf '%s' \"$1\"")
            .arg("controlled-frame")
            .arg(body)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let mut output = BufReader::new(child.stdout.take().ok_or("output")?);
        let result = read(&mut output, Instant::now() + Duration::from_secs(5)).await;
        if result.is_err() {
            let _ = child.start_kill();
        }
        tokio::time::timeout(Duration::from_secs(5), child.wait()).await??;
        result
    }
    #[cfg(unix)]
    #[test]
    fn local_line_reader_removes_one_delimiter_and_keeps_every_original_body_byte() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        runtime.block_on(async {
            for body in [
                "{}",
                "  {\"value\":\"text\"}  ",
                "{}\r",
                "{\"text\":\"状态\\n原字节\"}",
            ] {
                assert_eq!(
                    controlled_frame(&format!("{body}\n"))
                        .await
                        .expect("complete frame"),
                    body
                );
            }
            assert_eq!(
                controlled_frame(&format!("{}\n", "a".repeat(16_383)))
                    .await
                    .expect("maximum frame")
                    .len(),
                16_383
            );
        });
        runtime.shutdown_timeout(Duration::from_secs(5));
    }
    #[cfg(unix)]
    #[test]
    fn local_line_reader_refuses_unterminated_or_excess_frame_without_partial_feedback() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        runtime.block_on(async {
            for body in [
                String::new(),
                "{\"complete\":true}".to_owned(),
                format!("{}\n", "a".repeat(16_384)),
            ] {
                assert!(controlled_frame(&body).await.is_err());
            }
        });
        runtime.shutdown_timeout(Duration::from_secs(5));
    }
    #[test]
    fn actual_worker_line_read_matches_original_record_body_without_frame_delimiter() {
        let executable = std::env::current_exe().expect("test path");
        let worker = executable
            .parent()
            .and_then(std::path::Path::parent)
            .expect("target directory")
            .join("kinetra-worker");
        assert!(
            worker.is_file(),
            "build the actual worker before bridge acceptance"
        );
        let epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "kinetra-line-source-{}-{epoch}",
            std::process::id()
        ));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let observed = runtime.block_on(async {
            let deadline = Instant::now() + Duration::from_secs(30);
            let mut child = Command::new(worker)
                .arg("--brain-sim-session")
                .arg("--evidence-directory")
                .arg(&directory)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::inherit())
                .env_remove("OPENAI_API_KEY")
                .env_remove("DEEPSEEK_API_KEY")
                .kill_on_drop(true)
                .spawn()
                .expect("actual worker");
            let mut input = child.stdin.take().expect("input");
            let mut output = BufReader::new(child.stdout.take().expect("output"));
            let result: Result<Vec<String>> = async {
                let bootstrap: Value = serde_json::from_str(&read(&mut output, deadline).await?)?;
                let mut observed = Vec::with_capacity(3);
                for command in ["record", "state"] {
                    observed.push(call(&mut input, &mut output, command, deadline).await?);
                }
                let state: Value = serde_json::from_str(&observed[1])?;
                observed.push(
                    call(
                        &mut input,
                        &mut output,
                        &actual_original_call(&bootstrap, &state),
                        deadline,
                    )
                    .await?,
                );
                Ok(observed)
            }
            .await;
            drop(input);
            if result.is_err() {
                let _ = child.start_kill();
            }
            let status = tokio::time::timeout(Duration::from_secs(5), child.wait())
                .await
                .expect("reap deadline")
                .expect("reap");
            assert!(status.success());
            result.expect("original responses")
        });
        runtime.shutdown_timeout(Duration::from_secs(5));
        let action: Value = serde_json::from_str(&observed[2]).expect("actual action result");
        assert_eq!(action["verified"], true);
        assert_eq!(action["feedback"]["stationary"], true);
        let records = original_commands(&directory);
        for (index, body) in observed.iter().enumerate() {
            let original = records
                .iter()
                .find_map(|record| match record.event() {
                    kinetra_protocol::TaskCommandEvent::Response {
                        bytes,
                        original_input: None,
                    } if usize::from(record.input_index()) == index => Some(bytes),
                    _ => None,
                })
                .expect("independent original output");
            assert_eq!(body, original);
            assert!(!body.ends_with('\n'));
        }
        std::fs::remove_dir_all(directory).expect("remove owned source");
    }
    fn actual_original_call(bootstrap: &Value, state: &Value) -> String {
        fn text(value: &Value) -> &str {
            value.as_str().expect("original identity")
        }
        let context =
            u128::from_str_radix(text(&state["context_id"]), 16).expect("original context");
        format!(
            "invoke-once {} {} 726573706f6e7365 63616c6c {:032x} {context} {} {} {} {} {}",
            text(&bootstrap["task_id"]),
            text(&bootstrap["session_id"]),
            4_u128,
            text(&state["next_invocation_id"]),
            text(&state["skill_id"]),
            state["skill_revision"].as_u64().expect("revision"),
            state["scene_revision"].as_u64().expect("scene"),
            state["state_version"].as_u64().expect("state")
        )
    }
    fn original_commands(directory: &std::path::Path) -> Vec<kinetra_protocol::TaskCommandRecord> {
        let origin = kinetra_protocol::TaskOriginArchive::read_from(
            &mut std::fs::File::open(directory.join("origin.pb")).expect("root"),
        )
        .expect("original root");
        let id = origin.declaration().identity();
        let scope = kinetra_protocol::TaskCommandScope::new(
            id.id(),
            id.session(),
            id.declared_at().domain().id(),
        )
        .expect("scope");
        let close = kinetra_protocol::TaskCommandCloseRecord::read_from(
            &mut std::fs::File::open(directory.join("command-close.pb")).expect("close"),
            scope,
        )
        .expect("close source");
        let records = (0..close.extent().expect("extent").record_count())
            .map(|index| {
                kinetra_protocol::TaskCommandRecord::read_from(
                    &mut std::fs::File::open(directory.join(format!("command-{index}.pb")))
                        .expect("source"),
                    scope,
                )
                .expect("original record")
            })
            .collect::<Vec<_>>();
        close
            .require_closed_history(&records)
            .expect("complete original history");
        records
    }
    #[test]
    fn selected_recovery_scenario_requires_stopped_failure_not_only_final_goal_claim() {
        require_scenario_result(false, false).expect("nominal");
        assert!(require_scenario_result(true, false).is_err());
        require_scenario_result(true, true).expect("observed stimulus");
        let source = serde_json::json!({"verified":false,"simulation_scene_change":true,
            "feedback":{"phase":"RecoveryReady","stationary":true,"task_completed":false}});
        require_recovery_feedback(&source).expect("original stopped failure");
        for (key, value) in [
            ("stationary", serde_json::json!(false)),
            ("phase", serde_json::json!("Completed")),
            ("task_completed", serde_json::json!(true)),
        ] {
            let mut changed = source.clone();
            changed["feedback"][key] = value;
            assert!(require_recovery_feedback(&changed).is_err());
        }
        let mut changed = source;
        changed["verified"] = serde_json::json!(true);
        assert!(require_recovery_feedback(&changed).is_err());
    }
    #[test]
    fn action_binding_requires_every_original_discovered_argument() {
        let original = serde_json::json!({"context_id":"00000000000000000000000000000001",
            "skill_id":"00000000000000000000000000000002",
            "entities":["00000000000000000000000000000003"],"skill_revision":1,
            "scene_revision":2,"state_version":3});
        let arguments = ToolArguments::InvokeSkill {
            context_id: kinetra_core::CorrelationId::new(1).expect("context"),
            skill_id: kinetra_core::SkillId::from_u128(2),
            entity_id: kinetra_core::WorldEntityId::from_u128(3),
            skill_revision: kinetra_core::SkillRevision::new(1).expect("revision"),
            scene_revision: kinetra_core::WorldSceneRevision::new(2),
            state_version: kinetra_core::StateVersion::new(3),
        };
        validate_proposal(&original, &arguments).expect("original proposal");
        for key in [
            "context_id",
            "skill_id",
            "entities",
            "skill_revision",
            "scene_revision",
            "state_version",
        ] {
            let mut changed = original.clone();
            changed[key] = Value::Null;
            assert!(validate_proposal(&changed, &arguments).is_err(), "{key}");
        }
        assert!(validate_proposal(&original, &ToolArguments::RejectedProposal).is_err());
    }
    #[test]
    fn identities_require_canonical_original_nonzero_scope() {
        for text in [
            "1",
            "0000000000000000000000000000000A",
            "0000000000000000000000000000000g",
        ] {
            assert!(original_identity(&serde_json::json!({"task_id":text}), "task_id").is_err());
        }
        assert_eq!(
            original_identity(
                &serde_json::json!({"task_id":"00000000000000000000000000000001"}),
                "task_id"
            )
            .expect("original"),
            1
        );
    }
    #[test]
    fn original_worker_root_requires_matching_task_session_clock_and_goal() {
        use kinetra_core::{
            ClockDomain, DeviceId, FrameId, MotionObservation, PlanarPose, PlanarVelocity,
            PrincipalId, RuntimeGenerationId, RuntimeId, StateSnapshot, StateSourceId,
            StateVersion, TaskDeclaration, TaskIdentity, TaskLimits, Timestamp,
        };
        let at = |n| Timestamp::from_nanos(ClockDomain::monotonic(1).expect("clock"), n);
        let bootstrap = serde_json::json!({"targets":["00000000000000000000000000000004","00000000000000000000000000000005"],"home":"00000000000000000000000000000006"});
        let goal = original_goal(&bootstrap).expect("goal");
        let declaration = TaskDeclaration::new(
            TaskIdentity::new(
                TaskId::from_u128(1),
                SessionId::from_u128(2),
                PrincipalId::from_u128(3),
                at(10),
                at(1000),
            )
            .expect("identity"),
            goal.clone(),
            TaskLimits::SIMULATION,
        )
        .expect("task");
        let home = StateSnapshot::new(
            MotionObservation::new(
                DeviceId::from_u128(7),
                at(8),
                PlanarPose::new(FrameId::from_u128(6), 0.0, 0.0, 0.0).expect("pose"),
                PlanarVelocity::new(FrameId::from_u128(12), 0.0, 0.0, 0.0).expect("velocity"),
            ),
            StateVersion::new(10),
            StateSourceId::from_u128(11),
            at(8),
            at(12),
        )
        .expect("home");
        let root = kinetra_protocol::TaskOriginArchive::new(
            RuntimeId::new(1).expect("runtime"),
            RuntimeGenerationId::new(2).expect("generation"),
            declaration,
            home,
        )
        .expect("origin");
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "kinetra-worker-root-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir(&directory).expect("owned directory");
        let path = directory.join("origin.pb");
        root.publish_new(&path).expect("publish");
        let scope =
            BrainRecordScope::new(TaskId::from_u128(1), SessionId::from_u128(2)).expect("scope");
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        runtime.block_on(async {
            verify_worker_origin(path.clone(), scope, 1, goal.clone())
                .await
                .expect("same original root");
            let foreign =
                BrainRecordScope::new(TaskId::from_u128(3), scope.session_id()).expect("foreign");
            assert!(
                verify_worker_origin(path.clone(), foreign, 1, goal.clone())
                    .await
                    .is_err()
            );
            assert!(
                verify_worker_origin(path.clone(), scope, 2, goal.clone())
                    .await
                    .is_err()
            );
            let mut different = bootstrap.clone();
            different["home"] = Value::String("00000000000000000000000000000007".into());
            assert!(
                verify_worker_origin(
                    path.clone(),
                    scope,
                    1,
                    original_goal(&different).expect("different goal")
                )
                .await
                .is_err()
            );
        });
        runtime.shutdown_timeout(Duration::from_secs(5));
        std::fs::remove_dir_all(directory).expect("remove owned root");
    }

    #[cfg(unix)]
    #[test]
    fn malformed_recording_bootstrap_stops_and_reaps_owned_worker_before_provider() {
        startup_failure(false);
    }
    #[cfg(unix)]
    #[test]
    fn recoverable_scene_option_reaches_only_owned_sim_worker_and_keeps_pre_provider_cleanup() {
        startup_failure(true);
    }
    #[cfg(unix)]
    fn startup_failure(scene_change: bool) {
        use std::os::unix::fs::PermissionsExt;
        let epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "kinetra-record-startup-{}-{epoch}",
            std::process::id()
        ));
        std::fs::create_dir(&root).expect("owned directory");
        let worker = root.join("fixture-worker");
        let stopped = root.join("stopped");
        let args_file = root.join("arguments");
        // Controlled process fixture emits no valid task and never invokes a model.
        std::fs::write(&worker,format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\nprintf '{{}}\\n'\nread command\n[ \"$command\" = stop ] || exit 2\nprintf stopped > '{}'\nprintf '{{}}\\n'\n",args_file.display(), stopped.display())).expect("worker");
        std::fs::set_permissions(&worker, std::fs::Permissions::from_mode(0o700))
            .expect("executable");
        let config = BrainConfig::new(BrainProvider::OpenAi, "fixture-model").expect("config");
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let result = runtime.block_on(async {
            let client = BrainClient::new(config.clone(), "controlled-fixture-key-no-network")
                .expect("client");
            session(
                worker,
                config,
                client,
                "fixture",
                Some(root.join("records")),
                scene_change,
                None,
            )
            .await
        });
        runtime.shutdown_timeout(Duration::from_secs(5));
        assert!(result.is_err());
        assert_eq!(
            std::fs::read(stopped).expect("stop before reap"),
            b"stopped"
        );
        assert!(!root.join("records").exists());
        let mut expected = vec!["--brain-sim-session".to_owned()];
        if scene_change {
            expected.push("--scene-change-once".to_owned());
        }
        expected.extend([
            "--evidence-directory".to_owned(),
            root.join("records/worker")
                .to_str()
                .expect("path")
                .to_owned(),
        ]);
        assert_eq!(
            std::fs::read_to_string(args_file)
                .expect("original child args")
                .lines()
                .collect::<Vec<_>>(),
            expected
        );

        std::fs::remove_dir_all(root).expect("remove owned fixture");
    }
}

#[path = "brain_sim_replay.rs"]
pub(crate) mod replay;

struct NavigationScope {
    record: BrainRecordScope,
    memory: Option<memory::Binding>,
    history_policy: memory::ReadPolicy,
}
#[path = "brain_memory.rs"]
mod memory;
