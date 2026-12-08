//! Original model recording gates plus actual Worker history; no provider/hardware claim.
use super::*;
use kinetra_core::{MemoryScope, MemorySearchTerms, RobotId, TaskDeclaration};
use kinetra_protocol::{MemoryQueryArchive, TaskCommandScope, TaskOriginArchive};
use std::{os::unix::fs::DirBuilderExt, process::Stdio};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
};

struct Session {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    bootstrap: serde_json::Value,
    deadline: Instant,
}
impl Session {
    async fn open(repository: &std::path::Path, evidence: &std::path::Path) -> Self {
        Self::open_configured(repository, evidence, false).await
    }
    async fn open_progress(repository: &std::path::Path, evidence: &std::path::Path) -> Self {
        Self::open_configured(repository, evidence, true).await
    }
    async fn open_configured(
        repository: &std::path::Path,
        evidence: &std::path::Path,
        progress: bool,
    ) -> Self {
        let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),
            PathBuf::from,
        );
        let mut command = Command::new(target.join("debug/kinetra-worker"));
        command.arg("--brain-sim-session");
        if progress {
            command.arg("--record-task-progress-memory");
        }
        let mut child = command
            .arg("--export-sim-experience")
            .arg("--memory-repository")
            .arg(repository)
            .arg("--context-robot")
            .arg(format!("{:032x}", 77))
            .arg("--evidence-directory")
            .arg(evidence)
            .env_remove("OPENAI_API_KEY")
            .env_remove("DEEPSEEK_API_KEY")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .expect("actual prebuilt Worker");
        let input = child.stdin.take().expect("input");
        let output = BufReader::new(child.stdout.take().expect("output"));
        let mut session = Self {
            child,
            input,
            output,
            bootstrap: serde_json::Value::Null,
            // The three-action progress fixture declares its observation window
            // before bootstrap, matching the existing 60-second model lifetime.
            // Other fixtures retain 30 seconds. No deadline is renewed by a read.
            deadline: Instant::now() + Duration::from_secs(if progress { 60 } else { 30 }),
        };
        session.bootstrap = serde_json::from_str(&session.read().await).expect("bootstrap");
        session
    }
    async fn read(&mut self) -> String {
        let mut line = String::new();
        let count = tokio::time::timeout_at(self.deadline.into(), self.output.read_line(&mut line))
            .await
            .expect("original deadline")
            .expect("response");
        assert!(count > 0 && line.len() <= 16384);
        line.trim_end_matches('\n').to_owned()
    }
    async fn call(&mut self, command: &str) -> String {
        tokio::time::timeout_at(self.deadline.into(), async {
            self.input
                .write_all(command.as_bytes())
                .await
                .expect("command");
            if !command.ends_with('\n') {
                self.input.write_all(b"\n").await.expect("delimiter");
            }
            self.input.flush().await.expect("flush");
        })
        .await
        .expect("original command deadline");
        self.read().await
    }
    fn scope(&self) -> BrainRecordScope {
        let id = |field| {
            u128::from_str_radix(self.bootstrap[field].as_str().expect("id"), 16).expect("identity")
        };
        BrainRecordScope::new(
            TaskId::from_u128(id("task_id")),
            SessionId::from_u128(id("session_id")),
        )
        .expect("scope")
    }
    async fn close(mut self) {
        assert!(self.call("stop").await.contains("\"stopped\":true"));
        drop(self.input);
        assert!(
            tokio::time::timeout_at(self.deadline.into(), self.child.wait())
                .await
                .expect("deadline")
                .expect("reap")
                .success()
        );
    }
}
fn directory() -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "kinetra-memory-joint-{}-{nonce}",
        std::process::id()
    ));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&path)
        .expect("private root");
    path.canonicalize().expect("canonical")
}
async fn proposal(
    f: &mut Fixture,
    kind: ToolKind,
    arguments: serde_json::Value,
    index: u16,
) -> crate::ModelTurn {
    f.conversation
        .offer_tools(&[kind])
        .expect("bounded current tool");
    let mut response = Fixture::response(&format!("joint-response-{index}"));
    response.content = vec![ContentPart::ToolCall(NativeCall {
        id: format!("joint-call-{index}"),
        name: kind.name().into(),
        raw_arguments: Some(arguments.to_string()),
        arguments,
        metadata: BTreeMap::new(),
    })];
    crate::brain_record_call::respond(
        &mut f.conversation,
        &mut f.journal,
        move |_, _| async move { Ok(response) },
    )
    .await
    .expect("recorded controlled proposal")
}
async fn query(
    f: &mut Fixture,
    session: &mut Session,
    original: &TaskDeclaration,
    scope: MemoryScope,
    index: u16,
) -> bool {
    session.call("model").await;
    let turn = proposal(f, ToolKind::ReadMemory, json!({"query":"World"}), index).await;
    let raw = session.call("memory-hex 576f726c64").await;
    let feedback = crate::memory_tool_feedback(
        &raw,
        original,
        scope,
        &MemorySearchTerms::new("World").expect("terms"),
    )
    .expect("actual historical projection");
    let projected: serde_json::Value =
        serde_json::from_str(&feedback).expect("original projection");
    let historical = projected["memory_query"]["snapshot"]["records"]
        .as_array()
        .is_some_and(|records| !records.is_empty());
    f.conversation
        .submit_tool_result_recorded(
            &mut f.journal,
            turn.tool_call().expect("call").call_id(),
            &feedback,
        )
        .await
        .expect("confirmed original feedback");
    historical
}
async fn act(f: &mut Fixture, session: &mut Session, index: u16) {
    act_entity(f, session, index, 4).await;
}
async fn act_entity(f: &mut Fixture, session: &mut Session, index: u16, entity: u128) {
    session.call("model").await;
    let turn = proposal(
        f,
        ToolKind::ReadState,
        json!({"query":"world_scene"}),
        index,
    )
    .await;
    let state = session.call("state").await;
    f.conversation
        .submit_tool_result_recorded(
            &mut f.journal,
            turn.tool_call().expect("call").call_id(),
            &state,
        )
        .await
        .expect("actual state");
    let value: serde_json::Value = serde_json::from_str(&state).expect("state json");
    let mut arguments = json!({});
    for field in [
        "context_id",
        "skill_id",
        "skill_revision",
        "scene_revision",
        "state_version",
    ] {
        arguments[field] = value[field].clone();
    }
    arguments["entity_id"] = json!(format!("{entity:032x}"));
    session.call("model").await;
    let turn = proposal(f, ToolKind::InvokeSkill, arguments, index + 1).await;
    let invocation = kinetra_core::InvocationId::from_u128(
        u128::from_str_radix(
            value["next_invocation_id"].as_str().expect("invocation"),
            16,
        )
        .expect("id"),
    );
    f.journal
        .bind_action(&turn, invocation)
        .await
        .expect("original action binding");
    let get = |suffix| f.read(&format!("attempt-{:02}-{suffix}.json", index + 1));
    let action = BrainActionBinding::verify(
        &f.read("root.json"),
        &get("request"),
        &get("response"),
        &get("decision"),
        &get("action-binding"),
    )
    .expect("exact original proposal");
    let result = session
        .call(&action.worker_command().expect("original once command"))
        .await;
    assert!(result.contains("\"verified\":true"));
    f.conversation
        .submit_tool_result_recorded(
            &mut f.journal,
            turn.tool_call().expect("call").call_id(),
            &result,
        )
        .await
        .expect("actual physical feedback");
}
#[test]
fn actual_memory_model_worker_joint_history_requires_independent_archives_fresh_state_and_exact_delivery()
 {
    let root = directory();
    let repository = root.join("warehouse");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&repository)
        .expect("warehouse");
    run(async {
        let mut source = Session::open(&repository, &root.join("source")).await;
        source.call("record").await;
        source.call("state").await;
        assert!(
            source
                .call("invoke 00000000000000000000000000000004 1")
                .await
                .contains("\"verified\":true")
        );
        source.close().await;
        let model_directory = root.join("model");
        let mut session = Session::open(&repository, &model_directory.join("worker")).await;
        let mut f = Fixture::with_original(
            &[
                ToolKind::ReadMemory,
                ToolKind::ReadState,
                ToolKind::InvokeSkill,
            ],
            Some(session.scope()),
            Some(model_directory.clone()),
        )
        .await;
        session.call("record").await;
        let origin_path = model_directory.join("worker/origin.pb");
        let original = tokio::task::spawn_blocking(move || {
            TaskOriginArchive::read_from(&mut std::fs::File::open(origin_path).expect("root"))
                .expect("independent original root")
                .declaration()
                .clone()
        })
        .await
        .expect("ordinary reopen");
        let scope = MemoryScope::new(
            original.identity().principal(),
            RobotId::new(77).expect("operator robot"),
        )
        .expect("scope");
        query(&mut f, &mut session, &original, scope, 0).await;
        query(&mut f, &mut session, &original, scope, 1).await;
        act(&mut f, &mut session, 2).await;
        session.close().await;
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original model close");
        let copied = model_directory.clone();
        let original_copy = original.clone();
        let (close, records, queries) =
            tokio::task::spawn_blocking(move || reopen(&copied, &original_copy))
                .await
                .expect("ordinary cold reopen");
        let h = history(&f);
        assert_eq!(
            h.verify_worker_memory_observations(&close, &records, &original, scope, &queries)
                .expect("joint association"),
            1
        );
        assert!(
            h.verify_worker_observations(&close, &records).is_err(),
            "old API must not silently skip Memory"
        );
        for altered in [
            Vec::new(),
            queries[..1].to_vec(),
            vec![queries[1].clone(), queries[0].clone()],
            vec![queries[0].clone(), queries[0].clone()],
        ] {
            assert!(
                h.verify_worker_memory_observations(&close, &records, &original, scope, &altered)
                    .is_err()
            );
        }
        let foreign = MemoryScope::new(scope.principal(), RobotId::new(78).expect("foreign robot"))
            .expect("scope");
        assert!(
            h.verify_worker_memory_observations(&close, &records, &original, foreign, &queries)
                .is_err()
        );
        refuse_worker_mutations(&h, &close, &records, &original, scope, &queries);
        replay_cli(&f).await;
        refuse_resealed_model_projection(&f, &close, &records, &original, scope, &queries);
        println!(
            "model_memory_joint actual_workers=2 normalized_model_fixture=true independent_query_archives=true original_worker_delivery=true fresh_state_consumed=true original_physical_child=true legacy_skip_refused=true provider=none"
        );
    });
    std::fs::remove_dir_all(root).expect("owned root after process reap");
}
fn refuse_worker_mutations(
    history: &BrainClosedHistory,
    close: &TaskCommandCloseRecord,
    records: &[TaskCommandRecord],
    original: &TaskDeclaration,
    scope: MemoryScope,
    queries: &[MemoryQueryArchive],
) {
    use kinetra_protocol::TaskCommandEvent as E;
    for case in 0..8 {
        let changed = records
            .iter()
            .map(|record| {
                let mut event = record.event().clone();
                if record.input_index() == 2 {
                    match &mut event {
                        E::Input { bytes, .. } if case == 0 => {
                            *bytes = b"memory-hex 6f74686572\n".to_vec();
                        }
                        E::Response { bytes, .. } if (1..=4).contains(&case) => {
                            let mut value: serde_json::Value =
                                serde_json::from_str(bytes).expect("actual bridge");
                            match case {
                                1 => value["memory_query_archive_hex"] = json!("00"),
                                2 => value["execution_authority"] = json!(true),
                                3 => value["historical_record"] = json!(false),
                                _ => value["unknown_field"] = json!(true),
                            }
                            *bytes = value.to_string();
                        }
                        E::LocalWriteCompleted if case == 5 => event = E::LocalWriteFailed,
                        _ => {}
                    }
                }
                if case == 6
                    && record.input_index() == 6
                    && let E::Input { bytes, .. } = &mut event
                {
                    *bytes = b"progress\n".to_vec();
                }
                if case == 7
                    && record.input_index() == 7
                    && let E::Input { bytes, .. } = &mut event
                {
                    *bytes = b"memory\n".to_vec();
                }
                TaskCommandRecord::new(
                    record.scope(),
                    record.sequence(),
                    record.input_index(),
                    record.received_at(),
                    record.recorded_at(),
                    event,
                )
                .expect("resealed valid command stage")
            })
            .collect::<Vec<_>>();
        assert!(
            history
                .verify_worker_memory_observations(close, &changed, original, scope, queries)
                .is_err(),
            "original association mutation {case}"
        );
    }
}
fn refuse_resealed_model_projection(
    f: &Fixture,
    close: &TaskCommandCloseRecord,
    records: &[TaskCommandRecord],
    original: &TaskDeclaration,
    scope: MemoryScope,
    queries: &[MemoryQueryArchive],
) {
    let old = f.read("attempt-00-tool-result.json").payload()["original_result"]
        .as_str()
        .expect("feedback")
        .to_owned();
    let mut value: serde_json::Value = serde_json::from_str(&old).expect("projection");
    let digest = value["query_archive_digest"].as_str().expect("digest");
    value["query_archive_digest"] = json!(format!(
        "{}{}",
        if digest.starts_with('0') { "1" } else { "0" },
        &digest[1..]
    ));
    let changed = value.to_string();
    assert_eq!(old.len(), changed.len(), "preserve original estimate sizes");
    super::super::history_tests::repair(f, "attempt-00-tool-result.json", |frame| {
        frame.payload["original_result"] = json!(changed);
    });
    for index in 1..4 {
        super::super::history_tests::repair(
            f,
            &format!("attempt-{index:02}-request.json"),
            |frame| {
                replace_text(&mut frame.payload, &old, &changed);
                super::super::history_tests::refresh_unretired_window(frame);
            },
        );
    }
    let h = history(f);
    h.verify()
        .expect("independently valid resealed model continuity");
    assert!(
        h.verify_worker_memory_observations(close, records, original, scope, queries)
            .is_err(),
        "valid model bytes cannot replace original Worker projection"
    );
}
fn replace_text(value: &mut serde_json::Value, old: &str, changed: &str) {
    match value {
        serde_json::Value::String(text) if text == old => *text = changed.into(),
        serde_json::Value::Array(values) => {
            for value in values {
                replace_text(value, old, changed);
            }
        }
        serde_json::Value::Object(values) => {
            for value in values.values_mut() {
                replace_text(value, old, changed);
            }
        }
        _ => {}
    }
}
async fn replay_cli(f: &Fixture) {
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),
        PathBuf::from,
    );
    let child = Command::new(target.join("debug/kinetra-supervisor"))
        .arg("--brain-sim-replay")
        .arg(target.join("debug/kinetra-worker"))
        .arg(f.directory.join("worker/origin.pb"))
        .arg(f.directory.join("root.json"))
        .arg(format!("{:032x}", f.clock.get()))
        .arg("3")
        .arg(&f.directory)
        .arg("8")
        .arg("--model-close")
        .arg(f.directory.join("close.json"))
        .arg("--planning-observations")
        .arg("--memory-robot")
        .arg(format!("{:032x}", 77))
        .env_remove("OPENAI_API_KEY")
        .env_remove("DEEPSEEK_API_KEY")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("actual supervisor replay");
    let output = tokio::time::timeout(Duration::from_secs(20), child.wait_with_output())
        .await
        .expect("replay deadline")
        .expect("reap");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).expect("output");
    assert!(text.contains("memory_history=original_query_archives_worker_delivery_fresh_state"));
    assert!(text.contains("physical_children=1"));
    assert!(text.contains("task_goal_verified=false"));
    assert!(text.contains("new_execution=unavailable"));
}
fn reopen(
    directory: &std::path::Path,
    original: &TaskDeclaration,
) -> (
    TaskCommandCloseRecord,
    Vec<TaskCommandRecord>,
    Vec<MemoryQueryArchive>,
) {
    let scope = TaskCommandScope::new(
        original.identity().id(),
        original.identity().session(),
        original.identity().declared_at().domain().id(),
    )
    .expect("command scope");
    let worker = directory.join("worker");
    let close = TaskCommandCloseRecord::read_from(
        &mut std::fs::File::open(worker.join("command-close.pb")).expect("close"),
        scope,
    )
    .expect("original close");
    let records: Vec<TaskCommandRecord> = (0..close.extent().expect("extent").record_count())
        .map(|index| {
            TaskCommandRecord::read_from(
                &mut std::fs::File::open(worker.join(format!("command-{index}.pb")))
                    .expect("command"),
                scope,
            )
            .expect("original stage")
        })
        .collect();
    let queries = records
        .iter()
        .filter_map(|record| {
            let kinetra_protocol::TaskCommandEvent::Input { bytes, .. } = record.event() else {
                return None;
            };
            matches!(
                bytes
                    .split(u8::is_ascii_whitespace)
                    .find(|part| !part.is_empty()),
                Some(b"memory" | b"memory-hex")
            )
            .then_some(record.input_index())
        })
        .map(|index| {
            let prepared = MemoryQueryArchive::read_from(
                &mut std::fs::File::open(worker.join(format!("memory-query-{index}.pb")))
                    .expect("independent original query"),
            )
            .expect("canonical query");
            delivered_query(&worker, index, prepared).expect("original delivered query")
        })
        .collect();
    (close, records, queries)
}

#[path = "brain_record_context_tests.rs"]
mod context_tests;

#[path = "brain_record_progress_joint_tests.rs"]
mod progress_joint_tests;

fn delivered_query(
    directory: &std::path::Path,
    input: u16,
    prepared: MemoryQueryArchive,
) -> Result<MemoryQueryArchive, Box<dyn std::error::Error>> {
    let mut delivered = None;
    for (name, capacity) in [("memory-expired", false), ("memory-capacity", true)] {
        let mut file = match std::fs::File::open(directory.join(format!("{name}-{input}.pb"))) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        let record = MemoryQueryArchive::read_from(&mut file)?;
        if capacity {
            validate_capacity(&prepared, &record)?;
        } else {
            validate_expiry(&prepared, &record)?;
        }
        if delivered.replace(record).is_some() {
            return Err("multiple original Memory delivery refusals".into());
        }
    }
    Ok(delivered.unwrap_or(prepared))
}
fn validate_capacity(
    prepared: &MemoryQueryArchive,
    delivered: &MemoryQueryArchive,
) -> Result<(), Box<dyn std::error::Error>> {
    use kinetra_protocol::{AgentMemoryRejectionCode, MemoryQueryOutcome};
    let (MemoryQueryOutcome::Response(response), MemoryQueryOutcome::Rejected(rejected)) =
        (prepared.outcome(), delivered.outcome())
    else {
        return Err("Memory capacity delivery requires an original prepared response".into());
    };
    if prepared.encode()?.len() <= 7500
        || rejected.request() != response.request()
        || rejected.code() != AgentMemoryRejectionCode::Capacity
        || rejected.charge() != Some((response.ordinal(), response.query_ordinal()))
        || rejected
            .at()
            .checked_duration_since(response.completed_at())
            .is_err()
        || rejected
            .wall_elapsed()
            .is_none_or(|elapsed| elapsed < response.wall_elapsed())
    {
        return Err("Memory capacity delivery differs from the original bounded response".into());
    }
    Ok(())
}
fn validate_expiry(
    prepared: &MemoryQueryArchive,
    delivered: &MemoryQueryArchive,
) -> Result<(), Box<dyn std::error::Error>> {
    use kinetra_protocol::{AgentMemoryRejectionCode, MemoryQueryOutcome};
    let (MemoryQueryOutcome::Response(response), MemoryQueryOutcome::Rejected(rejected)) =
        (prepared.outcome(), delivered.outcome())
    else {
        return Err("Memory delivery expiry requires an original prepared response".into());
    };
    let wait = response
        .request()
        .declaration()
        .identity()
        .deadline()
        .checked_duration_since(response.request().requested_at())?
        .min(std::time::Duration::from_millis(100));
    if rejected.request() != response.request()
        || rejected.code() != AgentMemoryRejectionCode::Expired
        || rejected.charge() != Some((response.ordinal(), response.query_ordinal()))
        || rejected
            .at()
            .checked_duration_since(response.completed_at())
            .is_err()
        || !rejected
            .wall_elapsed()
            .is_some_and(|elapsed| elapsed >= wait && elapsed >= response.wall_elapsed())
    {
        return Err("Memory delivery expiry differs from its original read or deadline".into());
    }
    Ok(())
}

#[test]
fn original_delivery_expiry_is_reopened_instead_of_prepared_response() {
    let prepared_bytes = include_bytes!("context_delivery_prepared.pb");
    let expired_bytes = include_bytes!("context_delivery_expired.pb");
    let prepared = MemoryQueryArchive::read_from(&mut prepared_bytes.as_slice())
        .expect("original preparation");
    let expired =
        MemoryQueryArchive::read_from(&mut expired_bytes.as_slice()).expect("original expiry");
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!("kinetra-delivery-replay-{nonce}"));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&directory)
        .expect("private fixture");
    let refusal = directory.join("memory-expired-2.pb");
    std::fs::write(&refusal, expired_bytes).expect("original expiry bytes");
    assert_eq!(
        delivered_query(&directory, 2, prepared.clone())
            .expect("delivered refusal")
            .encode()
            .expect("encode"),
        expired.encode().expect("encode")
    );
    assert_eq!(
        std::fs::read(&refusal).expect("unchanged original"),
        expired_bytes
    );
    std::fs::write(directory.join("memory-capacity-2.pb"), expired_bytes).expect("wrong refusal");
    assert!(delivered_query(&directory, 2, prepared.clone()).is_err());
    std::fs::remove_file(directory.join("memory-capacity-2.pb")).expect("remove invalid fixture");
    std::fs::write(&refusal, prepared_bytes).expect("prepared cannot replace refusal");
    assert!(delivered_query(&directory, 2, prepared.clone()).is_err());
    std::fs::write(&refusal, b"corrupt").expect("corrupt fixture");
    assert!(delivered_query(&directory, 2, prepared).is_err());
    std::fs::remove_dir_all(directory).expect("fixture cleanup");
}
