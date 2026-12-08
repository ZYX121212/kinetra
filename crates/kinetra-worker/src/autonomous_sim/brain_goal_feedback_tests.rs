//! Deterministic actual Sim child with an explicitly delayed goal decision.
use super::*;
use kinetra_core::WorldEntityId;
use kinetra_runtime::TaskPlanPhase;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn assert_original_rejected_child(
    owner: &AutonomousSim,
    capture: &mut Option<EvidenceCapture>,
    directory: &std::path::Path,
    outcome: &kinetra_runtime::WorldChildOutcome,
) {
    use kinetra_protocol::WorldEpisodeArchive;
    use kinetra_runtime::{WorldChildSettlementAdapter, WorldReplayConfig, WorldSourceHistory};
    let cold = WorldEpisodeArchive::<4096, 256, 1>::read_from(
        &mut std::fs::File::open(directory.join("step-0.pb")).expect("original physical archive"),
    )
    .expect("cold archive");
    let history = WorldSourceHistory::new(
        cold.source().events(),
        cold.source().events().len() as u64,
        None,
    )
    .expect("original source");
    let replay = WorldChildSettlementAdapter::world_outcome::<3>(
        cold.execution().execution_id(),
        cold.execution().events(),
        None,
        history,
        WorldReplayConfig::new(owner.profile, setup::verifier().expect("verifier")),
    )
    .expect("public causal physical replay");
    assert_eq!(&replay, outcome);
    capture
        .as_mut()
        .expect("capture")
        .checkpoint(owner)
        .expect("record stopped task without goal success");
}
fn assert_stale_goal_receipt(
    raw: &str,
    observed: kinetra_core::Timestamp,
    evaluated: kinetra_core::Timestamp,
) {
    let value: serde_json::Value = serde_json::from_str(raw).expect("original rejection JSON");
    assert_eq!(value["verified"], false);
    assert_eq!(value["physical_child_verified"], true);
    assert_eq!(value["goal_verified"], false);
    assert_eq!(value["task_completed"], false);
    assert_eq!(value["goal_rejected"], "visit goal rejected: StaleFeedback");
    assert_eq!(value["observation_refreshed"], false);
    assert_eq!(
        value["original_feedback_observed_at_nanos"],
        observed.as_nanos()
    );
    assert_eq!(value["goal_evaluated_at_nanos"], evaluated.as_nanos());
    assert_eq!(
        value["original_feedback_age_nanos"],
        u64::try_from(
            evaluated
                .checked_duration_since(observed)
                .expect("same clock")
                .as_nanos()
        )
        .expect("bounded age")
    );
    assert_eq!(
        value["original_feedback_clock_id"],
        format!("{:032x}", observed.domain().id().get())
    );
    assert_eq!(
        value["goal_clock_kind"],
        format!("{:?}", evaluated.domain().kind())
    );
    assert_eq!(
        value["original_feedback_clock_kind"],
        format!("{:?}", observed.domain().kind())
    );
    assert_eq!(value["feedback"]["stopped"], true);
    assert_eq!(value["feedback"]["task_completed"], false);
}
fn settle_with_delayed_goal(
    owner: &mut AutonomousSim,
) -> (Result<kinetra_runtime::WorldChildOutcome, OwnerError>, u64) {
    use crate::autonomous_sim::tests::at;
    let mut time = 0;
    for _ in 0..(crate::autonomous_sim::MAX_CYCLES * 3 + 6) {
        time += 20_000_000;
        if owner.tick(at(time)).expect("actual control tick") {
            let mut samples = 0;
            let settled = owner.settle_step(|| {
                samples += 1;
                at(if samples == 1 {
                    time
                } else {
                    time + 200_000_000
                })
            });
            return (settled, time);
        }
    }
    panic!("actual child must end before delayed goal evaluation")
}
fn retain_goal_fixture(directory: &std::path::Path, raw: Option<&str>, unavailable: bool) {
    use std::{fs, os::unix::fs::DirBuilderExt};
    let Some(root) = std::env::var_os("KINETRA_GOAL_REJECTION_EVIDENCE") else {
        fs::remove_dir_all(directory).expect("owned fixture cleanup");
        return;
    };
    let root = std::path::PathBuf::from(root);
    assert!(root.is_absolute());
    if !root.exists() {
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .expect("private test evidence");
    }
    let destination = root.join(if unavailable {
        "recording-unavailable"
    } else {
        "original-child-retained"
    });
    assert!(!destination.exists(), "never replace previous evidence");
    fs::rename(directory, &destination).expect("retain exact original test artifacts");
    if let Some(raw) = raw {
        fs::write(destination.join("test-projected-reply.json"), raw)
            .expect("exact test projection, no delivery claim");
    }
    fs::write(destination.join("fixture.json"),serde_json::to_vec(&serde_json::json!({
        "fixture":"actual-sim-stale-goal-v1","controlled_simulation_clock":true,
        "producer_authenticated":false,"model_delivery_verified":false,
        "task_success":false,"reporting_failed":unavailable,"projected_reply_retained":raw.is_some(),
        "application_transport_exercised":false,"new_provider_calls":0
    })).expect("descriptor")).expect("record scope");
}

#[test]
fn stale_goal_preserves_original_physical_child_and_explicit_rejection_without_refresh() {
    use crate::autonomous_sim::tests::{at, owner};
    use kinetra_runtime::ChildSettlementKind;
    for unavailable in [false, true] {
        let mut owner = owner();
        owner
            .refresh_world(at(0), Duration::from_secs(30))
            .expect("original truth");
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!("kinetra-goal-rejection-{nonce}"));
        let mut capture = Some(
            EvidenceCapture::new_session(&owner, at(0).domain().id(), directory.clone())
                .expect("original archive"),
        );
        let selection = owner
            .selection(WorldEntityId::from_u128(4), at(0))
            .expect("original selection");
        owner.start_step(selection, at(0)).expect("actual child");
        let (settled, time) = settle_with_delayed_goal(&mut owner);
        let Err(OwnerError::Goal {
            source,
            outcome,
            evaluated_at,
            reporting,
            ..
        }) = &settled
        else {
            panic!("original stale goal rejection")
        };
        assert!(matches!(
            **source,
            kinetra_runtime::VisitGoalError::StaleFeedback
        ));
        assert!(reporting.is_none());
        assert_eq!(*evaluated_at, at(time + 200_000_000));
        let observation = outcome.observation().expect("original feedback");
        assert_eq!(
            outcome.settlement().kind(),
            ChildSettlementKind::VerifiedSuccess
        );
        assert!(owner.goal.completion().is_none());
        assert_eq!(owner.phase(), TaskPlanPhase::Stopped);
        let hidden = directory.with_extension("unavailable");
        if unavailable {
            std::fs::rename(&directory, &hidden).expect("recording unavailable");
        }
        let result = settled_reply(&mut owner, &mut capture, &settled, false, &|| {
            at(time + 201_000_000)
        });
        if unavailable {
            assert!(
                result.is_err(),
                "no deliverable response before original child persistence"
            );
            std::fs::rename(&hidden, &directory).expect("restore only owned fixture");
            assert!(!directory.join("step-0.pb").exists());
        } else {
            assert_stale_goal_receipt(
                result.as_ref().expect("explicit rejection"),
                observation.observed_at(),
                at(time + 200_000_000),
            );
            assert_original_rejected_child(&owner, &mut capture, &directory, outcome);
        }
        let projected = result.as_ref().ok().cloned();
        let Err(OwnerError::Goal {
            source,
            reporting,
            outcome,
            ..
        }) = finish_settlement_reporting(settled, result.map(|_| ()))
        else {
            panic!("original goal error retained")
        };
        assert!(matches!(
            *source,
            kinetra_runtime::VisitGoalError::StaleFeedback
        ));
        assert_eq!(reporting.is_some(), unavailable);
        assert_eq!(
            outcome.settlement().kind(),
            ChildSettlementKind::VerifiedSuccess
        );
        retain_goal_fixture(&directory, projected.as_deref(), unavailable);
    }
}

#[test]
fn goal_rejection_keeps_original_progress_decimal_bytes_instead_of_rounding() {
    let original = r#"{"x":212.60291625469299,"y":192.09372712298546,"observed_at_nanos":123}"#;
    let reply = with_original_progress(&serde_json::json!({"goal_verified":false}), original)
        .expect("trusted progress");
    assert!(
        reply.contains(original),
        "trusted original progress bytes changed: {reply}"
    );
    assert!(with_original_progress(&serde_json::Value::Null, original).is_err());
    assert!(with_original_progress(&serde_json::json!({"feedback":{}}), original).is_err());
}
