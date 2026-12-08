//! Actual configured Supervisor read route and normalized model data; provider=none.
use super::{Binding, Config, TaskRecording, call, tests};
use kinetra_core::MemorySearchTerms;
use kinetra_protocol::{ContextArchive, ContextQueryArchive, ContextQueryOutcome};
use serde_json::Value;
use std::{
    path::Path,
    time::{Duration, Instant},
};
use tokio::{
    io::BufReader,
    process::{ChildStdin, ChildStdout},
};
#[test]
fn export_only_progress_preserves_recording_without_model_read_guidance() {
    let repository = tests::directory("progress-export-only");
    let mut args = vec![
        "--record-task-progress-memory".into(),
        "--memory-export-only".into(),
        "--memory-repository".into(),
        repository.as_os_str().to_owned(),
        "--context-robot".into(),
        format!("{:032x}", 77).into(),
    ];
    let config = Config::take(&mut args)
        .expect("explicit operator configuration")
        .expect("repository configured");
    assert!(args.is_empty());
    assert_eq!(config.record_task, TaskRecording::Progress);
    assert!(!config.policy.reads_enabled());
    assert_eq!(config.recording_guidance(), "");
    let mut command = tokio::process::Command::new("/fixture/worker");
    config.worker_arguments(&mut command);
    assert!(
        command
            .as_std()
            .get_args()
            .any(|arg| arg == "--record-task-progress-memory")
    );
    std::fs::remove_dir_all(repository).expect("owned private fixture");
}
#[test]
fn explicit_progress_config_forwards_only_the_selected_recording_mode() {
    let repository = tests::directory("progress-config");
    let mut args = vec![
        "--record-task-progress-memory".into(),
        "--memory-repository".into(),
        repository.as_os_str().to_owned(),
        "--context-robot".into(),
        format!("{:032x}", 77).into(),
    ];
    let config = Config::take(&mut args)
        .expect("trusted flags")
        .expect("configured");
    assert_eq!(config.record_task, TaskRecording::Progress);
    assert!(args.is_empty());
    assert!(config.recording_guidance().contains("task-progress-v1"));
    let mut command = tokio::process::Command::new("/fixture/worker");
    config.worker_arguments(&mut command);
    let args = command.as_std().get_args().collect::<Vec<_>>();
    assert!(
        args.iter()
            .any(|arg| *arg == "--record-task-progress-memory")
    );
    assert!(!args.iter().any(|arg| *arg == "--record-task-memory"));
    std::fs::remove_dir_all(repository).expect("owned fixture");
    println!(
        "supervisor_progress_config explicit_operator=true exclusive_modes=true original_scope_required=true progress_flag_forwarded=true model_cannot_configure=true provider=none"
    );
}
#[test]
fn actual_supervisor_progress_route_preserves_complete_context_domain_and_fresh_state() {
    let repository = tests::directory("progress-route-repository");
    let evidence = tests::directory("progress-route-evidence");
    let mut config = tests::config(&repository);
    config.record_task = TaskRecording::Progress;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let deadline = Instant::now() + Duration::from_secs(35);
        let worker = evidence.join("worker");
        let (mut child, mut input, mut output, bootstrap) =
            tests::open_worker(&config, &worker, deadline).await;
        call(&mut input, &mut output, "record", deadline)
            .await
            .expect("trusted recording");
        let binding = tests::original_binding(&config, &bootstrap, worker.join("origin.pb")).await;
        let mut previous: Option<Value> = None;
        let mut route = Vec::with_capacity(10);
        let mut refusals = Vec::with_capacity(12);
        for entity in [4_u128, 5, 6] {
            let state: Value = serde_json::from_str(
                &call(&mut input, &mut output, "state", deadline)
                    .await
                    .expect("fresh state"),
            )
            .expect("state fields");
            route.push(serde_json::json!({"kind":"state","feedback":state}));
            let command = original_invocation(&bootstrap, &state, entity);
            let result: Value = serde_json::from_str(
                &call(&mut input, &mut output, &command, deadline)
                    .await
                    .expect("actual typed invocation"),
            )
            .expect("actual outcome");
            route.push(serde_json::json!({"kind":"invoke","command":command,"feedback":result}));
            assert_eq!(result["verified"], true);
            if entity == 6 {
                assert_eq!(result["feedback"]["task_completed"], true);
            } else {
                let query =
                    read_progress(&binding, &mut input, &mut output, deadline, &mut refusals).await;
                route.push(serde_json::json!({"kind":"memory","feedback":query}));
                let record = query["memory_query"]["snapshot"]["records"][0].clone();
                assert_eq!(record["revision"], if entity == 4 { 1 } else { 2 });
                if let Some(old) = previous.as_ref() {
                    for field in ["id", "created_at", "retention_anchor", "expires"] {
                        assert_eq!(record[field], old[field]);
                    }
                }
                let (feedback, rejected) =
                    tests::delivered_context(&binding, &mut input, &mut output, deadline).await;
                refusals.extend(
                    rejected
                        .into_iter()
                        .map(|feedback| serde_json::json!({"kind":"context","feedback":feedback})),
                );
                route.push(serde_json::json!({"kind":"context","feedback":feedback}));
                assert_context_domain(&worker, &feedback, &record).await;
                assert_eq!(feedback["fresh_state_required"], true);
                assert_eq!(feedback["current_observation"], false);
                assert_eq!(feedback["execution_authority"], false);
                previous = Some(record);
            }
        }
        drop(input);
        assert!(
            tokio::time::timeout_at(deadline.into(), child.wait())
                .await
                .expect("original deadline")
                .expect("reap completed owner")
                .success()
        );
        drop(output);
        let snapshot = tests::cold_snapshot(repository.join("memory.archive")).await;
        let record = snapshot["records"]
            .as_array()
            .expect("records")
            .iter()
            .find(|r| r["tags"] == serde_json::json!(["task-progress-v1"]))
            .expect("current progress");
        assert_eq!(record["revision"], 3);
        assert!(
            record["body"]
                .as_str()
                .expect("body")
                .contains("final_return_confirmed=true")
        );
        retain_route(&repository, &worker, &route, &refusals).await;
    });
    runtime.shutdown_timeout(Duration::from_secs(5));
    println!(
        "supervisor_progress_bridge actual_worker=true supervisor_config=true model_tool_route=true initial_and_updated_progress=true transport_v2_domain_normalized=true original_query_digest=true original_creation_retention=true fresh_state_each_action=true original_goal_complete=true actual_actions=3 provider=none"
    );
    std::fs::remove_dir_all(repository).expect("owned repository");
    std::fs::remove_dir_all(evidence).expect("owned evidence");
}
async fn read_progress(
    binding: &Binding,
    input: &mut ChildStdin,
    output: &mut BufReader<ChildStdout>,
    deadline: Instant,
    refusals: &mut Vec<Value>,
) -> Value {
    let terms = MemorySearchTerms::new("task-progress-v1").expect("terms");
    let (feedback, rejected) =
        tests::delivered_memory(binding, &terms, input, output, deadline).await;
    refusals.extend(
        rejected
            .into_iter()
            .map(|feedback| serde_json::json!({"kind":"memory","feedback":feedback})),
    );
    assert_eq!(feedback["memory_query"]["health"], "Available");
    assert_eq!(
        feedback["memory_query"]["snapshot"]["records"]
            .as_array()
            .expect("records")
            .len(),
        1
    );
    assert_eq!(feedback["fresh_state_required"], true);
    feedback
}
async fn assert_context_domain(directory: &Path, feedback: &Value, record: &Value) {
    let directory = directory.to_path_buf();
    let expected = feedback["query_archive_digest"]
        .as_str()
        .expect("original digest")
        .to_owned();
    let (packet, version) = tokio::task::spawn_blocking(move || {
        let mut found = None;
        for entry in std::fs::read_dir(directory).expect("bounded fixture records") {
            let entry = entry.expect("fixture entry");
            if !entry
                .file_name()
                .to_string_lossy()
                .starts_with("context-query-")
            {
                continue;
            }
            let bytes = std::fs::read(entry.path()).expect("original bytes");
            let (archive, digest) =
                ContextQueryArchive::decode_with_digest(&bytes).expect("canonical query");
            let hex = digest.iter().fold(String::new(), |mut s, b| {
                use std::fmt::Write as _;
                write!(&mut s, "{b:02x}").expect("string");
                s
            });
            if hex != expected {
                continue;
            }
            let ContextQueryOutcome::Response(response) = archive.outcome() else {
                panic!("actual Context");
            };
            let transport = response
                .archive()
                .encode()
                .expect("exact original encoding");
            let canonical = ContextArchive::new(response.archive().recorded_packet().clone())
                .encode()
                .expect("canonical domain representation");
            found = Some((
                serde_json::from_slice::<Value>(&canonical[48..]).expect("domain body"),
                transport[8],
            ));
        }
        found.expect("independent original Context with exact digest")
    })
    .await
    .expect("ordinary source inspection");
    assert_eq!(version, 2);
    let restored = kinetra_openai::original_context_packet(&feedback["context_query"]["packet"])
        .expect("model full domain data");
    assert_eq!(restored, packet);
    assert_eq!(restored["version"], 1);
    assert!(restored.get("keys").is_none() && restored.get("atoms").is_none());
    assert_eq!(restored["history"]["entries"][0]["record"], *record);
}

fn original_invocation(bootstrap: &Value, state: &Value, entity: u128) -> String {
    let text = |value: &Value| value.as_str().expect("original identity").to_owned();
    let context = u128::from_str_radix(&text(&state["context_id"]), 16).expect("original context");
    format!(
        "invoke-once {} {} 726573706f6e73655f{:02x} 63616c6c5f{:02x} {entity:032x} {context} {} {} {} {} {}",
        text(&bootstrap["task_id"]),
        text(&bootstrap["session_id"]),
        0x30 + entity,
        0x30 + entity,
        text(&state["next_invocation_id"]),
        text(&state["skill_id"]),
        state["skill_revision"].as_u64().expect("skill revision"),
        state["scene_revision"].as_u64().expect("scene revision"),
        state["state_version"].as_u64().expect("state version")
    )
}

async fn retain_route(repository: &Path, worker: &Path, route: &[Value], refusals: &[Value]) {
    let Some(destination) = std::env::var_os("KINETRA_SUPERVISOR_PROGRESS_EVIDENCE") else {
        return;
    };
    let repository = repository.to_path_buf();
    let worker = worker.to_path_buf();
    let route = route.to_vec();
    assert!(refusals.len() <= 12);
    let refusals = refusals.to_vec();
    tokio::task::spawn_blocking(move || {
        use std::{io::Write as _,os::unix::fs::{DirBuilderExt,OpenOptionsExt}};
        let destination=std::path::PathBuf::from(destination);
        std::fs::DirBuilder::new().mode(0o700).create(&destination).expect("exclusive retained route");
        for (source,name) in [(repository,"repository"),(worker,"worker")] {
            let target=destination.join(name);
            std::fs::DirBuilder::new().mode(0o700).create(&target).expect("private retained directory");
            let mut count=0;
            for entry in std::fs::read_dir(source).expect("owned bounded fixture") {
                count+=1;assert!(count<=256);
                let entry=entry.expect("fixture entry");assert!(entry.file_type().expect("metadata").is_file());
                std::fs::copy(entry.path(),target.join(entry.file_name())).expect("retained original file");
            }
        }
        let mut output=std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(destination.join("route.json")).expect("exclusive route data");
        let bytes=serde_json::to_vec(&serde_json::json!({"provider":"none","normalized_tool_route":true,"model_calls":0,"events":route,"test_orchestration_refusals":refusals,"refusal_profile":"separately-paid-expired-reads-v1"})).expect("actual route");
        output.write_all(&bytes).expect("complete original route");output.sync_all().expect("sync route");
    }).await.expect("ordinary evidence retention");
}
