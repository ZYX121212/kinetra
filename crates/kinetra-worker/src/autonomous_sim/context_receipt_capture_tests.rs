//! Actual World replayed publications and current-source checks, using the virtual Sim clock.
use super::*;
use crate::autonomous_sim::{
    evidence::EvidenceCapture,
    tests::{at, finish, move_to, owner},
};
use kinetra_core::{
    ContextReceiptOutcome, ContextReceiptSource, FrameId, MemorySourceStatus, WorldEntityId,
};
use kinetra_runtime::{ChildSettlementKind, WorldMotionProfile};
use std::{
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
struct Recording {
    capture: EvidenceCapture,
    directory: PathBuf,
}
impl Recording {
    fn new(owner: &AutonomousSim, queries: &Queries) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "kinetra-world-receipts-{}-{:?}-{nonce}",
            std::process::id(),
            std::thread::current().id()
        ));
        let mut capture =
            EvidenceCapture::new_session(owner, at(0).domain().id(), directory.clone())
                .expect("original recording");
        capture
            .bind_context_scope(queries.scope())
            .expect("original commissioned scope");
        Self { capture, directory }
    }
    fn step(&mut self, owner: &AutonomousSim, outcome: &kinetra_runtime::WorldChildOutcome) {
        self.capture
            .step(owner, outcome)
            .expect("complete cold original World/physical replay");
    }
}
impl Drop for Recording {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.directory).expect("own recording");
    }
}
fn queries(owner: &AutonomousSim) -> Queries {
    bind(owner, RobotId::new(77).expect("logical robot"), at(0)).expect("original queries")
}
fn failed_world_step(
    owner: &mut AutonomousSim,
    time: &mut u64,
) -> kinetra_runtime::WorldChildOutcome {
    owner
        .refresh_world(at(*time), Duration::from_secs(30))
        .expect("fresh original world");
    let selection = owner
        .selection(WorldEntityId::from_u128(4), at(*time))
        .expect("original selection");
    owner
        .start_step(selection, at(*time))
        .expect("original step");
    owner.tick(at(*time)).expect("actual control");
    *time += 20_000_000;
    owner
        .publish_truth(at(*time), Duration::from_secs(30))
        .expect("independent scene change");
    let outcome = finish(owner, time);
    assert_eq!(
        outcome.settlement().kind(),
        ChildSettlementKind::VerifiedFallback
    );
    outcome
}
#[test]
fn source_view_is_currently_recaptured_and_inspection_callback_is_finite_non_io() {
    let mut owner = owner();
    let queries = queries(&owner);
    let mut recording = Recording::new(&owner, &queries);
    let mut time = 0;
    let outcome = move_to(&mut owner, WorldEntityId::from_u128(4), &mut time);
    recording.step(&owner, &outcome);
    let facts = recording
        .capture
        .context_receipts(&owner, queries.scope())
        .expect("current exact original source");
    let reference = facts.references()[0];
    assert_eq!(facts.inspect(&reference), MemorySourceStatus::Verified);
    assert_eq!(reference.outcome(), ContextReceiptOutcome::Success);
    let original = owner.task.declaration().clone();
    let archive = capture(
        &queries,
        &mut owner,
        ContextId::new(1).expect("context"),
        &|| at(time),
        Some(&recording.capture),
    )
    .expect("query after actual source capture");
    let ContextQueryOutcome::Response(response) = archive.outcome() else {
        panic!("verified query")
    };
    assert_eq!(
        response.archive().recorded_packet().receipts(),
        &[reference]
    );
    assert_eq!(response.archive().recorded_packet().original(), &original);
    std::fs::remove_file(recording.directory.join("step-0.pb"))
        .expect("source removal after capture");
    assert_eq!(
        facts.inspect(&reference),
        MemorySourceStatus::Verified,
        "point-in-time view, never a file monitor"
    );
    let current = recording
        .capture
        .context_receipts(&owner, queries.scope())
        .expect("fresh source check");
    assert_eq!(current.inspect(&reference), MemorySourceStatus::Missing);
    let archive = capture(
        &queries,
        &mut owner,
        ContextId::new(2).expect("cause"),
        &|| at(time),
        Some(&recording.capture),
    )
    .expect("new query");
    let ContextQueryOutcome::Response(response) = archive.outcome() else {
        panic!("degraded query")
    };
    assert!(response.archive().recorded_packet().receipts().is_empty());
    assert_eq!(
        response
            .archive()
            .recorded_packet()
            .omissions()
            .receipt_sources_missing,
        1
    );
}
#[test]
fn actual_failed_world_child_remains_failure_after_safe_stop_and_successful_recovery() {
    let mut owner = owner();
    let queries = queries(&owner);
    let mut recording = Recording::new(&owner, &queries);
    let mut time = 0;
    let failure = failed_world_step(&mut owner, &mut time);
    recording.step(&owner, &failure);
    let success = move_to(&mut owner, WorldEntityId::from_u128(4), &mut time);
    recording.step(&owner, &success);
    let facts = recording
        .capture
        .context_receipts(&owner, queries.scope())
        .expect("fresh original sources");
    assert_eq!(
        facts
            .references()
            .iter()
            .map(|r| r.outcome())
            .collect::<Vec<_>>(),
        [
            ContextReceiptOutcome::Failure,
            ContextReceiptOutcome::Success
        ]
    );
    assert!(
        facts
            .references()
            .iter()
            .all(|r| facts.inspect(r) == MemorySourceStatus::Verified)
    );
    let archive = capture(
        &queries,
        &mut owner,
        ContextId::new(1).expect("cause"),
        &|| at(time),
        Some(&recording.capture),
    )
    .expect("recovery context");
    let ContextQueryOutcome::Response(response) = archive.outcome() else {
        panic!("recovery context")
    };
    let packet = response.archive().recorded_packet();
    assert_eq!(packet.receipts(), facts.references());
    assert_eq!(packet.progress().usage().recoveries, 1);
    assert_eq!(packet.progress().usage().motions, 2);
    assert_eq!(packet.progress().visited(), &[WorldEntityId::from_u128(4)]);
}
#[test]
fn source_scope_is_pinned_before_publication_and_profile_permissions_symlinks_are_rechecked() {
    let mut owner = owner();
    let queries = queries(&owner);
    let mut recording = Recording::new(&owner, &queries);
    let mut time = 0;
    assert!(
        recording
            .capture
            .bind_context_scope(queries.scope())
            .is_err()
    );
    let outcome = move_to(&mut owner, WorldEntityId::from_u128(4), &mut time);
    recording.step(&owner, &outcome);
    let wrong = MemoryScope::new(
        queries.scope().principal(),
        RobotId::new(78).expect("other robot"),
    )
    .expect("foreign scope");
    assert!(recording.capture.context_receipts(&owner, wrong).is_err());
    let original_profile = owner.profile;
    owner.profile = WorldMotionProfile::new(
        FrameId::from_u128(999),
        original_profile.minimum_confidence(),
    );
    let facts = recording
        .capture
        .context_receipts(&owner, queries.scope())
        .expect("changed independent profile");
    assert_eq!(
        facts.inspect(&facts.references()[0]),
        MemorySourceStatus::Corrupt
    );
    owner.profile = original_profile;
    let path = recording.directory.join("step-0.pb");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644))
        .expect("unsafe permission stimulus");
    let facts = recording
        .capture
        .context_receipts(&owner, queries.scope())
        .expect("permission check");
    assert_eq!(
        facts.inspect(&facts.references()[0]),
        MemorySourceStatus::Corrupt
    );
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
        .expect("restore private permission");
    let retained = recording.directory.join("original-source.pb");
    std::fs::rename(&path, &retained).expect("retained original");
    std::os::unix::fs::symlink(&retained, &path).expect("symlink stimulus");
    let facts = recording
        .capture
        .context_receipts(&owner, queries.scope())
        .expect("symlink check");
    assert_eq!(
        facts.inspect(&facts.references()[0]),
        MemorySourceStatus::Corrupt
    );
    assert_eq!(owner.retained_steps, 1);
}
#[test]
fn only_four_latest_original_sources_are_inspected_and_completed_owner_cannot_read_again() {
    let mut owner = owner();
    let queries = queries(&owner);
    let mut recording = Recording::new(&owner, &queries);
    let mut time = 0;
    for _ in 0..2 {
        let outcome = failed_world_step(&mut owner, &mut time);
        recording.step(&owner, &outcome);
    }
    for entity in [4, 5, 6] {
        let outcome = move_to(&mut owner, WorldEntityId::from_u128(entity), &mut time);
        recording.step(&owner, &outcome);
    }
    assert_eq!(owner.retained_steps, 5);
    std::fs::remove_file(recording.directory.join("step-0.pb")).expect("omitted older source");
    let facts = recording
        .capture
        .context_receipts(&owner, queries.scope())
        .expect("finite latest window");
    assert_eq!(facts.references().len(), 4);
    assert!(
        facts
            .references()
            .iter()
            .all(|r| facts.inspect(r) == MemorySourceStatus::Verified)
    );
    let archive = capture(
        &queries,
        &mut owner,
        ContextId::new(1).expect("cause"),
        &|| at(time),
        Some(&recording.capture),
    )
    .expect("original closed refusal");
    assert!(matches!(
        archive.outcome(),
        ContextQueryOutcome::Rejected(_)
    ));
}
#[test]
fn actual_cancelled_child_source_does_not_become_goal_success_or_reopen_task() {
    let mut owner = owner();
    let queries = queries(&owner);
    let mut recording = Recording::new(&owner, &queries);
    let mut time = 0;
    owner
        .refresh_world(at(0), Duration::from_secs(30))
        .expect("original truth");
    let selection = owner
        .selection(WorldEntityId::from_u128(4), at(0))
        .expect("selection");
    owner
        .start_step(selection, at(0))
        .expect("active original child");
    owner.tick(at(0)).expect("actual controller");
    owner.cancel(at(20_000_000)).expect("original cancellation");
    time += 20_000_000;
    let outcome = finish(&mut owner, &mut time);
    recording.step(&owner, &outcome);
    let facts = recording
        .capture
        .context_receipts(&owner, queries.scope())
        .expect("original cancellation source");
    assert_eq!(
        facts.references()[0].outcome(),
        ContextReceiptOutcome::Cancelled
    );
    assert_eq!(
        facts.inspect(&facts.references()[0]),
        MemorySourceStatus::Verified
    );
    assert!(!owner.goal.visited(WorldEntityId::from_u128(4)));
    let archive = capture(
        &queries,
        &mut owner,
        ContextId::new(1).expect("cause"),
        &|| at(time),
        Some(&recording.capture),
    )
    .expect("closed original task refusal");
    assert!(matches!(
        archive.outcome(),
        ContextQueryOutcome::Rejected(_)
    ));
}

#[path = "world_memory_projection_tests.rs"]
mod memory_tests;
