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
fn cold_context_record_requires_exact_original_bytes_and_bounds_hostile_reads() {
    use crate::autonomous_sim::evidence::verify_context_record_bytes;
    use std::io::{self, Read};
    struct Endless(usize);
    impl Read for Endless {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            buffer.fill(0);
            self.0 += buffer.len();
            Ok(buffer.len())
        }
    }
    struct Failed;
    impl Read for Failed {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("injected cold Context read failure"))
        }
    }
    let mut owner = owner();
    let queries = queries(&owner);
    let archive = capture(&queries, &mut owner, id(901), &|| at(10_000_000), None)
        .expect("actual original Context");
    let bytes = archive.encode().expect("complete typed encoding");
    verify_context_record_bytes(&mut bytes.as_slice(), &bytes).expect("exact cold bytes");
    let cold = ContextQueryArchive::read_from(&mut bytes.as_slice())
        .expect("independent external strict decoder remains valid");
    assert_eq!(cold, archive);
    for changed in [
        bytes[..bytes.len() - 1].to_vec(),
        [bytes.as_slice(), &[0]].concat(),
        {
            let mut altered = bytes.clone();
            altered[17] ^= 1;
            altered
        },
    ] {
        assert!(verify_context_record_bytes(&mut changed.as_slice(), &bytes).is_err());
    }
    let mut hostile = Endless(0);
    assert!(verify_context_record_bytes(&mut hostile, &bytes).is_err());
    assert_eq!(hostile.0, bytes.len() + 1);
    assert!(verify_context_record_bytes(&mut Failed, &bytes).is_err());
    assert!(verify_context_record_bytes(&mut bytes.as_slice(), &[]).is_err());
    assert!(
        verify_context_record_bytes(
            &mut bytes.as_slice(),
            &vec![0; kinetra_protocol::MAX_CONTEXT_QUERY_ARCHIVE_BYTES + 1],
        )
        .is_err()
    );
    println!(
        "context_record_bytes exact_original=true truncated=refused extended=refused changed=refused infinite_reader=bounded io_error=refused independent_strict_decode=true query_deadline_unchanged=true"
    );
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

#[test]
fn delivery_expiry_retains_prepared_source_and_charge_without_closing_owner() {
    let mut owner = owner();
    let prepared = capture(
        &queries(&owner),
        &mut owner,
        id(1),
        &|| at(10_000_000),
        None,
    )
    .expect("original preparation");
    let original = prepared.encode().expect("original bytes");
    let before = owner.task.used(TaskWorkKind::StateQuery);
    let expired = super::super::context_memory::expired_delivery(
        &prepared,
        std::time::Instant::now()
            .checked_sub(Duration::from_millis(20))
            .expect("representable original deadline"),
        at(150_000_000),
    )
    .expect("explicit charged expiry");
    prepared
        .verify_delivery_expiry(&expired)
        .expect("original binding");
    let ContextQueryOutcome::Rejected(refusal) = expired.outcome() else {
        panic!("delivery must be explicitly expired");
    };
    assert_eq!(refusal.code(), AgentContextRejectionCode::Expired);
    assert!(refusal.wall_elapsed().expect("original wait") >= Duration::from_millis(120));
    assert_eq!(prepared.encode().expect("unchanged preparation"), original);
    assert_eq!(owner.task.used(TaskWorkKind::StateQuery), before);
    let next = capture(
        &queries(&owner),
        &mut owner,
        id(2),
        &|| at(160_000_000),
        None,
    )
    .expect("same owner continues");
    assert!(matches!(next.outcome(), ContextQueryOutcome::Response(_)));
    assert_eq!(owner.task.used(TaskWorkKind::StateQuery), before + 1);
    retain_delivery_pair(&owner, &prepared, &expired);
}
fn retain_delivery_pair(
    owner: &AutonomousSim,
    prepared: &ContextQueryArchive,
    expired: &ContextQueryArchive,
) {
    let directory = std::env::temp_dir().join(format!(
        "kinetra-context-delivery-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let recording = super::super::super::evidence::EvidenceCapture::new_session(
        owner,
        kinetra_core::ClockId::new(1).expect("original clock"),
        directory.clone(),
    )
    .expect("exclusive capture");
    let mut recording = Some(recording);
    let delivered = super::super::context_memory::prepare_delivery(
        &mut recording,
        owner,
        0,
        prepared,
        Some(
            std::time::Instant::now()
                .checked_sub(Duration::from_millis(20))
                .expect("representable original deadline"),
        ),
        &|| at(150_000_000),
    )
    .expect("actual post-record delivery expiry branch");
    prepared
        .verify_delivery_expiry(&delivered)
        .expect("exact retained request and charge");
    assert_eq!(expired.outcome().request(), delivered.outcome().request());
    let expired = &delivered;
    let recording = recording.as_ref().expect("retained capture");
    for (name, expected) in [
        ("context-query-0.pb", prepared),
        ("context-expired-0.pb", expired),
    ] {
        let cold = ContextQueryArchive::read_from(
            &mut std::fs::File::open(directory.join(name)).expect("cold source"),
        )
        .expect("strict cold source");
        assert_eq!(&cold, expected);
    }
    assert!(recording.context_record(0, expired, owner).is_err());
    assert!(
        recording
            .context_expired_record(0, prepared, owner)
            .is_err()
    );
    if let Some(destination) = std::env::var_os("KINETRA_CONTEXT_DELIVERY_EXPIRY_EVIDENCE") {
        let destination = std::path::PathBuf::from(destination);
        std::fs::create_dir(&destination).expect("exclusive retained delivery pair");
        for name in ["origin.pb", "context-query-0.pb", "context-expired-0.pb"] {
            std::fs::copy(directory.join(name), destination.join(name)).expect("original bytes");
        }
    }
    std::fs::remove_dir_all(directory).expect("owned evidence cleanup");
}
#[test]
fn delivery_expiry_binding_refuses_wrong_cause_charge_outcome_and_time() {
    use kinetra_protocol::{AgentContextQueryRejected, AgentContextQueryRequest};
    let mut owner = owner();
    let prepared = capture(
        &queries(&owner),
        &mut owner,
        id(1),
        &|| at(10_000_000),
        None,
    )
    .expect("prepared original");
    let ContextQueryOutcome::Response(response) = prepared.outcome() else {
        panic!("prepared");
    };
    for case in 0..7 {
        let request = if case == 0 {
            AgentContextQueryRequest::new(
                id(2),
                response.request().declaration().clone(),
                response.request().requested_at(),
            )
            .expect("different cause")
        } else {
            response.request().clone()
        };
        let rejected = AgentContextQueryRejected::new(
            request,
            at(if case == 4 { 9_000_000 } else { 150_000_000 }),
            if case == 1 {
                AgentContextRejectionCode::Capacity
            } else {
                AgentContextRejectionCode::Expired
            },
            if case == 2 {
                Some(response.ordinal() + 1)
            } else if case == 3 {
                None
            } else {
                Some(response.ordinal())
            },
            if case == 3 || case == 6 {
                None
            } else {
                Some(Duration::from_millis(if case == 5 { 99 } else { 150 }))
            },
        );
        let Ok(rejected) = rejected else {
            assert_eq!(case, 4, "only backward request time is invalid alone");
            continue;
        };
        let changed = ContextQueryArchive::new(ContextQueryOutcome::Rejected(Box::new(rejected)));
        assert!(
            prepared.verify_delivery_expiry(&changed).is_err(),
            "changed delivery {case}"
        );
    }
    assert!(prepared.verify_delivery_expiry(&prepared).is_err());
}
