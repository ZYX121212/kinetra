//! Host-clock development bridge tests; fixed stimuli are not model acceptance.
#![cfg(not(feature = "mujoco-worker-shared"))]
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdout, Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};
struct Session {
    child: Arc<Mutex<Child>>,
    reader: BufReader<ChildStdout>,
    done: Option<mpsc::Sender<()>>,
    watchdog: Option<thread::JoinHandle<()>>,
}
#[derive(Clone, Copy)]
enum TaskMemory {
    Disabled,
    Enabled,
    Progress,
}
impl Session {
    fn new() -> Self {
        Self::with_destination(None)
    }
    fn with_destination(destination: Option<&std::path::Path>) -> Self {
        Self::with_scenario(destination, false)
    }
    fn with_scenario(destination: Option<&std::path::Path>, scene_change: bool) -> Self {
        Self::with_context_scope(destination, scene_change, false)
    }
    fn with_context_scope(
        destination: Option<&std::path::Path>,
        scene_change: bool,
        context: bool,
    ) -> Self {
        Self::with_experience_export(destination, scene_change, context, false)
    }
    fn with_experience_export(
        destination: Option<&std::path::Path>,
        scene_change: bool,
        context: bool,
        export: bool,
    ) -> Self {
        Self::with_memory_repository(destination, scene_change, context, export, None)
    }
    fn with_memory_repository(
        destination: Option<&std::path::Path>,
        scene_change: bool,
        context: bool,
        export: bool,
        repository: Option<&std::path::Path>,
    ) -> Self {
        Self::with_task_memory(
            destination,
            scene_change,
            context,
            export,
            repository,
            TaskMemory::Disabled,
        )
    }
    fn with_task_memory(
        destination: Option<&std::path::Path>,
        scene_change: bool,
        context: bool,
        export: bool,
        repository: Option<&std::path::Path>,
        task_memory: TaskMemory,
    ) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_kinetra-worker"));
        command.arg("--brain-sim-session");
        match task_memory {
            TaskMemory::Disabled => {}
            TaskMemory::Enabled => {
                command.arg("--record-task-memory");
            }
            TaskMemory::Progress => {
                command.arg("--record-task-progress-memory");
            }
        }
        if export {
            command.arg("--export-sim-experience");
        }
        if let Some(path) = repository {
            command.arg("--memory-repository").arg(path);
        }
        if context {
            command.args(["--context-robot", "0000000000000000000000000000004d"]);
        }
        if scene_change {
            command.arg("--scene-change-once");
        }
        if let Some(path) = destination {
            command.arg("--evidence-directory").arg(path);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("worker");
        let reader = BufReader::new(child.stdout.take().expect("stdout"));
        let child = Arc::new(Mutex::new(child));
        let watched = Arc::clone(&child);
        let (done, rx) = mpsc::channel();
        let watchdog = thread::spawn(move || {
            if rx.recv_timeout(Duration::from_secs(40)).is_err() {
                let _ = watched.lock().expect("child").kill();
            }
        });
        let mut session = Self {
            child,
            reader,
            done: Some(done),
            watchdog: Some(watchdog),
        };
        let bootstrap = session.read();
        assert!(bootstrap.contains("local_simulation"));
        let scenario = if scene_change {
            "scene_change_once"
        } else {
            "nominal"
        };
        assert!(bootstrap.contains(&format!("\"simulation_scenario\":\"{scenario}\"")));
        session
    }
    fn send(&self, command: &str) {
        let mut child = self.child.lock().expect("child");
        let input = child.stdin.as_mut().expect("stdin");
        writeln!(input, "{command}").expect("command");
        input.flush().expect("flush");
    }
    fn read(&mut self) -> String {
        let mut line = String::new();
        assert!(
            self.reader.read_line(&mut line).expect("line") > 0,
            "worker closed before response"
        );
        line
    }
    fn state(&mut self) -> u64 {
        self.send("state");
        let line = self.read();
        let start = line.find("\"scene_revision\":").expect("scene") + "\"scene_revision\":".len();
        line[start..]
            .split(',')
            .next()
            .expect("version")
            .parse()
            .expect("number")
    }
    fn close(&mut self) {
        self.close_with_status(true);
    }
    fn close_with_status(&mut self, success: bool) {
        self.child.lock().expect("child").stdin.take();
        for _ in 0..500 {
            let status = self
                .child
                .lock()
                .expect("child")
                .try_wait()
                .expect("status");
            if let Some(status) = status {
                assert_eq!(status.success(), success);
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("worker did not exit after local parent closed");
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        if let Some(done) = self.done.take() {
            let _ = done.send(());
        }
        if let Some(watchdog) = self.watchdog.take() {
            let _ = watchdog.join();
        }
        let mut child = self
            .child
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let _ = child.kill();
        let _ = child.wait();
    }
}
#[test]
fn persistent_bridge_verifies_original_goal_and_reaps_after_eof() {
    let mut session = Session::new();
    for entity in [5, 4, 6] {
        session.send("model");
        assert!(session.read().contains("model_attempt_reserved"));
        let version = session.state();
        session.send(&format!("invoke {entity:032x} {version}"));
        let result = session.read();
        assert!(result.contains("\"verified\":true"));
        assert!(result.contains("\"stationary\":true"));
        assert_eq!(result.contains("\"task_completed\":true"), entity == 6);
    }
    session.close();
}
#[test]
fn explicit_stop_and_parent_loss_settle_motion_without_goal_success() {
    for disconnect in [false, true] {
        let mut session = Session::new();
        let version = session.state();
        session.send(&format!("invoke {:032x} {version}", 4));
        thread::sleep(Duration::from_millis(80));
        if disconnect {
            session.child.lock().expect("child").stdin.take();
        } else {
            session.send("stop");
        }
        let result = session.read();
        assert!(result.contains("\"verified\":false"));
        assert!(result.contains("\"task_completed\":false"));
        assert!(result.contains("\"stationary\":true"));
        assert!(result.contains("\"stopped\":true"));
        session.close();
    }
}

struct Recorded {
    directory: std::path::PathBuf,
    session: Session,
}
impl Recorded {
    fn new() -> Self {
        Self::with_scenario(false)
    }
    fn with_scenario(scene_change: bool) -> Self {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "kinetra-brain-physical-{}-{:?}-{nonce}",
            std::process::id(),
            std::thread::current().id()
        ));
        let mut session = Session::with_scenario(Some(&directory), scene_change);
        session.send("record");
        let response = session.read();
        assert!(response.contains("\"recording_ready\":true"));
        assert!(response.contains("\"task_prefix\":0"));
        Self { directory, session }
    }
    fn prefix(&self, index: usize) -> kinetra_protocol::TaskTransitionArchive {
        kinetra_protocol::TaskTransitionArchive::read_from(
            &mut std::fs::File::open(self.directory.join(format!("session-prefix-{index}.pb")))
                .expect("original prefix"),
        )
        .expect("canonical reopened prefix")
    }
}
impl Drop for Recorded {
    fn drop(&mut self) {
        // Reap the producer before removing its files, including assertion unwinds.
        // Session's Drop still retires its watchdog and safely repeats terminal cleanup.
        let mut child = self
            .session
            .child
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let _ = child.kill();
        let _ = child.wait();
        drop(child);
        if std::thread::panicking() {
            eprintln!(
                "failed original Worker records retained: {}",
                self.directory.display()
            );
        } else {
            std::fs::remove_dir_all(&self.directory).expect("remove own recording");
        }
    }
}
#[test]
fn recorded_commands_reopen_zero_motion_budgets_world_source_and_cancel() {
    let mut r = Recorded::new();
    assert_eq!(r.prefix(0).produced_count(), 0);
    assert!(!r.directory.join("world-prefix-0.pb").exists());
    r.session.send("model");
    assert!(r.session.read().contains("\"task_prefix\":1"));
    assert_eq!(r.prefix(1).produced_count(), 1);
    r.session.state();
    assert_eq!(r.prefix(2).produced_count(), 2);
    let world = kinetra_protocol::WorldSourceArchive::<256>::read_from(
        &mut std::fs::File::open(r.directory.join("world-prefix-2.pb")).expect("source"),
    )
    .expect("source bytes");
    assert_eq!(world.events().len(), 4);
    assert_eq!(world.runtime_id(), r.prefix(2).origin().runtime_id());
    r.session.send("stop");
    let stopped = r.session.read();
    assert!(stopped.contains("\"stopped\":true"));
    assert!(stopped.contains("\"task_prefix\":3"));
    assert_eq!(r.prefix(3).produced_count(), 3);
    r.session.close();
    assert!(!r.directory.join("step-0.pb").exists());
}
#[test]
fn recorded_original_goal_reopens_all_physical_children_and_terminal_prefix() {
    let mut r = Recorded::new();
    let mut prefix = 0;
    for (slot, entity) in [5, 4, 6].into_iter().enumerate() {
        r.session.send("model");
        r.session.read();
        prefix += 1;
        let version = r.session.state();
        prefix += 1;
        r.session.send(&format!("invoke {entity:032x} {version}"));
        let response = r.session.read();
        prefix += 1;
        assert!(response.contains("\"verified\":true"));
        assert!(response.contains(&format!("\"task_prefix\":{prefix}")));
        assert_eq!(response.contains("\"task_completed\":true"), entity == 6);
        let child = kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::read_from(
            &mut std::fs::File::open(r.directory.join(format!("step-{slot}.pb"))).expect("child"),
        )
        .expect("original child");
        assert_eq!(
            child.execution().runtime_id(),
            r.prefix(prefix).origin().runtime_id()
        );
        assert!(child.execution().events().len() > 1);
    }
    assert_eq!(r.prefix(prefix).produced_count(), 18);
    r.session.close();
    assert_eq!(r.prefix(prefix + 1).produced_count(), 18);
    assert_eq!(
        r.prefix(prefix).encode().expect("original"),
        r.prefix(prefix + 1).encode().expect("terminal")
    );
}
#[test]
fn unexpected_command_during_recorded_motion_stops_settles_and_preserves_failure() {
    let mut r = Recorded::new();
    let version = r.session.state();
    r.session.send(&format!("invoke {:032x} {version}", 4));
    thread::sleep(Duration::from_millis(80));
    r.session.send("state");
    let result = r.session.read();
    assert!(result.contains("\"stationary\":true"));
    assert!(result.contains("\"stopped\":true"));
    assert!(result.contains("\"task_completed\":false"));
    r.session.close_with_status(false);
    assert!(r.directory.join("step-0.pb").exists());
    assert_eq!(r.prefix(2).produced_count(), 5);
}
#[test]
fn recorded_prefix_collision_keeps_original_file_and_blocks_next_response() {
    let mut r = Recorded::new();
    let collision = r.directory.join("session-prefix-1.pb");
    std::fs::write(&collision, b"original conflict").expect("collision");
    r.session.send("model");
    let mut response = String::new();
    assert_eq!(
        r.session
            .reader
            .read_line(&mut response)
            .expect("closed after fault"),
        0
    );
    r.session.close_with_status(false);
    assert_eq!(
        std::fs::read(collision).expect("retained"),
        b"original conflict"
    );
    assert!(!r.directory.join("step-0.pb").exists());
    assert_eq!(r.prefix(0).produced_count(), 0);
}

#[test]
fn goal_refusals_with_fresh_context_keep_original_progress_and_allow_correction() {
    let mut r = Recorded::new();
    let version = r.session.state();
    r.session.send(&format!("invoke {:032x} {version}", 6));
    let rejected = r.session.read();
    assert!(rejected.contains("HomeBeforeVisits"));
    assert!(rejected.contains("\"executed\":false"));
    assert_eq!(r.prefix(2).produced_count(), 1);
    assert!(!r.directory.join("step-0.pb").exists());
    let version = r.session.state();
    r.session.send(&format!("invoke {:032x} {version}", 4));
    assert!(r.session.read().contains("\"verified\":true"));
    let version = r.session.state();
    r.session.send(&format!("invoke {:032x} {version}", 4));
    let rejected = r.session.read();
    assert!(rejected.contains("TargetAlreadyVisited"));
    assert!(rejected.contains("\"executed\":false"));
    assert!(!r.directory.join("step-1.pb").exists());
    for entity in [5, 6] {
        let version = r.session.state();
        r.session.send(&format!("invoke {entity:032x} {version}"));
        let result = r.session.read();
        assert!(result.contains("\"verified\":true"));
        assert_eq!(result.contains("\"task_completed\":true"), entity == 6);
    }
    r.session.close();
    assert!(!r.directory.join("step-3.pb").exists());
}

#[test]
fn worker_advertises_original_invocation_and_rejects_foreign_before_motion() {
    let mut r = Recorded::new();
    r.session.send("state");
    let state = r.session.read();
    let field = |name: &str| {
        let start = state.find(name).expect("field") + name.len();
        state[start..].split('"').next().expect("value").to_owned()
    };
    let invocation = field("\"next_invocation_id\":\"");
    let context = u128::from_str_radix(&field("\"context_id\":\""), 16).expect("context");
    r.session
        .send(&format!("invoke-bound {:032x} {context} {invocation}", 4));
    let result = r.session.read();
    assert!(result.contains("\"verified\":true"));
    assert!(result.contains(&format!("\"invocation_id\":\"{invocation}\"")));
    let child = kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::read_from(
        &mut std::fs::File::open(r.directory.join("step-0.pb")).expect("original child"),
    )
    .expect("reopen original physical child");
    let expected = kinetra_core::InvocationId::from_u128(
        u128::from_str_radix(&invocation, 16).expect("identity"),
    );
    assert!(child.execution().events().iter().any(|event| matches!(event.payload(),
        kinetra_core::ExecutionEventPayload::WorldIntentProposed { proposal } if proposal.invocation_id()==expected)));
    r.session.send("state");
    let state = r.session.read();
    let marker = "\"context_id\":\"";
    let start = state.find(marker).expect("context") + marker.len();
    let context = u128::from_str_radix(state[start..].split('"').next().expect("context"), 16)
        .expect("context");
    r.session
        .send(&format!("invoke-bound {:032x} {context} {invocation}", 5));
    r.session.close_with_status(false);
    assert!(r.directory.join("step-0.pb").exists());
    assert!(!r.directory.join("step-1.pb").exists());
}

fn original_once(r: &mut Recorded, entity: u128, response: &str, call: &str) -> String {
    r.session.send("state");
    let state: serde_json::Value = serde_json::from_str(&r.session.read()).expect("original state");
    let scope = r.prefix(0).origin().declaration().identity();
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
    format!(
        "invoke-once {:032x} {:032x} {} {} {entity:032x} {} {} {} {} {} {}",
        scope.id().as_u128(),
        scope.session().as_u128(),
        hex(response),
        hex(call),
        u128::from_str_radix(state["context_id"].as_str().expect("context"), 16).expect("context"),
        state["next_invocation_id"].as_str().expect("invocation"),
        state["skill_id"].as_str().expect("skill"),
        state["skill_revision"],
        state["scene_revision"],
        state["state_version"]
    )
}
#[test]
fn original_call_retransmissions_during_motion_and_after_fresh_state_return_exact_result() {
    let mut r = Recorded::new();
    let command = original_once(&mut r, 4, "response_original", "call_original");
    r.session.send(&command);
    r.session.send(&command);
    let result = r.session.read();
    assert!(result.contains("\"verified\":true"));
    assert_eq!(r.session.read(), result);
    let saved =
        std::fs::read_to_string(r.directory.join("call-0-result.txt")).expect("original result");
    assert_eq!(
        saved.split_once('\n').expect("timestamp").1,
        result.trim_end()
    );
    let request = std::fs::read_to_string(r.directory.join("call-0-request.txt"))
        .expect("pre-admission original");
    assert_eq!(request.split_once('\n').expect("timestamp").1, command);
    let next = original_once(&mut r, 5, "response_next", "call_next");
    r.session.send(&command);
    assert_eq!(r.session.read(), result);
    let mut conflicting = command
        .split_ascii_whitespace()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    conflicting[5] = format!("{:032x}", 5);
    r.session.send(&conflicting.join(" "));
    assert!(r.session.read().contains("\"call_conflict\":true"));
    assert!(!r.directory.join("step-1.pb").exists());
    r.session.send(&command);
    assert_eq!(r.session.read(), result);
    r.session.send(&next);
    assert!(r.session.read().contains("\"verified\":true"));
    let home = original_once(&mut r, 6, "response_home", "call_home");
    r.session.send(&home);
    let completed = r.session.read();
    assert!(completed.contains("\"task_completed\":true"));
    r.session.send(&home);
    assert_eq!(r.session.read(), completed);
    r.session.close();
    assert!(!r.directory.join("step-3.pb").exists());
    assert!(!r.directory.join("call-3-request.txt").exists());
}
#[test]
fn original_call_record_collision_blocks_dispatch_without_overwriting_original() {
    let mut r = Recorded::new();
    let command = original_once(&mut r, 4, "response_collision", "call_collision");
    std::fs::write(
        r.directory.join("call-0-request.txt"),
        b"original collision",
    )
    .expect("fixture");
    r.session.send(&command);
    r.session.close_with_status(false);
    assert_eq!(
        std::fs::read(r.directory.join("call-0-request.txt")).expect("original"),
        b"original collision"
    );
    assert!(!r.directory.join("step-0.pb").exists());
    assert!(!r.directory.join("call-0-result.txt").exists());
}

fn command_records(r: &Recorded) -> Vec<kinetra_protocol::TaskCommandRecord> {
    let root = r.prefix(0).origin().clone();
    let identity = root.declaration().identity();
    let scope = kinetra_protocol::TaskCommandScope::new(
        identity.id(),
        identity.session(),
        identity.declared_at().domain().id(),
    )
    .expect("independent original scope");
    let mut records = Vec::new();
    for index in 0..384 {
        let path = r.directory.join(format!("command-{index}.pb"));
        if !path.exists() {
            break;
        }
        let record = kinetra_protocol::TaskCommandRecord::read_from(
            &mut std::fs::File::open(path).expect("record"),
            scope,
        )
        .expect("public original reader");
        assert_eq!(usize::from(record.sequence()), index);
        assert!(record.recorded_at().as_nanos() >= record.received_at().as_nanos());
        records.push(record);
    }
    records
}
fn verify_command_history(
    r: &Recorded,
    records: &[kinetra_protocol::TaskCommandRecord],
    count: u16,
    inputs: u16,
) -> kinetra_protocol::TaskCommandHistory {
    let identity = r.prefix(0).origin().declaration().identity();
    let scope = kinetra_protocol::TaskCommandScope::new(
        identity.id(),
        identity.session(),
        identity.declared_at().domain().id(),
    )
    .expect("independent original root");
    kinetra_protocol::TaskCommandHistory::verify(
        records,
        scope,
        kinetra_protocol::TaskCommandExtent::new(count, inputs)
            .expect("independent fixture extent"),
    )
    .expect("consistent observed history")
}
#[test]
fn command_observations_preserve_conflicting_and_goal_rejected_inputs_and_duplicate_delivery() {
    use kinetra_protocol::{TaskCommandEvent as Event, TaskCommandReason as Reason};
    let mut r = Recorded::new();
    let early = original_once(&mut r, 6, "response_early", "call_early");
    r.session.send(&early);
    assert!(r.session.read().contains("HomeBeforeVisits"));
    let command = original_once(&mut r, 4, "response_original", "call_original");
    r.session.send(&command);
    r.session.send(&command);
    let result = r.session.read();
    assert_eq!(r.session.read(), result);
    let mut conflict = command
        .split_ascii_whitespace()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    conflict[5] = format!("{:032x}", 5);
    let conflict = conflict.join(" ");
    r.session.send(&conflict);
    assert!(r.session.read().contains("call_conflict"));
    r.session.send(&command);
    assert_eq!(r.session.read(), result);
    r.session.close();
    let records = command_records(&r);
    let history = verify_command_history(&r, &records, 34, 8);
    assert_eq!(history.rejected_inputs(), 2);
    assert_eq!(history.completed_local_writes(), 8);
    assert!(records.iter().any(|record|matches!(record.event(),Event::Input {bytes,complete:true} if bytes==format!("{conflict}\n").as_bytes())));
    assert!(
        records
            .iter()
            .any(|record| matches!(record.event(), Event::Rejected(Reason::Goal)))
    );
    assert!(
        records
            .iter()
            .any(|record| matches!(record.event(), Event::Rejected(Reason::CallConflict)))
    );
    let duplicates=records.iter().filter(|record|matches!(record.event(),Event::Response {bytes,original_input:Some(_)} if bytes==result.trim_end())).count();
    assert_eq!(duplicates, 2);
    for response in records
        .iter()
        .filter(|record| matches!(record.event(), Event::Response { .. }))
    {
        let index = response.input_index();
        assert!(records.iter().any(|record| record.input_index() == index
            && matches!(record.event(), Event::LocalWritePrepared)));
        assert!(records.iter().any(|record| record.input_index() == index
            && matches!(record.event(), Event::LocalWriteCompleted)));
    }
    assert!(!r.directory.join("step-1.pb").exists());
}
#[test]
fn bounded_command_observations_preserve_malformed_and_truncated_sources_without_execution() {
    use kinetra_protocol::{TaskCommandEvent as Event, TaskCommandReason as Reason};
    for (wire, expected, complete) in [
        (b"velocity 1 1\n".to_vec(), Reason::Malformed, true),
        (b"state".to_vec(), Reason::IncompleteInput, false),
        (vec![b'x'; 1537], Reason::IncompleteInput, false),
    ] {
        let mut r = Recorded::new();
        {
            let mut child = r.session.child.lock().expect("child");
            let input = child.stdin.as_mut().expect("input");
            input.write_all(&wire).expect("raw source");
            input.flush().expect("flush");
        }
        r.session.close_with_status(false);
        let records = command_records(&r);
        let history = verify_command_history(&r, &records, 6, 2);
        assert_eq!(history.rejected_inputs(), 1);
        assert_eq!(history.completed_local_writes(), 1);
        assert!(
            records.iter().any(
                |record| matches!(record.event(),Event::Rejected(reason) if *reason==expected)
            )
        );
        assert!(records.iter().any(|record|matches!(record.event(),Event::Input {bytes,complete:actual} if *actual==complete && bytes==&wire[..wire.len().min(1536)])));
        assert!(!r.directory.join("step-0.pb").exists());
    }
}
#[test]
fn command_observation_gate_blocks_new_work_and_records_actual_local_pipe_failure() {
    use kinetra_protocol::TaskCommandEvent as Event;
    let mut r = Recorded::new();
    std::fs::write(r.directory.join("command-4.pb"), b"original collision").expect("fixture");
    r.session.send("state");
    r.session.close_with_status(false);
    assert_eq!(
        std::fs::read(r.directory.join("command-4.pb")).expect("retained"),
        b"original collision"
    );
    assert!(!r.directory.join("step-0.pb").exists());
    let mut r = Recorded::new();
    let mut dummy = Command::new("true")
        .stdout(Stdio::piped())
        .spawn()
        .expect("closed-output fixture");
    let replacement = BufReader::new(dummy.stdout.take().expect("fixture output"));
    dummy.wait().expect("fixture reaped");
    drop(std::mem::replace(&mut r.session.reader, replacement));
    r.session.send("state");
    r.session.close_with_status(false);
    let records = command_records(&r);
    let history = verify_command_history(&r, &records, 8, 2);
    assert_eq!(history.failed_local_writes(), 1);
    assert_eq!(history.completed_local_writes(), 1);
    assert!(
        records
            .iter()
            .any(|record| matches!(record.event(), Event::LocalWriteFailed))
    );
    let failed = records
        .iter()
        .find(|record| matches!(record.event(), Event::LocalWriteFailed))
        .expect("failed write")
        .input_index();
    assert!(records.iter().any(|record| record.input_index() == failed
        && matches!(record.event(), Event::LocalWritePrepared)));
    assert!(!records.iter().any(|record| record.input_index() == failed
        && matches!(record.event(), Event::LocalWriteCompleted)));
    assert!(!r.directory.join("step-0.pb").exists());
}

#[test]
fn public_command_history_reopens_actual_duplicates_and_refuses_missing_or_substituted_source() {
    use kinetra_protocol::{
        TaskCommandEvent, TaskCommandExtent, TaskCommandHistory, TaskCommandHistoryError,
        TaskCommandRecord, TaskCommandScope,
    };
    let mut r = Recorded::new();
    let command = original_once(&mut r, 4, "history_response", "history_call");
    r.session.send(&command);
    r.session.send(&command);
    let original = r.session.read();
    assert!(original.contains("\"verified\":true"));
    assert_eq!(r.session.read(), original);
    let equivalent = format!("  {command}  ");
    r.session.send(&equivalent);
    assert_eq!(r.session.read(), original);
    r.session.close();
    assert!(r.directory.join("step-0.pb").exists());
    let records = command_records(&r);
    // The fixture sent exactly five original inputs, each with four record stages.
    // Counts are independent of discovering files; EOF is not a command input.
    assert!(records.iter().any(|record| matches!(record.event(), TaskCommandEvent::Input { bytes, complete: true } if bytes==format!("{equivalent}\n").as_bytes())));
    let extent = TaskCommandExtent::new(20, 5).expect("original fixture extent");
    let identity = r.prefix(0).origin().declaration().identity();
    let scope = TaskCommandScope::new(
        identity.id(),
        identity.session(),
        identity.declared_at().domain().id(),
    )
    .expect("independent original root");
    let summary = TaskCommandHistory::verify(&records, scope, extent).expect("actual history");
    assert_eq!(summary.completed_local_writes(), 5);
    assert_eq!(summary.pending_local_writes(), 0);
    assert_eq!(summary.undisposed_inputs(), 0);
    let omitted = records.iter().filter(|record| record.sequence() != 3);
    assert_eq!(
        TaskCommandHistory::verify(omitted, scope, extent),
        Err(TaskCommandHistoryError::Sequence)
    );
    let mut substituted = records.clone();
    let duplicate = substituted
        .iter()
        .position(|record| {
            matches!(
                record.event(),
                TaskCommandEvent::Response {
                    original_input: Some(_),
                    ..
                }
            )
        })
        .expect("duplicate");
    let original_record = &substituted[duplicate];
    let TaskCommandEvent::Response { original_input, .. } = original_record.event() else {
        panic!("selected duplicate response")
    };
    let changed = TaskCommandRecord::new(
        scope,
        original_record.sequence(),
        original_record.input_index(),
        original_record.received_at(),
        original_record.recorded_at(),
        TaskCommandEvent::Response {
            bytes: "substituted original outcome".into(),
            original_input: *original_input,
        },
    )
    .expect("individually valid replacement");
    let path = r.directory.join("substituted-observation.pb");
    changed
        .publish_new(&path)
        .expect("save close reopen replacement fixture");
    substituted[duplicate] =
        TaskCommandRecord::read_from(&mut std::fs::File::open(path).expect("replacement"), scope)
            .expect("single record is valid");
    assert_eq!(
        TaskCommandHistory::verify(&substituted, scope, extent),
        Err(TaskCommandHistoryError::Duplicate)
    );
    assert!(!r.directory.join("step-1.pb").exists());
}

fn command_close(r: &Recorded) -> kinetra_protocol::TaskCommandCloseRecord {
    let identity = r.prefix(0).origin().declaration().identity();
    let scope = kinetra_protocol::TaskCommandScope::new(
        identity.id(),
        identity.session(),
        identity.declared_at().domain().id(),
    )
    .expect("independent root");
    kinetra_protocol::TaskCommandCloseRecord::read_from(
        &mut std::fs::File::open(r.directory.join("command-close.pb")).expect("original closure"),
        scope,
    )
    .expect("public close reader")
}
#[test]
fn original_command_producer_end_distinguishes_eof_refusal_and_input_limit() {
    use kinetra_protocol::TaskCommandIngressEndReason as End;
    let mut r = Recorded::new();
    r.session.send("state");
    r.session.read();
    r.session.close();
    let close = command_close(&r);
    assert_eq!(
        close.ingress_end().expect("original end").reason(),
        End::Eof
    );
    assert_eq!(
        close
            .require_closed_history(&command_records(&r))
            .expect("closed source")
            .extent()
            .input_count(),
        2
    );
    let mut r = Recorded::new();
    r.session.send("unsupported");
    r.session.close_with_status(false);
    let close = command_close(&r);
    assert_eq!(
        close.ingress_end().expect("original end").reason(),
        End::RejectedInput
    );
    assert_eq!(
        close
            .require_closed_history(&command_records(&r))
            .expect("refusal source")
            .rejected_inputs(),
        1
    );
    let mut r = Recorded::new();
    // The original query budget is 48; do not enlarge it to reach the 64-input cap.
    for _ in 0..48 {
        r.session.send("state");
        r.session.read();
    }
    for _ in 0..15 {
        r.session.send("model");
        r.session.read();
    }
    r.session.close();
    let close = command_close(&r);
    assert_eq!(
        close.ingress_end().expect("original end").reason(),
        End::InputLimit
    );
    assert_eq!(
        close
            .require_closed_history(&command_records(&r))
            .expect("closed finite producer")
            .extent()
            .input_count(),
        64
    );
    assert!(!r.directory.join("step-0.pb").exists());
}
#[test]
fn stopped_worker_does_not_wait_for_open_stdin_or_claim_its_producer_ended() {
    let mut r = Recorded::new();
    r.session.send("stop");
    let response: serde_json::Value =
        serde_json::from_str(&r.session.read()).expect("stop receipt");
    assert_eq!(response["stopped"], true);
    assert_eq!(response["stationary"], true);
    assert_eq!(response["task_completed"], false);
    let until = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let mut child = r.session.child.lock().expect("child");
        assert!(
            child.stdin.is_some(),
            "input producer deliberately remains open"
        );
        if let Some(status) = child.try_wait().expect("actual process status") {
            assert!(status.success());
            break;
        }
        drop(child);
        assert!(
            std::time::Instant::now() < until,
            "stop never waits for EOF"
        );
        thread::sleep(Duration::from_millis(1));
    }
    let close = command_close(&r);
    assert!(
        close.ingress_end().is_none(),
        "never invent EOF from accepted stop"
    );
    assert!(matches!(
        close.require_closed_history(&command_records(&r)),
        Err(kinetra_protocol::TaskCommandCloseError::Incomplete)
    ));
    assert!(!r.directory.join("step-0.pb").exists());
}

#[test]
fn command_close_collision_retains_original_and_never_claims_final_success() {
    let mut r = Recorded::new();
    let path = r.directory.join("command-close.pb");
    std::fs::write(&path, b"original close collision").expect("fixture");
    r.session.close_with_status(false);
    assert_eq!(
        std::fs::read(path).expect("retained"),
        b"original close collision"
    );
    assert!(!r.directory.join("step-0.pb").exists());
}

#[path = "fixtures/brain_session_replay.rs"]
mod replay_cases;

#[test]
fn recorded_state_metadata_reopens_exact_world_sources_without_renewing_observations() {
    let mut r = Recorded::new();
    r.session.send("state");
    let body: serde_json::Value = serde_json::from_str(&r.session.read()).expect("state");
    let metadata = &body["observation"];
    let prefix = body["task_prefix"].as_u64().expect("prefix");
    let origin = r.prefix(0).origin().clone();
    assert_eq!(
        metadata["clock_id"],
        format!(
            "{:032x}",
            origin
                .declaration()
                .identity()
                .declared_at()
                .domain()
                .id()
                .get()
        )
    );
    assert_eq!(metadata["clock_kind"], "Monotonic");
    assert_eq!(metadata["execution_authority"], false);
    assert_eq!(metadata["validity_at_query"], "fresh");
    assert_eq!(metadata["robot_state"]["version"], body["state_version"]);
    assert_eq!(metadata["scene_revision"], body["scene_revision"]);
    let world = kinetra_protocol::WorldSourceArchive::<256>::read_from(
        &mut std::fs::File::open(r.directory.join(format!("world-prefix-{prefix}.pb")))
            .expect("original world"),
    )
    .expect("canonical world");
    let originals = world
        .events()
        .iter()
        .filter_map(|event| {
            if let kinetra_core::ExecutionEventPayload::WorldFrameEntity { entry } = event.payload()
            {
                Some(entry.record())
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    let projected = metadata["entities"].as_array().expect("fixed entities");
    assert_eq!(originals.len(), 3);
    assert_eq!(projected.len(), 3);
    for (record, entity) in originals.iter().zip(projected) {
        assert_eq!(
            entity["entity_id"],
            format!("{:032x}", record.entity_id().as_u128())
        );
        assert_eq!(entity["version"], record.version().get());
        assert_eq!(
            entity["source_id"],
            format!("{:032x}", record.source().as_u128())
        );
        assert_eq!(entity["observed_at_nanos"], record.observed_at().as_nanos());
        assert_eq!(entity["valid_until_nanos"], record.valid_until().as_nanos());
        assert_eq!(entity["confidence"], record.confidence().get());
        assert_eq!(
            metadata["frame_id"],
            format!("{:032x}", record.geometry().frame().as_u128())
        );
    }
    let checked = metadata["evaluated_at_nanos"]
        .as_u64()
        .expect("query check");
    assert!(
        metadata["robot_state"]["observed_at_nanos"]
            .as_u64()
            .expect("observation")
            <= checked
    );
    assert!(
        checked
            < metadata["robot_state"]["valid_until_nanos"]
                .as_u64()
                .expect("expiry")
    );
    let original_bytes = std::fs::read(r.directory.join(format!("world-prefix-{prefix}.pb")))
        .expect("original bytes");
    thread::sleep(Duration::from_millis(60));
    r.session.send("state");
    let later: serde_json::Value =
        serde_json::from_str(&r.session.read()).expect("new observation");
    assert!(
        later["observation"]["robot_state"]["observed_at_nanos"]
            .as_u64()
            .expect("new time")
            > metadata["robot_state"]["valid_until_nanos"]
                .as_u64()
                .expect("old expiry")
    );
    assert_eq!(
        original_bytes,
        std::fs::read(r.directory.join(format!("world-prefix-{prefix}.pb")))
            .expect("unchanged origin")
    );
    r.session.close();
}

#[path = "fixtures/brain_model_replay.rs"]
mod model_replay_cases;

#[path = "fixtures/brain_planning_geometry.rs"]
mod planning_geometry_cases;

#[path = "fixtures/memory_io_stop.rs"]
mod memory_io_stop;

#[path = "fixtures/brain_context_capture.rs"]
mod context_capture_cases;

#[test]
fn explicit_export_publishes_actual_closed_world_experience_without_restoring_task_authority() {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "kinetra-memory-export-{}-{nonce}",
        std::process::id()
    ));
    let mut session = Session::with_experience_export(Some(&directory), false, true, true);
    session.send("record");
    assert!(session.read().contains("recording_ready"));
    let mut r = Recorded { directory, session };
    r.session.state();
    r.session.send("invoke 00000000000000000000000000000004 1");
    assert!(r.session.read().contains("\"verified\":true"));
    r.session.send("stop");
    assert!(r.session.read().contains("\"stopped\":true"));
    r.session.close();
    let memory = kinetra_protocol::MemoryArchive::read_from(
        &mut std::fs::File::open(r.directory.join("memory.archive"))
            .expect("automatic published experience"),
    )
    .expect("cold strict Memory");
    let records = memory.snapshot().records();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].kind(), kinetra_core::MemoryKind::Experience);
    assert_eq!(
        records[0].evidence(),
        kinetra_core::MemoryEvidence::VerifiedSuccess
    );
    let world_bytes =
        std::fs::read(r.directory.join("step-0.pb")).expect("independent original source");
    let (_, digest) =
        kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::decode_with_digest(&world_bytes)
            .expect("complete original World");
    assert_eq!(records[0].sources()[0].digest(), digest);
    assert!(records[0].body().contains("Historical World"));
    assert!(r.directory.join("session-close.pb").exists());
    println!(
        "world_memory_auto_export actual_worker=true actual_world_child=true session_closed=true memory_cold_reopened=true original_digest=true historical_only=true provider=none"
    );
}

fn export_recording(scene_change: bool) -> Recorded {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "kinetra-memory-export-fault-{}-{nonce}",
        std::process::id()
    ));
    let mut session = Session::with_experience_export(Some(&directory), scene_change, true, true);
    session.send("record");
    assert!(session.read().contains("recording_ready"));
    Recorded { directory, session }
}
#[test]
fn automatic_export_preserves_actual_failed_world_child_as_failure() {
    let mut r = export_recording(true);
    r.session.state();
    r.session.send("invoke 00000000000000000000000000000004 1");
    assert!(r.session.read().contains("\"verified\":false"));
    r.session.send("stop");
    assert!(r.session.read().contains("\"stopped\":true"));
    r.session.close();
    let memory = kinetra_protocol::MemoryArchive::read_from(
        &mut std::fs::File::open(r.directory.join("memory.archive"))
            .expect("automatic failure experience"),
    )
    .expect("cold Memory");
    assert_eq!(memory.snapshot().records().len(), 1);
    assert_eq!(
        memory.snapshot().records()[0].evidence(),
        kinetra_core::MemoryEvidence::VerifiedFailure
    );
}
#[test]
fn automatic_export_refuses_existing_repository_and_corrupt_original_source() {
    use std::os::unix::fs::OpenOptionsExt;
    for corrupt in [false, true] {
        let mut r = export_recording(false);
        r.session.state();
        r.session.send("invoke 00000000000000000000000000000004 1");
        assert!(r.session.read().contains("\"verified\":true"));
        let path = r.directory.join(if corrupt {
            "step-0.pb"
        } else {
            "memory.archive"
        });
        let before = b"closed foreign bytes, never overwrite or trust";
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(&path)
            .expect("private fault fixture");
        file.write_all(before).expect("fault bytes");
        drop(file);
        r.session.send("stop");
        assert!(r.session.read().contains("\"stopped\":true"));
        r.session.close_with_status(false);
        assert_eq!(std::fs::read(path).expect("fault retained"), before);
        if corrupt {
            assert!(!r.directory.join("memory.archive").exists());
        }
    }
}
#[test]
fn automatic_export_requires_explicit_operator_robot_and_record_directory() {
    let output = Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
        .args(["--brain-sim-session", "--export-sim-experience"])
        .output()
        .expect("actual executable configuration rejection");
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
}

#[test]
fn automatic_export_keeps_actual_cancelled_child_separate_from_goal_success() {
    let mut r = export_recording(false);
    r.session.state();
    r.session.send("invoke 00000000000000000000000000000004 1");
    thread::sleep(Duration::from_millis(200));
    r.session.send("stop");
    assert!(r.session.read().contains("\"verified\":false"));
    r.session.close();
    let memory = kinetra_protocol::MemoryArchive::read_from(
        &mut std::fs::File::open(r.directory.join("memory.archive"))
            .expect("automatic cancellation experience"),
    )
    .expect("cold Memory");
    assert_eq!(memory.snapshot().records().len(), 1);
    assert_eq!(
        memory.snapshot().records()[0].evidence(),
        kinetra_core::MemoryEvidence::Cancelled
    );
}

struct SharedMemory(std::path::PathBuf);
impl SharedMemory {
    fn new() -> Self {
        use std::os::unix::fs::DirBuilderExt;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "kinetra-shared-memory-{}-{:?}-{nonce}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .expect("explicit private repository");
        Self(path.canonicalize().expect("canonical operator directory"))
    }
    fn snapshot(&self) -> kinetra_core::MemorySnapshot {
        kinetra_protocol::MemoryArchive::read_from(
            &mut std::fs::File::open(self.0.join("memory.archive")).expect("shared archive"),
        )
        .expect("cold valid shared Memory")
        .snapshot()
        .clone()
    }
}
impl Drop for SharedMemory {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!(
                "failed original shared repository retained: {}",
                self.0.display()
            );
        } else {
            std::fs::remove_dir_all(&self.0).expect("own repository after writers terminate");
        }
    }
}
fn recorded_into(repository: &SharedMemory) -> Recorded {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "kinetra-memory-shared-source-{}-{:?}-{nonce}",
        std::process::id(),
        std::thread::current().id()
    ));
    let mut session =
        Session::with_memory_repository(Some(&directory), false, true, true, Some(&repository.0));
    session.send("record");
    assert!(session.read().contains("recording_ready"));
    let mut r = Recorded { directory, session };
    r.session.state();
    r.session.send("invoke 00000000000000000000000000000004 1");
    assert!(r.session.read().contains("\"verified\":true"));
    r.session.send("stop");
    assert!(r.session.read().contains("\"stopped\":true"));
    r
}
#[test]
fn shared_memory_appends_two_actual_independent_tasks_without_replacing_original_records() {
    let repository = SharedMemory::new();
    let mut a = recorded_into(&repository);
    a.session.close();
    let first = repository.snapshot();
    assert_eq!(first.records().len(), 1);
    let mut b = recorded_into(&repository);
    b.session.close();
    let second = repository.snapshot();
    assert_eq!(second.records().len(), 2);
    assert!(second.generation() > first.generation());
    assert!(second.records().contains(&first.records()[0]));
    assert_ne!(
        second.records()[0].sources()[0].task(),
        second.records()[1].sources()[0].task()
    );
    for r in [&a, &b] {
        let bytes = std::fs::read(r.directory.join("step-0.pb")).expect("original source retained");
        let (_, digest) =
            kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::decode_with_digest(&bytes)
                .expect("complete independent World");
        assert!(
            second
                .records()
                .iter()
                .any(|record| record.sources()[0].digest() == digest)
        );
        assert!(!r.directory.join("memory.archive").exists());
    }
    println!(
        "world_memory_shared actual_workers=2 actual_world_children=2 distinct_tasks=true original_records_retained=true generation_advanced=true original_sources=true provider=none"
    );
}
#[test]
fn shared_memory_preserves_tombstones_across_actual_new_task_publication() {
    let repository = SharedMemory::new();
    let mut a = recorded_into(&repository);
    a.session.close();
    let first = repository.snapshot();
    let mut index = kinetra_runtime::MemoryIndex::from_snapshot(&first);
    let record = &first.records()[0];
    index
        .remove(record.id(), record.revision(), record.created_at())
        .expect("explicit trusted deletion");
    let deleted = index.snapshot().expect("tombstone snapshot");
    let mut store =
        kinetra_platform::process::MemoryArchiveStore::open(&repository.0, first.scope())
            .expect("single trusted writer");
    store
        .publish(first.generation(), &deleted)
        .expect("durable deletion");
    drop(store);
    let mut b = recorded_into(&repository);
    b.session.close();
    let final_snapshot = repository.snapshot();
    assert_eq!(final_snapshot.records().len(), 1);
    assert_eq!(final_snapshot.tombstones(), deleted.tombstones());
    assert_ne!(final_snapshot.records()[0].id(), record.id());
}
#[test]
fn shared_memory_corruption_and_foreign_scope_are_not_replaced_with_empty_data() {
    use std::os::unix::fs::OpenOptionsExt;
    for corrupt in [true, false] {
        let repository = SharedMemory::new();
        if corrupt {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(repository.0.join("memory.archive"))
                .expect("corrupt fixture");
            file.write_all(b"corrupt existing repository")
                .expect("fault bytes");
        } else {
            let scope = kinetra_core::MemoryScope::new(
                kinetra_core::PrincipalId::from_u128(3),
                kinetra_core::RobotId::new(78).expect("different robot"),
            )
            .expect("foreign scope");
            let initial = kinetra_core::MemorySnapshot::new(
                scope,
                kinetra_core::MemoryRevision::FIRST,
                &[],
                &[],
            )
            .expect("foreign valid empty store");
            drop(
                kinetra_platform::process::MemoryArchiveStore::create(&repository.0, &initial)
                    .expect("foreign repository"),
            );
        }
        let before = std::fs::read(repository.0.join("memory.archive")).expect("original bytes");
        let mut r = recorded_into(&repository);
        r.session.close_with_status(false);
        assert_eq!(
            std::fs::read(repository.0.join("memory.archive")).expect("preserved original"),
            before
        );
    }
}

#[test]
fn shared_memory_keeps_single_writer_lock_and_does_not_replace_active_writer() {
    let repository = SharedMemory::new();
    let scope = kinetra_core::MemoryScope::new(
        kinetra_core::PrincipalId::from_u128(3),
        kinetra_core::RobotId::new(77).expect("robot"),
    )
    .expect("operator scope");
    let initial =
        kinetra_core::MemorySnapshot::new(scope, kinetra_core::MemoryRevision::FIRST, &[], &[])
            .expect("explicit empty store");
    let store = kinetra_platform::process::MemoryArchiveStore::create(&repository.0, &initial)
        .expect("active original writer");
    let before = std::fs::read(repository.0.join("memory.archive")).expect("original archive");
    let mut r = recorded_into(&repository);
    r.session.close_with_status(false);
    assert_eq!(
        store.load().expect("original writer remains valid"),
        initial
    );
    assert_eq!(
        std::fs::read(repository.0.join("memory.archive")).expect("original bytes"),
        before
    );
    drop(store);
}
#[test]
fn shared_memory_arguments_refuse_relative_missing_export_and_overlong_configuration() {
    for args in [
        vec!["--memory-repository", "relative"],
        vec![
            "--memory-repository",
            "/tmp",
            "--context-robot",
            "0000000000000000000000000000004d",
        ],
        vec![
            "--context-robot",
            "0000000000000000000000000000004d",
            "--export-sim-experience",
            "--memory-repository",
            "/tmp",
            "--evidence-directory",
            "/tmp",
            "--scene-change-once",
            "unexpected",
        ],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
            .arg("--brain-sim-session")
            .args(args)
            .output()
            .expect("actual configuration rejection");
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
    }
}

fn warehouse_path(
    repository: &SharedMemory,
    source: &kinetra_core::MemorySourceReference,
    suffix: &str,
) -> std::path::PathBuf {
    let mut digest = String::with_capacity(64);
    for byte in source.digest() {
        use std::fmt::Write as _;
        write!(&mut digest, "{byte:02x}").expect("finite fixture filename");
    }
    repository.0.join(format!("source-{digest}.{suffix}.pb"))
}
#[test]
fn original_source_registration_survives_removed_evidence_and_replays_independent_metadata() {
    let repository = SharedMemory::new();
    let mut a = recorded_into(&repository);
    a.session.close();
    let snapshot = repository.snapshot();
    let record = &snapshot.records()[0];
    let source = &record.sources()[0];
    let evidence_directory = a.directory.clone();
    drop(a);
    assert!(!evidence_directory.exists());
    let world = std::fs::read(warehouse_path(&repository, source, "world"))
        .expect("independent saved source");
    let origin = kinetra_protocol::TaskOriginArchive::read_from(
        &mut std::fs::File::open(warehouse_path(&repository, source, "origin"))
            .expect("independent original root"),
    )
    .expect("complete original origin");
    let association = kinetra_protocol::MemoryArchive::read_from(
        &mut std::fs::File::open(warehouse_path(&repository, source, "binding"))
            .expect("trusted source association"),
    )
    .expect("strict binding metadata");
    let binding_record = &association.snapshot().records()[0];
    assert_eq!(binding_record.sources(), record.sources());
    assert_eq!(binding_record.conditions(), record.conditions());
    assert_eq!(
        binding_record.evidence(),
        kinetra_core::MemoryEvidence::UnknownRecording
    );
    assert!(!binding_record.body().contains(record.body()));
    assert_eq!(origin.declaration().identity(), source.task());
    let verifier = kinetra_runtime::MotionVerifier::new(
        kinetra_runtime::MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01)
            .expect("fixed commissioned Sim tolerances"),
    );
    let binding = kinetra_agent::MemoryEpisodeBinding::new(
        *source,
        origin.runtime_id(),
        origin.generation(),
        binding_record
            .conditions()
            .expect("original Sim commissioning"),
        origin.home().state().device_id(),
        verifier,
    )
    .expect("independent original binding");
    let profile = kinetra_runtime::WorldMotionProfile::new(
        origin.home().state().pose().frame(),
        kinetra_core::WorldEntityConfidence::new(0.9)
            .expect("fixed independently commissioned Sim confidence"),
    );
    let reader = kinetra_agent::AgentMemoryWorldEpisodeReader::new(
        kinetra_agent::MemoryWorldEpisodeBinding::new(binding, profile)
            .expect("independent profile"),
    );
    let facts = reader
        .decode::<4096, 256, 1>(&world)
        .expect("original World and physical replay");
    assert_eq!(
        facts.evidence(),
        kinetra_core::MemoryEvidence::VerifiedSuccess
    );
    assert_eq!(
        kinetra_core::MemorySource::inspect(&facts, source, record),
        kinetra_core::MemorySourceStatus::Verified
    );
    let historical = kinetra_core::MemorySource::world_selection(&facts, source, record)
        .expect("independently replayed structured original World selection");
    let source_archive = kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::decode(&world)
        .expect("independent complete original archive");
    let original_selection = source_archive
        .execution()
        .events()
        .iter()
        .find_map(|event| {
            if let kinetra_core::ExecutionEventPayload::WorldIntentProposed { proposal, .. } =
                event.payload()
            {
                Some(proposal.intent().selection())
            } else {
                None
            }
        })
        .expect("original recorded World intent");
    assert_eq!(historical, original_selection);
    println!(
        "world_memory_source_registration actual_worker=true original_evidence_removed=true source_cold_reopened=true independent_binding=true original_world_replay=true no_copied_memory_prose=true provider=none"
    );
}
#[test]
fn source_registration_collision_never_overwrites_or_updates_original_memory() {
    use std::os::unix::fs::OpenOptionsExt;
    let repository = SharedMemory::new();
    let mut a = recorded_into(&repository);
    a.session.close();
    let original =
        std::fs::read(repository.0.join("memory.archive")).expect("original shared publication");
    let mut b = recorded_into(&repository);
    let bytes = std::fs::read(b.directory.join("step-0.pb")).expect("new original source");
    let (_, digest) =
        kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::decode_with_digest(&bytes)
            .expect("new source");
    let old_reference = repository.snapshot().records()[0].sources()[0];
    let fake = kinetra_core::MemorySourceReference::new(
        old_reference.scope(),
        old_reference.task(),
        old_reference.kind(),
        digest,
        old_reference.version(),
        old_reference.recorded_at(),
    )
    .expect("filename-only fixture reference");
    let path = warehouse_path(&repository, &fake, "world");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .expect("actual registration collision");
    file.write_all(b"foreign immutable source bytes")
        .expect("collision bytes");
    drop(file);
    b.session.close_with_status(false);
    assert_eq!(
        std::fs::read(repository.0.join("memory.archive")).expect("old memory remains"),
        original
    );
    assert_eq!(
        std::fs::read(path).expect("foreign file untouched"),
        b"foreign immutable source bytes"
    );
}

#[test]
fn source_registration_rejects_unsafe_links_and_permissions_without_committing_new_memory() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let repository = SharedMemory::new();
    let mut a = recorded_into(&repository);
    a.session.close();
    let old =
        std::fs::read(repository.0.join("memory.archive")).expect("original published archive");
    for link in [true, false] {
        let mut b = recorded_into(&repository);
        let original = b.directory.join("step-0.pb");
        let bytes = std::fs::read(&original).expect("actual source");
        let (_, digest) =
            kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::decode_with_digest(&bytes)
                .expect("complete World");
        let record = repository.snapshot().records()[0].clone();
        let reference = record.sources()[0];
        let filename = kinetra_core::MemorySourceReference::new(
            reference.scope(),
            reference.task(),
            reference.kind(),
            digest,
            reference.version(),
            reference.recorded_at(),
        )
        .expect("filename fixture only");
        let path = warehouse_path(&repository, &filename, "world");
        if link {
            symlink(&original, &path).expect("actual unsafe link");
        } else {
            std::fs::write(&path, &bytes).expect("same original bytes");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644))
                .expect("unsafe permissions");
        }
        b.session.close_with_status(false);
        assert_eq!(
            std::fs::read(repository.0.join("memory.archive")).expect("unchanged Memory"),
            old
        );
    }
}
#[test]
fn finite_source_directory_capacity_refuses_publication_without_replacing_original_archive() {
    let repository = SharedMemory::new();
    let mut a = recorded_into(&repository);
    a.session.close();
    let old = std::fs::read(repository.0.join("memory.archive")).expect("original archive");
    for index in 0..kinetra_platform::process::MEMORY_IO_SOURCE_SLOTS * 3 + 2 {
        std::fs::File::create(repository.0.join(format!("capacity-fixture-{index}")))
            .expect("actual finite directory pressure");
    }
    let mut b = recorded_into(&repository);
    b.session.close_with_status(false);
    assert_eq!(
        std::fs::read(repository.0.join("memory.archive")).expect("unchanged Memory"),
        old
    );
}

#[path = "fixtures/brain_memory_query.rs"]
mod memory_query_cases;
