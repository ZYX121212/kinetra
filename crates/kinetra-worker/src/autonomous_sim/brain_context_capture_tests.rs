//! Actual Sim capture, original query accounting and conservative uncertainty.
use super::*;
use crate::autonomous_sim::tests::{at, move_to, owner};
use kinetra_core::{
    ContextCapabilityStatus, ContextMemoryHealth, ContextTemporalStatus, WorldEntityId,
};
use kinetra_protocol::AgentContextRejectionCode;
use kinetra_runtime::TaskWorkKind;
use std::{cell::Cell, time::Duration};
fn id(n: u128) -> ContextId {
    ContextId::new(n).expect("cause")
}
fn queries(owner: &AutonomousSim) -> Queries {
    bind(owner, RobotId::new(77).expect("operator robot"), at(0)).expect("binding")
}
#[test]
fn actual_feedback_original_world_scope_and_health_are_preserved_without_authority() {
    let mut owner = owner();
    let queries = queries(&owner);
    owner
        .refresh_world(at(0), Duration::from_secs(30))
        .expect("original truth");
    let original = owner.task.declaration().clone();
    let source_count = owner.source.events().len();
    let version = owner.state_version;
    let archive = capture(&queries, &mut owner, id(1), &|| at(10_000_000), None).expect("capture");
    let ContextQueryOutcome::Response(response) = archive.outcome() else {
        panic!("expected captured response")
    };
    let packet = response.archive().recorded_packet();
    assert_eq!(packet.original(), &original);
    assert_eq!(packet.scope().robot(), RobotId::new(77).expect("robot"));
    assert_eq!(packet.progress().usage().queries, 2);
    assert_eq!(owner.state_version, version + 1);
    let Some(ContextRobotState::Motion(robot)) = packet.robot() else {
        panic!("actual robot")
    };
    assert_eq!(
        robot.state(),
        &owner.feedback(at(10_000_000)).expect("device observation")
    );
    assert_eq!(robot.observed_at(), at(10_000_000));
    assert_eq!(robot.version().get(), owner.state_version);
    assert_eq!(
        packet.robot_temporal(),
        Some(ContextTemporalStatus::Current)
    );
    assert_eq!(packet.world().len(), 3);
    assert!(packet.world().iter().all(|v| v.is_current()));
    assert_eq!(
        packet.capabilities()[0].status_at(at(10_000_000)),
        ContextCapabilityStatus::Available
    );
    assert_eq!(packet.memory().health(), ContextMemoryHealth::NotRequested);
    assert!(packet.receipts().is_empty());
    assert_eq!(owner.source.events().len(), source_count);
    assert_eq!(owner.retained_steps, 0);
    let bytes = archive.encode().expect("record");
    assert_eq!(
        ContextQueryArchive::read_from(&mut bytes.as_slice()).expect("strict record"),
        archive
    );
    let line = response_line(&archive);
    assert_eq!(line["execution_authority"], false);
    assert_eq!(line["historical_record"], true);
}
fn response_line(archive: &ContextQueryArchive) -> serde_json::Value {
    serde_json::from_str(&response(archive).expect("complete response")).expect("JSON")
}
#[test]
fn fresh_robot_preserves_expired_world_and_actual_sim_health_update() {
    let mut owner = owner();
    let queries = queries(&owner);
    owner
        .refresh_world(at(0), Duration::from_secs(30))
        .expect("truth");
    let count = owner.source.events().len();
    let archive = capture(&queries, &mut owner, id(1), &|| at(30_000_000_000), None)
        .expect("expired data capture");
    let ContextQueryOutcome::Response(response) = archive.outcome() else {
        panic!("response")
    };
    let packet = response.archive().recorded_packet();
    assert_eq!(
        packet.robot_temporal(),
        Some(ContextTemporalStatus::Current)
    );
    assert!(
        packet
            .world()
            .iter()
            .all(|v| v.temporal() == ContextTemporalStatus::Expired)
    );
    assert_eq!(
        packet.capabilities()[0].status_at(at(30_000_000_000)),
        ContextCapabilityStatus::Available
    );
    assert_eq!(
        packet.capabilities()[0]
            .availability()
            .evidence()
            .expect("actual health")
            .health(),
        owner.device.health()
    );
    assert_eq!(owner.device.health().observed_at(), at(30_000_000_000));
    for v in packet.world() {
        assert_eq!(v.selection().record().observed_at(), at(0));
    }
    assert_eq!(owner.source.events().len(), count);
    assert_eq!(packet.missing_goal_observations(), 3);
}
#[test]
fn actual_settled_child_progress_is_retained_but_unchecked_receipt_is_not_claimed() {
    let mut owner = owner();
    let queries = queries(&owner);
    let mut time = 0;
    move_to(&mut owner, WorldEntityId::from_u128(4), &mut time);
    let archive =
        capture(&queries, &mut owner, id(1), &|| at(time), None).expect("after actual child");
    let ContextQueryOutcome::Response(response) = archive.outcome() else {
        panic!("response")
    };
    let packet = response.archive().recorded_packet();
    assert_eq!(packet.progress().visited(), &[WorldEntityId::from_u128(4)]);
    assert_eq!(packet.progress().usage().motions, 1);
    assert_eq!(packet.omissions().receipt_sources_missing, 1);
    assert!(packet.receipts().is_empty());
    assert_eq!(owner.retained_steps, 1);
}
#[test]
fn late_capture_burns_query_replay_and_closure_cannot_reset_it() {
    let mut owner = owner();
    let queries = queries(&owner);
    owner
        .refresh_world(at(0), Duration::from_secs(30))
        .expect("truth");
    let n = Cell::new(0);
    let archive = capture(
        &queries,
        &mut owner,
        id(1),
        &|| {
            let call = n.get();
            n.set(call + 1);
            at(if call < 2 { 0 } else { 100_000_000 })
        },
        None,
    )
    .expect("explicit late refusal");
    let ContextQueryOutcome::Rejected(reason) = archive.outcome() else {
        panic!("late rejection")
    };
    assert_eq!(reason.code(), AgentContextRejectionCode::Expired);
    assert_eq!(owner.task.used(TaskWorkKind::StateQuery), 2);
    let replay =
        capture(&queries, &mut owner, id(1), &|| at(100_000_000), None).expect("replay refusal");
    assert!(matches!(replay.outcome(), ContextQueryOutcome::Rejected(_)));
    assert_eq!(owner.task.used(TaskWorkKind::StateQuery), 2);
    owner.cancel(at(100_000_000)).expect("stop");
    let closed =
        capture(&queries, &mut owner, id(2), &|| at(100_000_000), None).expect("closed refusal");
    let ContextQueryOutcome::Rejected(reason) = closed.outcome() else {
        panic!("closed rejection")
    };
    assert_eq!(reason.code(), AgentContextRejectionCode::Closed);
    assert_eq!(owner.task.used(TaskWorkKind::StateQuery), 2);
}
#[test]
fn capture_refuses_active_owner_and_robot_selection_is_operator_only() {
    let mut owner = owner();
    let queries = queries(&owner);
    let initial = capture(&queries, &mut owner, id(1), &|| at(0), None)
        .expect("initial scene absence remains explicit");
    let ContextQueryOutcome::Response(response) = initial.outcome() else {
        panic!("initial context response")
    };
    let packet = response.archive().recorded_packet();
    assert!(packet.world().is_empty());
    assert_eq!(packet.missing_goal_observations(), 3);
    assert_eq!(packet.memory().health(), ContextMemoryHealth::NotRequested);
    assert_eq!(owner.world_version, 0);
    assert_eq!(owner.task.used(TaskWorkKind::StateQuery), 1);
    owner
        .refresh_world(at(0), Duration::from_secs(30))
        .expect("truth");
    let selection = owner
        .selection(WorldEntityId::from_u128(4), at(0))
        .expect("selection");
    owner.start_step(selection, at(0)).expect("active owner");
    let before = owner.task.used(TaskWorkKind::StateQuery);
    assert!(capture(&queries, &mut owner, id(2), &|| at(0), None).is_err());
    assert_eq!(owner.task.used(TaskWorkKind::StateQuery), before);
    for raw in [
        "0",
        "00000000000000000000000000000000",
        "ABCDEF00000000000000000000000000",
    ] {
        assert!(take_robot(&mut vec!["--context-robot".into(), raw.into()]).is_err());
    }
    let mut arguments = vec![
        "--context-robot".into(),
        "0000000000000000000000000000004d".into(),
        "--scene-change-once".into(),
    ];
    assert_eq!(
        take_robot(&mut arguments).expect("operator scope"),
        Some(RobotId::new(77).expect("robot"))
    );
    assert_eq!(arguments, ["--scene-change-once"]);
}
#[test]
fn capability_capture_never_retimestamps_a_stale_local_health_observation() {
    let owner = owner();
    let original = owner.device.health();
    let capability = capability(&owner, at(50_000_000)).expect("explicit expired health");
    assert_eq!(
        capability
            .availability()
            .evidence()
            .expect("original evidence")
            .health(),
        original
    );
    assert_eq!(original.observed_at(), at(0));
    assert_eq!(
        capability.status_at(at(50_000_000)),
        ContextCapabilityStatus::Expired
    );
}
