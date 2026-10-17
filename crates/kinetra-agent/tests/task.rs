//! Complete original task scope remains pinned across SDK context revisions.
use kinetra_agent::{AgentTaskBinding, AgentTaskBindingError};
use kinetra_core::{
    ClockDomain, PrincipalId, SessionId, TaskDeclaration, TaskId, TaskIdentity, TaskLimits,
    Timestamp, VisitAndReturnGoal, WorldEntityId,
};
use kinetra_protocol::encode_agent_task_declaration as encode;
fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), n)
}
fn task(
    session: u128,
    principal: u128,
    deadline: u64,
    target: u128,
    limits: TaskLimits,
) -> TaskDeclaration {
    TaskDeclaration::new(
        TaskIdentity::new(
            TaskId::from_u128(1),
            SessionId::from_u128(session),
            PrincipalId::from_u128(principal),
            time(1),
            time(deadline),
        )
        .expect("identity"),
        VisitAndReturnGoal::new(
            &[WorldEntityId::from_u128(target)],
            WorldEntityId::from_u128(5),
        )
        .expect("goal"),
        limits,
    )
    .expect("task")
}
fn original() -> TaskDeclaration {
    task(2, 3, 100, 4, TaskLimits::SIMULATION)
}

#[test]
fn sdk_task_pins_complete_contract_and_refuses_replanning_to_reset_any_field() {
    let original = original();
    let mut binding = AgentTaskBinding::new(original.identity(), &encode(&original), time(2))
        .expect("trusted expected scope");
    for changed in [
        task(20, 3, 100, 4, TaskLimits::SIMULATION),
        task(2, 30, 100, 4, TaskLimits::SIMULATION),
        task(2, 3, 101, 4, TaskLimits::SIMULATION),
        task(2, 3, 100, 40, TaskLimits::SIMULATION),
        task(
            2,
            3,
            100,
            4,
            TaskLimits::new(7, 2, 24, 48).expect("different limits"),
        ),
        task(
            2,
            3,
            100,
            4,
            TaskLimits::SIMULATION
                .with_learning(1, 1, 1)
                .expect("different learning limits"),
        ),
    ] {
        assert!(matches!(
            binding.accept_declaration(&encode(&changed), time(50)),
            Err(AgentTaskBindingError::Substitution)
        ));
        assert_eq!(binding.declaration(), &original);
    }
    // Rejected later messages did not advance the original causal cursor.
    binding
        .accept_declaration(&encode(&original), time(3))
        .expect("unchanged contract still live");
}

#[test]
fn sdk_task_reception_uses_current_original_clock_and_never_refreshes_expiry() {
    let original = original();
    let bytes = encode(&original);
    let mut binding = AgentTaskBinding::new(original.identity(), &bytes, time(20)).expect("task");
    for at in [
        time(19),
        time(100),
        time(101),
        Timestamp::from_nanos(ClockDomain::simulation(2).expect("clock"), 50),
    ] {
        assert!(binding.accept_declaration(&bytes, at).is_err());
    }
    binding
        .accept_declaration(&bytes, time(21))
        .expect("rejections are atomic");
    binding
        .accept_declaration(&bytes, time(99))
        .expect("last live instant");
    assert!(binding.accept_declaration(&bytes, time(100)).is_err());
    assert_eq!(binding.declaration().identity().deadline(), time(100));
}

#[test]
fn sdk_task_initial_binding_requires_expected_session_principal_and_live_reception() {
    let original = original();
    let bytes = encode(&original);
    for expected in [
        task(20, 3, 100, 4, TaskLimits::SIMULATION).identity(),
        task(2, 30, 100, 4, TaskLimits::SIMULATION).identity(),
        task(2, 3, 101, 4, TaskLimits::SIMULATION).identity(),
    ] {
        assert!(matches!(
            AgentTaskBinding::new(expected, &bytes, time(2)),
            Err(AgentTaskBindingError::Substitution)
        ));
    }
    for at in [time(0), time(100)] {
        assert!(AgentTaskBinding::new(original.identity(), &bytes, at).is_err());
    }
    assert!(matches!(
        AgentTaskBinding::new(original.identity(), &[0xff], time(2)),
        Err(AgentTaskBindingError::Body(_))
    ));
}
