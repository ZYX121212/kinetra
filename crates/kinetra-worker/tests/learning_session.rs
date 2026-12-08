//! Offline process qualification; these fixtures do not claim model or web evidence.
use kinetra_protocol::{
    DanceCandidateInput, DanceCueInput, FetchedLearningReference, LearningSimCommand,
    encode_learning_sim_command, learning_content_digest,
};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};
struct Session {
    child: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
    original: Value,
}
impl Session {
    fn new() -> Self {
        Self::with_memory(None)
    }
    fn with_memory(repository: Option<&std::path::Path>) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_kinetra-worker"));
        command.arg("--learning-sim-session");
        if let Some(path) = repository {
            command
                .arg("--memory-repository")
                .arg(path)
                .args(["--context-robot", "0000000000000000000000000000004d"]);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("spawn");
        let input = child.stdin.take().expect("stdin");
        let mut output = BufReader::new(child.stdout.take().expect("stdout"));
        let mut line = String::new();
        output.read_line(&mut line).expect("hello");
        Self {
            child,
            input: Some(input),
            output,
            original: serde_json::from_str(&line).expect("session"),
        }
    }
    fn call(&mut self, command: LearningSimCommand) -> Value {
        let text = encode_learning_sim_command(command).expect("encode");
        let input = self.input.as_mut().expect("input");
        writeln!(input, "{text}").expect("write");
        input.flush().expect("flush");
        let mut line = String::new();
        self.output.read_line(&mut line).expect("response");
        serde_json::from_str(&line).expect("json")
    }
    fn prepare(&mut self) -> DanceCandidateInput {
        let content = "Offline test: alternate gentle left and right movement; finish home.";
        let document = FetchedLearningReference {
            source_url: "https://example.org/offline-fixture".into(),
            content: content.into(),
            fetched_at_unix_millis: 1,
            truncated: false,
            digest: learning_content_digest(content),
        };
        let digest = document.digest.clone();
        assert_eq!(
            self.call(LearningSimCommand::Reference { document })["reference_retained"],
            true
        );
        candidate(digest)
    }
    fn prepare_candidate_after_reference(&self) -> DanceCandidateInput {
        let directory = self.original["evidence_directory"]
            .as_str()
            .expect("original evidence directory");
        let reference: FetchedLearningReference = serde_json::from_slice(
            &fs::read(std::path::Path::new(directory).join("reference.json"))
                .expect("retained original reference"),
        )
        .expect("original reference DTO");
        candidate(reference.digest)
    }
}
fn candidate(digest: String) -> DanceCandidateInput {
    DanceCandidateInput {
        reference_id: digest,
        cues: vec![
            DanceCueInput {
                x_mm: 100,
                y_mm: 0,
                heading_milliradians: 200,
                arrive_ms: 2000,
                hold_ms: 200,
            },
            DanceCueInput {
                x_mm: -100,
                y_mm: 0,
                heading_milliradians: -200,
                arrive_ms: 5000,
                hold_ms: 200,
            },
            DanceCueInput {
                x_mm: 0,
                y_mm: 0,
                heading_milliradians: 0,
                arrive_ms: 7800,
                hold_ms: 200,
            },
        ],
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        drop(self.input.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(path) = self.original["evidence_directory"].as_str() {
            if std::thread::panicking() {
                eprintln!("learning_session_failure_evidence={path}");
                return;
            }
            let _ = fs::remove_dir_all(path);
        }
    }
}
#[test]
fn formal_completion_requires_same_revision_trial_and_durable_distinct_episodes() {
    let mut session = Session::new();
    let candidate = session.prepare();
    let accepted = session.call(LearningSimCommand::Candidate {
        proposal: candidate,
    });
    let revision = accepted["candidate_revision"].as_u64().expect("revision");
    assert_eq!(
        session.call(LearningSimCommand::Execute { revision })["proposal_rejected"],
        true
    );
    let trial = session.call(LearningSimCommand::Trial { revision });
    assert_eq!(trial["trial_passed"], true);
    assert_eq!(trial["task_completed"], false);
    assert_eq!(
        session.call(LearningSimCommand::Execute {
            revision: revision + 1
        })["proposal_rejected"],
        true
    );
    let formal = session.call(LearningSimCommand::Execute { revision });
    assert_eq!(formal["task_completed"], true);
    assert_eq!(formal["stationary"], true);
    assert_ne!(trial["device_id"], formal["device_id"]);
    assert_eq!(formal["device_id"], session.original["session_id"]);
    assert_eq!(formal["durable_episodes_replayed"], 3);
    assert_eq!(formal["status"]["motions"], 6);
    for field in ["execution_ids", "episode_ids"] {
        for id in formal[field].as_array().expect("ids") {
            assert!(!trial[field].as_array().expect("ids").contains(id));
        }
    }
    let path = session.original["evidence_directory"]
        .as_str()
        .expect("path");
    let saved: Value = serde_json::from_slice(
        &fs::read(format!("{path}/formal-{revision}-result.json")).expect("saved"),
    )
    .expect("json");
    assert_eq!(saved["task_completed"], true);
    assert_eq!(saved["reference_id"], formal["reference_id"]);
    drop(session.input.take());
    assert!(session.child.wait().expect("exit").success());
}
#[test]
fn invalid_and_failed_candidates_burn_original_budget_then_revise_without_reset() {
    let mut session = Session::new();
    let candidate = session.prepare();
    let mut outside = candidate.clone();
    outside.cues[0].x_mm = 400;
    let rejected = session.call(LearningSimCommand::Candidate { proposal: outside });
    assert_eq!(rejected["proposal_rejected"], true);
    assert_eq!(rejected["status"]["candidates"], 1);
    assert_eq!(rejected["status"]["motions"], 0);
    let mut rushed = candidate.clone();
    rushed.cues[0].arrive_ms = 900;
    let accepted = session.call(LearningSimCommand::Candidate { proposal: rushed });
    let revision = accepted["candidate_revision"]
        .as_u64()
        .expect("accepted rushed candidate");
    let failed = session.call(LearningSimCommand::Trial { revision });
    assert_eq!(failed["trial_passed"], false);
    assert_eq!(failed["status"]["phase"], "Candidate");
    assert_eq!(failed["status"]["trials"], 1);
    let accepted = session.call(LearningSimCommand::Candidate {
        proposal: candidate,
    });
    let revision = accepted["candidate_revision"].as_u64().expect("revision");
    let trial = session.call(LearningSimCommand::Trial { revision });
    assert_eq!(trial["trial_passed"], true);
    let result = session.call(LearningSimCommand::Execute { revision });
    assert_eq!(result["task_completed"], true);
    assert_eq!(result["status"]["candidates"], 3);
    assert_eq!(result["status"]["trials"], 2);
    assert_eq!(result["status"]["motions"], 7);
    assert_eq!(result["reference_id"], trial["reference_id"]);
}
#[test]
fn cancellation_is_independent_of_exhausted_model_quota() {
    let mut session = Session::new();
    for _ in 0..24 {
        assert_eq!(session.call(LearningSimCommand::Model)["reserved"], "model");
    }
    assert_eq!(
        session.call(LearningSimCommand::Model)["proposal_rejected"],
        true
    );
    let stopped = session.call(LearningSimCommand::Stop);
    assert_eq!(
        stopped,
        json!({"stopped":true,"stationary":true,"task_completed":false})
    );
}
#[test]
fn parent_eof_closes_without_completion_or_motion() {
    let mut session = Session::new();
    let _ = session.prepare();
    drop(session.input.take());
    assert!(session.child.wait().expect("exit").success());
    let path = session.original["evidence_directory"]
        .as_str()
        .expect("path");
    assert_eq!(fs::read_dir(path).expect("directory").count(), 2);
}

#[test]
fn post_motion_archive_failure_is_truthful_terminal_and_never_retryable() {
    let mut session = Session::new();
    let candidate = session.prepare();
    let accepted = session.call(LearningSimCommand::Candidate {
        proposal: candidate,
    });
    let revision = accepted["candidate_revision"].as_u64().expect("revision");
    assert_eq!(
        session.call(LearningSimCommand::Trial { revision })["trial_passed"],
        true
    );
    let path = session.original["evidence_directory"]
        .as_str()
        .expect("path")
        .to_owned();
    fs::write(
        format!("{path}/formal-{revision}-cue-0.pb"),
        b"controlled archive conflict, never valid evidence",
    )
    .expect("fault fixture");
    let result = session.call(LearningSimCommand::Execute { revision });
    assert_eq!(result["task_completed"], false);
    assert_eq!(result["motion_executed"], true);
    assert_eq!(result["stationary"], true);
    assert_eq!(result["evidence_or_goal_failed"], true);
    assert_eq!(result["retry_allowed"], false);
    assert_eq!(result["status"]["phase"], "Stopped");
    assert_eq!(result["status"]["motions"], 6);
    assert!(result.get("executed").is_none());
    assert!(
        !std::path::Path::new(&path)
            .join(format!("formal-{revision}-result.json"))
            .exists()
    );
    drop(session.input.take());
    assert!(session.child.wait().expect("closed task").success());
}

#[test]
fn failed_trial_archives_original_terminal_episode_before_retry_and_preserves_formal_owner() {
    let mut session = Session::new();
    let mut proposal = session.prepare();
    proposal.cues[0].arrive_ms = 900;
    let accepted = session.call(LearningSimCommand::Candidate { proposal });
    let revision = accepted["candidate_revision"].as_u64().expect("revision");
    let failure = session.call(LearningSimCommand::Trial { revision });
    assert_eq!(failure["trial_passed"], false);
    assert_eq!(failure["task_completed"], false);
    assert_eq!(failure["retry_allowed"], true);
    assert_eq!(failure["status"]["motions"], 1);
    let evidence = &failure["failed_evidence"];
    assert_eq!(evidence["failed_attempt_recorded"], true);
    assert_eq!(evidence["budget_limits"], json!([32, 2, 24, 48, 3, 4, 3]));
    assert_eq!(evidence["budget_used"], json!([1, 0, 0, 0, 0, 1, 1]));
    assert_eq!(evidence["failure_evidence_version"], 1);
    assert_eq!(evidence["durable_failed_episodes_replayed"], 1);
    assert_eq!(evidence["stationary"], true);
    assert_eq!(evidence["partial_hold_samples_recorded"], false);
    assert_ne!(evidence["device_id"], session.original["session_id"]);
    assert_eq!(evidence["formal_device_id"], session.original["session_id"]);
    assert_eq!(evidence["candidate_revision"], revision);
    assert!(
        failure["status"]["simulation_time_nanos"]
            .as_u64()
            .expect("owner time")
            >= evidence["observed_at_nanos"]
                .as_u64()
                .expect("actual trial stop")
    );
    let directory = std::path::PathBuf::from(
        session.original["evidence_directory"]
            .as_str()
            .expect("directory"),
    );
    let result_path = directory.join(format!("trial-{revision}-failure.json"));
    let original = fs::read(&result_path).expect("durable failure summary");
    assert_eq!(
        serde_json::from_slice::<Value>(&original).expect("JSON"),
        *evidence
    );
    let episode = &evidence["episodes"][0];
    assert_eq!(episode["phase"], "Terminal");
    let path = directory.join(episode["file"].as_str().expect("file"));
    let bytes = fs::read(&path).expect("original episode");
    let archive = kinetra_protocol::EpisodeArchive::<4096, 1>::decode(&bytes)
        .expect("closed failure archive");
    let execution = kinetra_core::ExecutionId::from_u128(
        u128::from_str_radix(episode["execution_id"].as_str().expect("execution"), 16).expect("id"),
    );
    let replay = kinetra_runtime::CausalReplay::replay(execution, archive.events().iter(), None)
        .expect("independent original replay");
    assert_eq!(replay.phase(), kinetra_runtime::ReplayPhase::Terminal);
    assert_eq!(
        archive.events().len() as u64,
        episode["event_count"].as_u64().expect("count")
    );
    let proposal = session.prepare_candidate_after_reference();
    let next = session.call(LearningSimCommand::Candidate { proposal });
    let next_revision = next["candidate_revision"].as_u64().expect("next");
    let trial = session.call(LearningSimCommand::Trial {
        revision: next_revision,
    });
    assert_eq!(trial["trial_passed"], true);
    let completed = session.call(LearningSimCommand::Execute {
        revision: next_revision,
    });
    assert_eq!(completed["task_completed"], true);
    assert_eq!(completed["status"]["trials"], 2);
    assert_eq!(completed["status"]["motions"], 7);
    assert_eq!(fs::read(&path).expect("failed history retained"), bytes);
    assert_eq!(
        fs::read(&result_path).expect("failure not overwritten by later success"),
        original
    );
    retain_failed_learning(&directory, &failure, &completed);
    println!(
        "learning_failed_archive actual_worker=true complete_original_episode=true terminal_replay=true actual_stationary=true trial_formal_isolation=true actual_stop_clock_preserved=true original_budget=true subsequent_success_not_overwrite=true model=none search=none"
    );
}
#[test]
fn failed_trial_archive_collision_closes_task_without_retry_or_false_success() {
    let mut session = Session::new();
    let mut proposal = session.prepare();
    proposal.cues[0].arrive_ms = 900;
    let accepted = session.call(LearningSimCommand::Candidate { proposal });
    let revision = accepted["candidate_revision"].as_u64().expect("revision");
    let directory = std::path::PathBuf::from(
        session.original["evidence_directory"]
            .as_str()
            .expect("directory"),
    );
    let path = directory.join(format!("trial-{revision}-failed-cue-0.pb"));
    fs::write(&path, b"synthetic original archive collision")
        .expect("exclusive collision stimulus");
    let failure = session.call(LearningSimCommand::Trial { revision });
    assert_eq!(failure["task_completed"], false);
    assert_eq!(failure["trial_passed"], false);
    assert_eq!(failure["failure_recording_unavailable"], true);
    assert_eq!(failure["retry_allowed"], false);
    assert_eq!(failure["must_submit_new_candidate"], false);
    assert_eq!(failure["status"]["phase"], "Stopped");
    assert_eq!(failure["status"]["motions"], 1);
    assert_eq!(failure["status"]["trials"], 1);
    assert_eq!(
        fs::read(path).expect("not overwritten"),
        b"synthetic original archive collision"
    );
    assert!(
        !directory
            .join(format!("trial-{revision}-failure.json"))
            .exists()
    );
    drop(session.input.take());
    assert!(session.child.wait().expect("reaped").success());
    println!(
        "learning_failed_archive_fault actual_worker=true archive_collision=refused motion_attempt_retained=true retry_allowed=false original_bytes_preserved=true no_success_summary=true stopped=true model=none search=none"
    );
}
fn retain_failed_learning(directory: &std::path::Path, failure: &Value, completed: &Value) {
    let Some(target) = std::env::var_os("KINETRA_FAILED_LEARNING_EVIDENCE") else {
        return;
    };
    let target = std::path::PathBuf::from(target);
    fs::create_dir(&target).expect("exclusive evidence");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).expect("private");
    }
    for entry in fs::read_dir(directory).expect("original files") {
        let entry = entry.expect("entry");
        assert!(entry.file_type().expect("type").is_file());
        fs::copy(entry.path(), target.join(entry.file_name())).expect("original bytes");
    }
    for (name, value) in [
        ("failed-feedback.json", failure),
        ("completed-feedback.json", completed),
    ] {
        let path = target.join(name);
        fs::write(&path, serde_json::to_vec(value).expect("JSON")).expect("original feedback");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o600)).expect("private");
        }
    }
}

#[path = "fixtures/learning_continuation.rs"]
mod continuation;

#[path = "fixtures/learning_memory.rs"]
mod memory;

#[path = "fixtures/learning_context.rs"]
mod context;
