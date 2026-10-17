//! Actual Worker observations with controlled model decisions, never API evidence.
use super::*;
use kinetra_protocol::{
    TaskCommandCloseRecord, TaskCommandEvent, TaskCommandRecord, TaskCommandScope,
};
use std::path::Path;

fn observed_model_records(
    directory: &Path,
    task: u128,
    session: u128,
    command: &str,
    state: &str,
    feedback: &str,
) {
    model_records(directory, task, session, command, feedback);
    let read = |suffix: &str| -> Value {
        serde_json::from_slice(
            &std::fs::read(directory.join(format!("attempt-00-{suffix}.json")))
                .expect("controlled source"),
        )
        .expect("controlled frame")
    };
    let mut action_request = read("request")["payload"].clone();
    let model = action_request["request"]["model"].clone();
    let read_schema = json!({"type":"function","name":"read_state","strict":true,"parameters":{"type":"object","properties":{"query":{"type":"string","enum":["world_scene","robot_kinematics"]}},"required":["query"],"additionalProperties":false}});
    let original_tools = json!([read_schema, action_request["original_tools"][0]]);
    let mut state_request = action_request.clone();
    state_request["original_tools"] = original_tools.clone();
    state_request["request"]["tools"] = json!([{"name":"read_state","description":"controlled fixture","input_schema":read_schema["parameters"],"output_schema":null,"metadata":{}}]);
    state_request["request"]["tool_choice"] = json!({"type":"named","name":"read_state"});
    let reserved = serde_json::to_vec(&state_request["request"])
        .expect("request")
        .len()
        + 2000;
    state_request["admission_tokens"] = json!(reserved);
    let mut state_response = read("response")["payload"].clone();
    state_response["id"] = json!("response_state");
    state_response["model"] = model;
    state_response["content"] = json!([{"type":"tool_call","id":"state_call","name":"read_state","arguments":{"query":"world_scene"},"raw_arguments":null,"metadata":{}}]);
    let messages = action_request["request"]["messages"]
        .as_array_mut()
        .expect("messages");
    messages.push(json!({"role":"assistant","content":state_response["content"],"metadata":{}}));
    messages.push(json!({"role":"tool","content":[{"type":"tool_result","call_id":"state_call","name":"read_state","content":[{"type":"text","text":state}],"is_error":false,"metadata":{}}],"metadata":{}}));
    action_request["original_tools"] = original_tools;
    action_request["admission_turns"] = json!(2);
    action_request["admission_tool_calls"] = json!(1);
    action_request["admission_tokens"] = json!(
        reserved
            + serde_json::to_vec(&action_request["request"])
                .expect("next request")
                .len()
            + 2000
    );
    let root: Value =
        serde_json::from_slice(&std::fs::read(directory.join("root.json")).expect("root"))
            .expect("frame");
    let mut items = vec![
        (0, "root", "Root", root["payload"].clone()),
        (0, "request", "Request", state_request),
        (0, "response", "Response", state_response),
        (
            0,
            "decision",
            "Decision",
            json!({"accepted":true,"response_id":"response_state","call_id":"state_call"}),
        ),
        (
            0,
            "tool-result",
            "ToolResult",
            json!({"response_id":"response_state","call_id":"state_call","original_result":state}),
        ),
        (
            0,
            "tool-result-decision",
            "ToolResultDecision",
            json!({"accepted":true}),
        ),
        (1, "request", "Request", action_request),
    ];
    for (suffix, kind) in [
        ("response", "Response"),
        ("decision", "Decision"),
        ("action-binding", "ActionBinding"),
        ("tool-result", "ToolResult"),
        ("tool-result-decision", "ToolResultDecision"),
    ] {
        items.push((1, suffix, kind, read(suffix)["payload"].clone()));
    }
    publish_history(directory, task, session, items);
}

fn publish_history(
    directory: &Path,
    task: u128,
    session: u128,
    items: Vec<(u16, &str, &str, Value)>,
) {
    let mut members = Vec::new();
    for (index, (attempt, suffix, kind, payload)) in items.into_iter().enumerate() {
        let at = u64::try_from(index).expect("finite index") * 2 + 1;
        let checked =
            matches!(kind, "Request" | "Decision" | "ToolResultDecision").then_some(at - 1);
        let body = history_frame(task, session, kind, at, checked, &payload).replacen(
            "\"attempt\":0",
            &format!("\"attempt\":{attempt}"),
            1,
        );
        members.push(json!({"kind":kind,"attempt":attempt,"at_nanos":at,"digest":kinetra_protocol::learning_content_digest(&body),"accepted":payload["accepted"].as_bool(),"tool":kind=="Decision" && payload["call_id"].is_string()}));
        let name = if kind == "Root" {
            "root.json".into()
        } else {
            format!("attempt-{attempt:02}-{suffix}.json")
        };
        std::fs::write(directory.join(name), body).expect("controlled original source");
    }
    std::fs::remove_file(directory.join("attempt-00-action-binding.json"))
        .expect("state has no action binding");
    let close = history_frame(
        task,
        session,
        "Close",
        25,
        None,
        &json!({"producer_closed":true,"end":"CallerReturned","attempts":2,"records":members}),
    )
    .replacen("\"attempt\":0", "\"attempt\":1", 1);
    std::fs::write(directory.join("close.json"), close).expect("controlled closure");
}

fn original_state(directory: &Path, scope: TaskCommandScope) -> String {
    let close = TaskCommandCloseRecord::read_from(
        &mut std::fs::File::open(directory.join("command-close.pb")).expect("close"),
        scope,
    )
    .expect("original close");
    let states = (0..close.extent().expect("extent").record_count())
        .filter_map(|index| {
            let record = TaskCommandRecord::read_from(
                &mut std::fs::File::open(directory.join(format!("command-{index}.pb")))
                    .expect("record"),
                scope,
            )
            .expect("original record");
            match record.event() {
                TaskCommandEvent::Response {
                    bytes,
                    original_input: None,
                } if serde_json::from_str::<Value>(bytes)
                    .is_ok_and(|body| body["context_id"].is_string()) =>
                {
                    Some(bytes.clone())
                }
                _ => None,
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        states.len(),
        1,
        "one original query, no reconstructed observation"
    );
    states[0].clone()
}

#[test]
fn public_planning_replay_associates_actual_worker_observation_and_refuses_consistent_model_substitution()
 {
    let mut recorded = Recorded::new();
    let command = original_once(&mut recorded, 4, "response_action", "action_call");
    recorded.session.send(&command);
    let feedback = recorded.session.read();
    assert!(feedback.contains("\"verified\":true"));
    let origin = recorded.prefix(0).origin().clone();
    recorded.session.close();
    let identity = origin.declaration().identity();
    let scope = TaskCommandScope::new(
        identity.id(),
        identity.session(),
        identity.declared_at().domain().id(),
    )
    .expect("scope");
    let state = original_state(&recorded.directory, scope);
    let directory = recorded.directory.with_extension("observed-model");
    std::fs::create_dir(&directory).expect("owned fixture");
    std::fs::rename(&recorded.directory, directory.join("worker")).expect("owned original sources");
    recorded.directory = directory.join("worker");
    let task = directory.join("independent-task.pb");
    std::fs::write(&task, origin.encode().expect("original task")).expect("independent root");
    let root = directory.join("independent-model.json");
    let write_model = |body: &str| {
        observed_model_records(
            &directory,
            identity.id().as_u128(),
            identity.session().as_u128(),
            &command,
            body,
            feedback.trim_end_matches('\n'),
        );
        std::fs::copy(directory.join("root.json"), &root).expect("independent model root");
    };
    write_model(&state);
    let input = original_input(&recorded.directory, scope, &command);
    let worker = Path::new(env!("CARGO_BIN_EXE_kinetra-worker"));
    let verify = |planning: bool| {
        let mut process = Command::new(worker.with_file_name("kinetra-supervisor"));
        process
            .arg("--brain-sim-replay")
            .arg(worker)
            .arg(&task)
            .arg(&root)
            .arg("00000000000000000000000000000007")
            .arg("1")
            .arg(&directory)
            .arg(input.to_string())
            .arg("--model-close")
            .arg(directory.join("close.json"));
        if planning {
            process.arg("--planning-observations");
        }
        process
            .env_remove("OPENAI_API_KEY")
            .env_remove("DEEPSEEK_API_KEY")
            .output()
            .expect("read-only original replay")
    };
    let original = original_worker_sources(&recorded.directory);
    let output = verify(true);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).expect("status");
    assert!(text.contains("planning_observations=original_worker_bytes_consumed_context observation_authority=not_evaluated"));
    assert!(text.contains("original_model_worker_actions=1"));
    assert!(text.contains("task_goal_verified=false"));
    assert!(text.contains("physical_children=1"));
    assert!(text.contains("real_provider=not_evaluated"));
    assert!(text.contains("new_execution=unavailable"));
    assert_eq!(original_worker_sources(&recorded.directory), original);
    // All controlled model messages, budgets and digests are rebuilt consistently.
    // The independent Worker bytes still reject this substituted model observation.
    let mut changed: Value = serde_json::from_str(&state).expect("original state");
    changed["observation"]["source_substitution_fixture"] = json!(true);
    write_model(&changed.to_string());
    let ordinary = verify(false);
    assert!(
        ordinary.status.success(),
        "{}",
        String::from_utf8_lossy(&ordinary.stderr)
    );
    let rejected = verify(true);
    assert!(!rejected.status.success());
    assert!(rejected.stdout.is_empty(), "no partial success claim");
    write_model(&state);
    assert!(verify(true).status.success());
    reject_changed_physical_source(&recorded.directory, || verify(true));
    assert_eq!(original_worker_sources(&recorded.directory), original);
    drop(recorded);
    std::fs::remove_dir_all(directory).expect("owned fixture cleanup");
}
