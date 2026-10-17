//! Actual process budget exhaustion and final-slot success; no model/provider claim.
use super::*;
use std::os::unix::fs::PermissionsExt;
#[test]
fn actual_body_profile_is_original_source_linked_and_complete_reply_is_durable() {
    let mut session = Session::new();
    let directory = std::path::PathBuf::from(
        session.original["evidence_directory"]
            .as_str()
            .expect("source"),
    );
    let input = session.input.as_mut().expect("stdin");
    writeln!(
        input,
        "{}",
        encode_learning_sim_command(LearningSimCommand::Body).expect("frame")
    )
    .expect("write");
    input.flush().expect("flush");
    let mut raw = String::new();
    session.output.read_line(&mut raw).expect("actual frame");
    let body: Value = serde_json::from_str(&raw).expect("reply");
    assert_eq!(
        fs::read(directory.join("body-read-1-wire.json")).expect("durable wire"),
        raw.as_bytes()
    );
    let origin: Value =
        serde_json::from_slice(&fs::read(directory.join("original-task.json")).expect("origin"))
            .expect("origin object");
    assert_eq!(body["execution_profile"], origin["execution_profile"]);
    assert_eq!(body["execution_profile"]["position_gain_per_second"], 4.0);
    assert_eq!(body["execution_profile"]["position_tolerance_mm"], 5);
    assert_eq!(
        body["profile_source"]["task_id"],
        session.original["task_id"]
    );
    assert_eq!(
        body["profile_source"]["session_id"],
        session.original["session_id"]
    );
    assert_eq!(
        body["profile_source"]["clock_id"],
        session.original["clock_id"]
    );
    assert_eq!(
        body["profile_source"]["prepared_at_nanos"],
        body["status"]["simulation_time_nanos"]
    );
    assert_eq!(body["profile_source"]["delivery_freshness_verified"], false);
    assert_eq!(body["status"]["queries"], 1);
    let second = session.call(LearningSimCommand::Body);
    assert_eq!(second["status"]["queries"], 2);
    assert_eq!(
        second["profile_source"]["sha256"],
        body["profile_source"]["sha256"]
    );
    assert_eq!(second["status"]["motions"], 0);
    if let Some(path) = std::env::var_os("KINETRA_LEARNING_EXECUTION_PROFILE_EVIDENCE") {
        let path = std::path::PathBuf::from(path);
        fs::create_dir(&path).expect("new evidence");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).expect("private");
        for entry in fs::read_dir(&directory).expect("sources") {
            let entry = entry.expect("entry");
            fs::copy(entry.path(), path.join(entry.file_name())).expect("source bytes");
        }
        fs::write(
            path.join("bootstrap.json"),
            serde_json::to_vec(&session.original).expect("bootstrap"),
        )
        .expect("retained");
        fs::write(path.join("received-body.json"), raw).expect("actual original frame");
        for entry in fs::read_dir(&path).expect("private evidence") {
            fs::set_permissions(
                entry.expect("entry").path(),
                fs::Permissions::from_mode(0o600),
            )
            .expect("private file");
        }
    }
    assert_eq!(session.call(LearningSimCommand::Stop)["stopped"], true);
    println!(
        "learning_execution_context actual_worker=true original_task_profile=true exact_received_wire=true original_query_charges=2 immutable_source_digest=true no_current_observation_claim=true provider=none motions=0"
    );
}
#[test]
fn body_profile_source_change_and_wire_collision_fail_closed_without_unrecorded_delivery() {
    for changed_source in [false, true] {
        let mut session = Session::new();
        let directory = std::path::PathBuf::from(
            session.original["evidence_directory"]
                .as_str()
                .expect("source"),
        );
        if changed_source {
            let path = directory.join("original-task.json");
            let mut value: Value =
                serde_json::from_slice(&fs::read(&path).expect("original")).expect("object");
            value["execution_profile"]["position_gain_per_second"] = json!(99);
            fs::write(path, serde_json::to_vec(&value).expect("changed")).expect("fault");
        } else {
            fs::write(
                directory.join("body-read-1-wire.json"),
                b"original collision sentinel",
            )
            .expect("collision");
        }
        let input = session.input.as_mut().expect("stdin");
        writeln!(
            input,
            "{}",
            encode_learning_sim_command(LearningSimCommand::Body).expect("frame")
        )
        .expect("write");
        input.flush().expect("flush");
        let mut line = String::new();
        assert_eq!(session.output.read_line(&mut line).expect("EOF"), 0);
        assert!(!session.child.wait().expect("terminal").success());
        let admitted: Value = serde_json::from_slice(
            &fs::read(directory.join("body-read-1-admitted.json")).expect("original charge"),
        )
        .expect("admission");
        assert_eq!(admitted["status"]["queries"], 1);
        assert_eq!(admitted["status"]["motions"], 0);
        assert_eq!(admitted["result_delivered"], false);
        if changed_source {
            assert!(!directory.join("body-read-1-wire.json").exists());
        } else {
            assert_eq!(
                fs::read(directory.join("body-read-1-wire.json")).expect("preserved"),
                b"original collision sentinel"
            );
        }
    }
    println!(
        "learning_execution_context_fault actual_worker=true changed_original_source=refused wire_collision=refused original_charge=1 no_unrecorded_reply=true provider=none motions=0"
    );
}
#[test]
fn rejected_timing_reports_current_body_bounds_and_hold_occupancy_without_refund_or_motion() {
    let mut session = Session::new();
    let mut proposal = session.prepare();
    proposal.cues[1].arrive_ms = 3000;
    proposal.cues[1].heading_milliradians = -500;
    let rejected = session.call(LearningSimCommand::Candidate {
        proposal: proposal.clone(),
    });
    assert_eq!(rejected["proposal_rejected"], true);
    assert!(
        rejected["reason"]
            .as_str()
            .expect("reason")
            .contains("ImpossibleTiming(1)")
    );
    let guidance = &rejected["candidate_timing"];
    assert_eq!(guidance["body_version"], 1);
    assert_eq!(guidance["execution_authority"], false);
    assert_eq!(guidance["trial_required"], true);
    assert_eq!(guidance["segments"][1]["previous_release_ms"], 2200);
    assert_eq!(guidance["segments"][1]["available_transit_ms"], 800);
    assert_eq!(guidance["segments"][1]["minimum_linear_ms"], 800.0);
    assert_eq!(guidance["segments"][1]["minimum_angular_ms"], 2800.0);
    assert_eq!(guidance["segments"][1]["necessary_transit_ms"], 2800.0);
    proposal.cues[1].arrive_ms = 2200;
    let overlap = session.call(LearningSimCommand::Candidate { proposal });
    assert!(
        overlap["reason"]
            .as_str()
            .expect("reason")
            .contains("InvalidTiming")
    );
    assert_eq!(
        overlap["candidate_timing"]["segments"][1]["available_transit_ms"],
        0
    );
    assert_eq!(
        overlap["candidate_timing"]["segments"][1]["strictly_after_previous_release"],
        false
    );
    assert_eq!(overlap["status"]["candidates"], 2);
    assert_eq!(overlap["status"]["model_calls"], 0);
    assert_eq!(overlap["status"]["trials"], 0);
    assert_eq!(overlap["status"]["motions"], 0);
    assert_eq!(session.call(LearningSimCommand::Stop)["stopped"], true);
    println!(
        "learning_timing_guidance actual_worker=true current_body_bounds=true hold_occupancy=true angular_shortfall=true overlap_refused=true candidate_charges=2 model_calls=0 motions=0 provider=none"
    );
}
#[test]
fn exhausted_rejected_candidates_close_without_motion_or_another_model_request() {
    let mut session = Session::new();
    let mut proposal = session.prepare();
    proposal.cues[0].x_mm = 400;
    for count in 1..=4 {
        let rejected = session.call(LearningSimCommand::Candidate {
            proposal: proposal.clone(),
        });
        assert_eq!(rejected["proposal_rejected"], true);
        assert_eq!(rejected["status"]["candidates"], count);
        assert_eq!(rejected["status"]["motions"], 0);
        assert_eq!(rejected["status"]["model_calls"], 0);
        assert_eq!(
            rejected["status"]["phase"],
            if count == 4 { "Stopped" } else { "Candidate" }
        );
        if count == 4 {
            assert_eq!(rejected["retry_allowed"], false);
            assert_eq!(
                rejected["status"]["continuation_blocked_by"],
                "candidate_budget"
            );
        }
    }
    let mut eof = String::new();
    assert_eq!(session.output.read_line(&mut eof).expect("closed pipe"), 0);
    assert!(session.child.wait().expect("reaped").success());
    println!(
        "learning_continuation_rejected actual_worker=true candidates=4 model_calls=0 motions=0 stopped=true no_next_request=true provider=none"
    );
}
#[test]
fn final_candidate_trial_failure_is_durable_but_never_retryable() {
    let mut session = Session::new();
    let mut proposal = session.prepare();
    for _ in 0..3 {
        assert_eq!(
            session.call(LearningSimCommand::RejectedCandidate)["candidate_accepted"],
            false
        );
    }
    proposal.cues[0].arrive_ms = 900;
    let accepted = session.call(LearningSimCommand::Candidate { proposal });
    assert_eq!(accepted["status"]["phase"], "Trial");
    assert_eq!(accepted["status"]["candidates"], 4);
    let revision = accepted["candidate_revision"].as_u64().expect("revision");
    let failed = session.call(LearningSimCommand::Trial { revision });
    assert_eq!(failed["task_completed"], false);
    assert_eq!(failed["retry_allowed"], false);
    assert_eq!(failed["must_submit_new_candidate"], false);
    assert_eq!(failed["status"]["phase"], "Stopped");
    assert_eq!(
        failed["status"]["continuation_blocked_by"],
        "candidate_budget"
    );
    assert_eq!(failed["status"]["motions"], 1);
    assert_eq!(failed["status"]["trials"], 1);
    assert_eq!(
        failed["failed_evidence"]["budget_used"],
        json!([1, 0, 0, 0, 0, 4, 1])
    );
    assert_eq!(failed["failed_evidence"]["stationary"], true);
    let directory = std::path::PathBuf::from(
        session.original["evidence_directory"]
            .as_str()
            .expect("path"),
    );
    assert!(
        directory
            .join(format!("trial-{revision}-failed-cue-0.pb"))
            .exists()
    );
    if let Some(target) = std::env::var_os("KINETRA_LEARNING_CONTINUATION_EVIDENCE") {
        let target = std::path::PathBuf::from(target);
        fs::create_dir(&target).expect("new evidence");
        fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).expect("private directory");
        for entry in fs::read_dir(&directory).expect("originals") {
            let entry = entry.expect("entry");
            fs::copy(entry.path(), target.join(entry.file_name())).expect("original bytes");
        }
        fs::write(
            target.join("normalized-failed-feedback.json"),
            serde_json::to_vec(&failed).expect("feedback"),
        )
        .expect("retained");
        fs::set_permissions(
            target.join("normalized-failed-feedback.json"),
            fs::Permissions::from_mode(0o600),
        )
        .expect("private feedback");
    }
    let mut eof = String::new();
    assert_eq!(session.output.read_line(&mut eof).expect("closed pipe"), 0);
    assert!(session.child.wait().expect("reaped").success());
    println!(
        "learning_continuation_failed actual_worker=true last_candidate=true original_failure_archived=true actual_stop=true retry_allowed=false no_next_request=true model_calls=0 provider=none"
    );
}
#[test]
fn last_candidate_and_last_trial_still_allow_formal_execution_of_the_passed_revision() {
    let mut session = Session::new();
    let proposal = session.prepare();
    session.call(LearningSimCommand::RejectedCandidate);
    for _ in 0..2 {
        let mut rushed = proposal.clone();
        rushed.cues[0].arrive_ms = 900;
        let accepted = session.call(LearningSimCommand::Candidate { proposal: rushed });
        let revision = accepted["candidate_revision"].as_u64().expect("revision");
        let failed = session.call(LearningSimCommand::Trial { revision });
        assert_eq!(failed["retry_allowed"], true);
    }
    let accepted = session.call(LearningSimCommand::Candidate { proposal });
    let revision = accepted["candidate_revision"].as_u64().expect("revision");
    assert_eq!(accepted["status"]["candidates"], 4);
    assert_eq!(accepted["status"]["phase"], "Trial");
    let trial = session.call(LearningSimCommand::Trial { revision });
    assert_eq!(trial["trial_passed"], true);
    assert_eq!(trial["status"]["trials"], 3);
    assert_eq!(trial["status"]["phase"], "Execute");
    let formal = session.call(LearningSimCommand::Execute { revision });
    assert_eq!(formal["task_completed"], true);
    assert_eq!(formal["stationary"], true);
    assert_eq!(formal["status"]["motions"], 8);
    assert_ne!(formal["device_id"], trial["device_id"]);
    assert_eq!(formal["status"]["phase"], "Completed");
    assert!(session.child.wait().expect("reaped").success());
    println!(
        "learning_continuation_final_slots actual_worker=true candidates=4 trials=3 motions=8 same_revision=true independent_formal=true original_goal=true no_budget_extension=true provider=none"
    );
}

#[test]
fn current_model_reservation_is_not_confused_with_future_required_calls() {
    for used in [22, 23] {
        let mut session = Session::new();
        let proposal = session.prepare();
        for _ in 0..used {
            assert_eq!(session.call(LearningSimCommand::Model)["reserved"], "model");
        }
        let accepted = session.call(LearningSimCommand::Candidate { proposal });
        assert_eq!(accepted["candidate_accepted"], true);
        assert_eq!(accepted["status"]["model_calls"], used);
        let revision = accepted["candidate_revision"].as_u64().expect("revision");
        if used == 23 {
            assert_eq!(accepted["status"]["phase"], "Stopped");
            assert_eq!(
                accepted["status"]["continuation_blocked_by"],
                "model_budget"
            );
            assert_eq!(accepted["status"]["motions"], 0);
        } else {
            assert_eq!(accepted["status"]["phase"], "Trial");
            assert_eq!(session.call(LearningSimCommand::Model)["reserved"], "model");
            let trial = session.call(LearningSimCommand::Trial { revision });
            assert_eq!(trial["trial_passed"], true);
            assert_eq!(trial["status"]["phase"], "Execute");
            assert_eq!(session.call(LearningSimCommand::Model)["reserved"], "model");
            let formal = session.call(LearningSimCommand::Execute { revision });
            assert_eq!(formal["task_completed"], true);
            assert_eq!(formal["status"]["model_calls"], 24);
            assert_eq!(formal["status"]["motions"], 6);
        }
        let mut eof = String::new();
        assert_eq!(session.output.read_line(&mut eof).expect("closed pipe"), 0);
        assert!(session.child.wait().expect("reaped").success());
    }
    println!(
        "learning_continuation_model actual_worker=true current_reservation_retained=true insufficient_future=stopped_before_motion last_call=24 formal_complete=true no_budget_extension=true provider=none"
    );
}
