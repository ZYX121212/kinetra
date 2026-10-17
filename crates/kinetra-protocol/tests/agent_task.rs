//! Task contracts retain all original values; decoding grants no authority.
use kinetra_core::{
    ClockDomain, PrincipalId, SessionId, TaskDeclaration, TaskId, TaskIdentity, TaskLimits,
    Timestamp, VisitAndReturnGoal, WorldEntityId,
};
use kinetra_protocol::{
    AgentTaskError, MAX_AGENT_TASK_DECLARATION_BYTES, agent_wire as dto,
    decode_agent_task_declaration as decode, encode_agent_task_declaration as encode,
};
use prost::Message;

fn task(clock: ClockDomain, limits: TaskLimits, count: u128) -> TaskDeclaration {
    TaskDeclaration::new(
        TaskIdentity::new(
            TaskId::from_u128(1),
            SessionId::from_u128(2),
            PrincipalId::from_u128(3),
            Timestamp::from_nanos(clock, 10),
            Timestamp::from_nanos(clock, 180_000_000_010),
        )
        .expect("original task"),
        VisitAndReturnGoal::new(
            &(4..4 + count)
                .map(WorldEntityId::from_u128)
                .collect::<Vec<_>>(),
            WorldEntityId::from_u128(20),
        )
        .expect("unordered complete goal"),
        limits,
    )
    .expect("budget covers complete goal")
}
fn original() -> TaskDeclaration {
    task(
        ClockDomain::simulation(1).expect("clock"),
        TaskLimits::SIMULATION,
        2,
    )
}
fn mutate(f: impl FnOnce(&mut dto::TaskDeclaration)) -> Vec<u8> {
    let mut dto =
        dto::TaskDeclaration::decode(encode(&original()).as_slice()).expect("generated DTO");
    f(&mut dto);
    dto.encode_to_vec()
}

#[test]
fn task_wire_preserves_original_identity_order_deadline_and_all_seven_limits() {
    let maximum = TaskLimits::new(32, 16, 64, 128)
        .expect("max bounds")
        .with_learning(8, 16, 8)
        .expect("explicit learning bounds");
    for clock in [
        ClockDomain::simulation(1).expect("clock"),
        ClockDomain::monotonic(2).expect("clock"),
    ] {
        for (limits, count) in [(TaskLimits::SIMULATION, 2), (maximum, 8)] {
            let task = task(clock, limits, count);
            let bytes = encode(&task);
            assert!(bytes.len() <= MAX_AGENT_TASK_DECLARATION_BYTES);
            let decoded = decode(&bytes).expect("complete canonical contract");
            assert_eq!(decoded, task);
            assert_eq!(encode(&decoded), bytes);
            assert!(
                decoded
                    .identity()
                    .require_live_at(decoded.identity().deadline())
                    .is_err()
            );
        }
    }
    let old = decode(&encode(&original())).expect("original simulation");
    assert_eq!(
        (
            old.limits().searches(),
            old.limits().candidates(),
            old.limits().trials()
        ),
        (0, 0, 0)
    );
}

#[test]
fn task_wire_refuses_unknown_duplicate_truncated_and_overlimit_bytes() {
    let original = encode(&original());
    let mut unknown = original.clone();
    unknown.extend([0xa0, 0x06, 0x01]);
    let mut duplicate = original.clone();
    duplicate.extend([0x08, 0x01]);
    // Nonminimal version varint; accepted by Protobuf but not canonical evidence.
    let mut nonminimal = original.clone();
    assert_eq!(&nonminimal[..2], &[0x08, 0x01]);
    nonminimal.splice(..2, [0x08, 0x81, 0x00]);
    for bytes in [unknown, duplicate, nonminimal] {
        assert!(matches!(decode(&bytes), Err(AgentTaskError::Noncanonical)));
    }
    assert!(matches!(
        decode(&vec![0; MAX_AGENT_TASK_DECLARATION_BYTES + 1]),
        Err(AgentTaskError::TooLarge(_))
    ));
    for end in 0..original.len() {
        assert!(decode(&original[..end]).is_err(), "truncated at {end}");
    }
}

#[test]
fn task_wire_never_clamps_overflow_or_excessive_cumulative_limits() {
    for field in 0..7 {
        for value in [u32::MAX, 65_536, 129] {
            let bytes = mutate(|v| {
                let l = v.limits.as_mut().expect("limits");
                match field {
                    0 => l.motion_attempts = value,
                    1 => l.recoveries = value,
                    2 => l.model_calls = value,
                    3 => l.queries = value,
                    4 => l.searches = value,
                    5 => l.candidates = value,
                    _ => l.trials = value,
                }
            });
            assert!(decode(&bytes).is_err(), "field {field}, value {value}");
        }
    }
    for bytes in [
        mutate(|v| v.limits = None),
        mutate(|v| v.limits.as_mut().expect("limits").motion_attempts = 2),
        mutate(|v| v.limits.as_mut().expect("limits").model_calls = 0),
        mutate(|v| v.limits.as_mut().expect("limits").queries = 0),
    ] {
        assert!(decode(&bytes).is_err());
    }
}

#[test]
fn task_wire_never_truncates_empty_duplicate_foreign_home_or_excessive_goals() {
    for bytes in [
        mutate(|v| v.visit_entity_ids.clear()),
        mutate(|v| v.visit_entity_ids.push(v.visit_entity_ids[0].clone())),
        mutate(|v| v.home_entity_id = v.visit_entity_ids[0].clone()),
        mutate(|v| v.visit_entity_ids[0] = vec![0; 16]),
        mutate(|v| v.visit_entity_ids[0] = vec![1; 17]),
        mutate(|v| v.home_entity_id = vec![0; 16]),
        mutate(|v| v.visit_entity_ids = (4u128..13).map(|v| v.to_be_bytes().to_vec()).collect()),
    ] {
        assert!(decode(&bytes).is_err());
    }
}

#[test]
fn task_wire_requires_exact_version_original_identity_and_comparable_nonempty_window() {
    for bytes in [
        mutate(|v| v.version = 0),
        mutate(|v| v.version = 2),
        mutate(|v| v.task_id = vec![0; 16]),
        mutate(|v| v.session_id = vec![1; 15]),
        mutate(|v| v.principal_id = vec![0; 16]),
        mutate(|v| v.declared_at = None),
        mutate(|v| v.deadline = None),
        mutate(|v| v.deadline = v.declared_at.clone()),
        mutate(|v| v.deadline.as_mut().expect("deadline").nanos = 9),
        mutate(|v| v.deadline.as_mut().expect("deadline").kind = 99),
        mutate(|v| v.deadline.as_mut().expect("deadline").clock_id = 2u128.to_be_bytes().to_vec()),
    ] {
        assert!(decode(&bytes).is_err());
    }
}
