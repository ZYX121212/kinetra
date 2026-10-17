use super::*;
use kinetra_core::{
    CancellationReason, ClockDomain, ClockId, ClockKind, ExecutionEventKind, ExecutionEventPayload,
    ExecutionId, InvocationId, SessionId, Timestamp,
};
use kinetra_protocol::{
    decode_execution_event, decode_terminal_receipt, decode_verified_motion_receipt,
    encode_execution_event, encode_terminal_receipt, encode_verified_motion_receipt, wire,
};

fn failure_config(target_x: f64) -> ActiveMotionConfig {
    let clock = ClockId::new(1).unwrap();
    let at = simulation_time(clock)(25_000_000);
    ActiveMotionConfig {
        target: PlanarPose::new(MAP, target_x, 0.0, 0.0).unwrap(),
        max_duration_nanos: 2_000_000_000,
        invocation_id: InvocationId::from_u128(1),
        execution_id: ExecutionId::from_u128(2),
        session_id: SessionId::from_u128(3),
        simulation_clock_id: clock,
        lease_heartbeat_at: at,
        lease_checked_at: at,
    }
}

#[test]
fn admission_rejection_retains_terminal_evidence_without_creating_active_control() {
    let mut config = failure_config(0.25);
    let control_clock = ClockDomain::monotonic(2).unwrap();
    config.lease_heartbeat_at = Timestamp::from_nanos(control_clock, 0);
    config.lease_checked_at = Timestamp::from_nanos(control_clock, 3_000_000_000);
    let prepared = crate::motion_support::prepare_device(config.simulation_clock_id).unwrap();
    let MotionStart::Terminated(outcome) =
        ActiveMotion::start_prepared(config, new_event_storage(), prepared).unwrap()
    else {
        panic!("expired admission must not create active control");
    };
    let delta = outcome.admission_delta().unwrap();
    for event in delta.retained().iter().flatten() {
        let encoded = encode_execution_event(event)
            .expect("admission terminal event supports process transport");
        assert_eq!(decode_execution_event(encoded).unwrap(), *event);
    }
    assert_eq!(delta.event_count, outcome.event_count);
    assert_eq!(delta.event_count, 8);
    assert!(delta.retained().iter().flatten().any(|event| matches!(event.payload(),
        ExecutionEventPayload::AdmissionLeaseExpired { session_id, heartbeat_at, valid_until, checked_at, rejected_at }
            if session_id == config.session_id && heartbeat_at == config.lease_heartbeat_at
                && valid_until.as_nanos() == 2_000_000_000 && checked_at == config.lease_checked_at
                && rejected_at == event.evidence_at() && rejected_at.domain() != checked_at.domain()
    )));
    assert_eq!(delta.last().unwrap().kind(), ExecutionEventKind::Terminal);
    assert!(!delta.retained().iter().flatten().any(|event| matches!(
        event.kind(),
        ExecutionEventKind::Dispatched | ExecutionEventKind::PermitUsed
    )));
    let replay = kinetra_runtime::CausalReplay::replay(
        config.execution_id,
        delta.retained().iter().flatten(),
        None,
    )
    .unwrap();
    assert_eq!(replay.phase(), kinetra_runtime::ReplayPhase::Terminal);
    let events: Vec<_> = delta.retained().iter().flatten().copied().collect();
    for session_id in [config.session_id, SessionId::from_u128(99)] {
        let mut mutated = events.clone();
        let event = mutated[6];
        let ExecutionEventPayload::AdmissionLeaseExpired {
            heartbeat_at,
            valid_until,
            rejected_at,
            ..
        } = event.payload()
        else {
            panic!("expiry precedes terminal");
        };
        // Correct session with a pre-expiry check, or wrong session with an expired check.
        let checked_at = if session_id == config.session_id {
            heartbeat_at
        } else {
            valid_until
        };
        mutated[6] = kinetra_core::ExecutionEvent::new(
            event.event_id(),
            event.episode_id(),
            event.execution_id(),
            event.sequence(),
            event.recorded_at(),
            ExecutionEventPayload::AdmissionLeaseExpired {
                session_id,
                heartbeat_at,
                valid_until,
                checked_at,
                rejected_at,
            },
        )
        .unwrap();
        assert!(
            kinetra_runtime::CausalReplay::replay(config.execution_id, mutated.iter(), None)
                .is_err()
        );
    }
}

#[test]
fn unreached_target_settles_as_terminal_instead_of_losing_the_worker() {
    let mut config = failure_config(1.0);
    let control_clock = ClockDomain::monotonic(2).unwrap();
    config.lease_heartbeat_at = Timestamp::from_nanos(control_clock, 0);
    config.lease_checked_at = config.lease_heartbeat_at;
    let mut active = ActiveMotion::start(config, new_event_storage()).unwrap();
    active.take_pending_events().unwrap();
    for cycle in 0..32 {
        let checked_at = Timestamp::from_nanos(control_clock, cycle * 1_000_000);
        if cycle > 0 && cycle % 4 == 0 {
            active
                .heartbeat(config.session_id, checked_at)
                .expect("live control-clock heartbeat is retained");
        }
        let (progress, next) = active
            .advance(None, checked_at)
            .expect("unreached target must produce bounded terminal evidence");
        match progress {
            MotionAdvance::Running(_) => active = next.unwrap(),
            MotionAdvance::Terminated { outcome, .. } => {
                assert!(next.is_none());
                for event in outcome.events[..outcome.event_count].iter().flatten() {
                    let encoded = encode_execution_event(event)
                        .expect("deadline terminal event supports process transport");
                    assert_eq!(decode_execution_event(encoded).unwrap(), *event);
                }
                let replay = kinetra_runtime::CausalReplay::replay(
                    config.execution_id,
                    outcome.events[..outcome.event_count].iter().flatten(),
                    None,
                )
                .unwrap();
                assert_eq!(replay.phase(), kinetra_runtime::ReplayPhase::Terminal);
                return;
            }
            MotionAdvance::Completed { .. } => {
                panic!("target is not reachable within the bounded deadline")
            }
        }
    }
    panic!("bounded fixture did not settle");
}

#[test]
fn deterministic_motion_retains_the_exact_recorder_stream() {
    let clock_id = ClockId::new(1).expect("clock id");
    let target = PlanarPose::new(MAP, 0.2, 0.0, 0.0).expect("target");
    let outcome = execute(
        target,
        2_000_000_000,
        InvocationId::from_u128(1),
        ExecutionId::from_u128(2),
        SessionId::from_u128(3),
        clock_id,
        new_event_storage(),
    )
    .expect("deterministic execution");
    let kinds: Vec<_> = outcome.events[..outcome.event_count]
        .iter()
        .map(|event| event.expect("dense event storage").kind())
        .collect();
    assert_eq!(kinds.len(), 45);
    assert_eq!(
        &kinds[..8],
        [
            ExecutionEventKind::SkillInvoked,
            ExecutionEventKind::CapabilityEvaluated,
            ExecutionEventKind::IntentProposed,
            ExecutionEventKind::Requested,
            ExecutionEventKind::AuthorityAllowed,
            ExecutionEventKind::IntentAllowed,
            ExecutionEventKind::PermitIssued,
            ExecutionEventKind::WatchdogArmed,
        ]
    );
    for cycle in kinds[8..44].chunks_exact(6) {
        assert_eq!(
            cycle,
            [
                ExecutionEventKind::PolicyProduced,
                ExecutionEventKind::CommandAllowed,
                ExecutionEventKind::PermitUsed,
                ExecutionEventKind::Dispatched,
                ExecutionEventKind::Acknowledged,
                ExecutionEventKind::Observed,
            ]
        );
    }
    assert_eq!(kinds[44], ExecutionEventKind::VerificationCompleted);
    assert!(
        outcome.events[outcome.event_count..]
            .iter()
            .all(Option::is_none)
    );
    for event in outcome.events[..outcome.event_count].iter().flatten() {
        let decoded = decode_execution_event(
            encode_execution_event(event).expect("supported deterministic event"),
        )
        .expect("validated event round trip");
        assert_eq!(decoded, *event);
    }
    let receipt = outcome.retained_receipt().expect("retained receipt");
    let decoded = decode_verified_motion_receipt(encode_verified_motion_receipt(&receipt))
        .expect("validated receipt round trip");
    assert_eq!(decoded, receipt);
}

#[test]
fn overwritten_unsent_admission_event_fails_before_delta_export() {
    let clock_id = ClockId::new(1).expect("clock id");
    let lease_at = simulation_time(clock_id)(25_000_000);
    let mut active = ActiveMotion::start_with_test_event_capacity(
        ActiveMotionConfig {
            target: PlanarPose::new(MAP, 0.2, 0.0, 0.0).expect("target"),
            max_duration_nanos: 2_000_000_000,
            invocation_id: InvocationId::from_u128(1),
            execution_id: ExecutionId::from_u128(2),
            session_id: SessionId::from_u128(3),
            simulation_clock_id: clock_id,
            lease_heartbeat_at: lease_at,
            lease_checked_at: lease_at,
        },
        new_event_storage(),
        4,
    )
    .expect("admission records into deliberately undersized test recorder");

    assert!(matches!(
        active.take_pending_events(),
        Err(MotionError::Contract(
            "trusted recorder lost execution evidence"
        ))
    ));
}

#[test]
fn boundary_decoder_rejects_tampered_identity_clock_and_metrics() {
    let outcome = execute(
        PlanarPose::new(MAP, 0.2, 0.0, 0.0).expect("target"),
        2_000_000_000,
        InvocationId::from_u128(1),
        ExecutionId::from_u128(2),
        SessionId::from_u128(3),
        ClockId::new(1).expect("clock id"),
        new_event_storage(),
    )
    .expect("deterministic execution");

    let mut wrong_clock = encode_execution_event(outcome.events[0].as_ref().expect("first event"))
        .expect("wire event");
    wrong_clock
        .recorded_at
        .as_mut()
        .expect("recorded_at")
        .clock_id = vec![0; 16];
    assert!(decode_execution_event(wrong_clock).is_err());

    let mut unknown_clock_kind =
        encode_execution_event(outcome.events[0].as_ref().expect("first event"))
            .expect("wire event");
    unknown_clock_kind
        .recorded_at
        .as_mut()
        .expect("recorded_at")
        .kind = i32::MAX;
    assert!(decode_execution_event(unknown_clock_kind).is_err());

    let mut missing_payload =
        encode_execution_event(outcome.events[0].as_ref().expect("first event"))
            .expect("wire event");
    missing_payload.payload = None;
    assert!(decode_execution_event(missing_payload).is_err());

    let mut wrong_execution =
        encode_execution_event(outcome.events[2].as_ref().expect("intent proposal"))
            .expect("wire event");
    match wrong_execution.payload.as_mut().expect("payload") {
        wire::execution_event::Payload::IntentProposed(proposal) => {
            proposal.execution_id = 99_u128.to_be_bytes().to_vec();
        }
        _ => panic!("unexpected payload"),
    }
    assert!(decode_execution_event(wrong_execution).is_err());

    let receipt = outcome.retained_receipt().expect("retained receipt");
    let mut wrong_metric = encode_verified_motion_receipt(&receipt);
    wrong_metric.position_error_meters += 0.01;
    assert!(decode_verified_motion_receipt(wrong_metric).is_err());

    let mut missing_action = encode_verified_motion_receipt(&receipt);
    missing_action.action_evidence = None;
    assert!(decode_verified_motion_receipt(missing_action).is_err());
}

#[test]
fn session_loss_after_dispatch_reaches_a_recorded_stationary_terminal() {
    let clock_id = ClockId::new(1).expect("clock id");
    let lease_at = simulation_time(clock_id)(25_000_000);
    let mut active = ActiveMotion::start(
        ActiveMotionConfig {
            target: PlanarPose::new(MAP, 0.2, 0.0, 0.0).expect("target"),
            max_duration_nanos: 2_000_000_000,
            invocation_id: InvocationId::from_u128(1),
            execution_id: ExecutionId::from_u128(2),
            session_id: SessionId::from_u128(3),
            simulation_clock_id: clock_id,
            lease_heartbeat_at: lease_at,
            lease_checked_at: lease_at,
        },
        new_event_storage(),
    )
    .expect("active execution");
    let (progress, next) = active
        .advance(None, simulation_time(clock_id)(150_000_000))
        .expect("move dispatch");
    assert!(matches!(progress, MotionAdvance::Running(_)));
    active = next.expect("active after dispatch");
    let (progress, next) = active
        .advance(
            Some(MotionInterruption::Cancellation(
                CancellationReason::SessionEnded,
            )),
            simulation_time(clock_id)(150_000_000),
        )
        .expect("session-loss cancellation");
    assert!(matches!(progress, MotionAdvance::Running(_)));
    active = next.expect("fallback recovery");
    let terminal = loop {
        let (progress, next) = active
            .advance(None, simulation_time(clock_id)(150_000_000))
            .expect("fallback cycle");
        match progress {
            MotionAdvance::Running(_) => active = next.expect("active recovery"),
            MotionAdvance::Terminated { outcome, .. } => break outcome,
            MotionAdvance::Completed { .. } => panic!("session loss completed as success"),
        }
    };
    assert!(matches!(
        terminal.receipt.termination(),
        kinetra_core::ExecutionTermination::Cancelled {
            reason: CancellationReason::SessionEnded,
            ..
        }
    ));
    let kinds: Vec<_> = terminal.events[..terminal.event_count]
        .iter()
        .map(|event| event.expect("dense terminal events").kind())
        .collect();
    assert_eq!(kinds.last(), Some(&ExecutionEventKind::Terminal));
    assert!(kinds.contains(&ExecutionEventKind::CancellationRequested));
    assert!(kinds.contains(&ExecutionEventKind::FallbackStarted));
    assert!(kinds.contains(&ExecutionEventKind::FallbackVerified));
    for event in terminal.events[..terminal.event_count].iter().flatten() {
        let decoded = decode_execution_event(
            encode_execution_event(event).expect("supported terminal event"),
        )
        .expect("terminal event round trip");
        assert_eq!(decoded, *event);
    }
    let decoded_receipt = decode_terminal_receipt(encode_terminal_receipt(terminal.receipt))
        .expect("terminal receipt round trip");
    assert_eq!(decoded_receipt, terminal.receipt);
}

#[test]
fn control_clock_watchdog_expires_at_exact_deadline_and_retains_both_clocks() {
    let simulation_clock_id = ClockId::new(1).expect("simulation clock id");
    let control_clock_id = ClockId::new(2).expect("control clock id");
    let control_time = |nanos| {
        Timestamp::from_nanos(
            ClockDomain::new(ClockKind::Monotonic, control_clock_id),
            nanos,
        )
    };
    let mut active = ActiveMotion::start(
        ActiveMotionConfig {
            target: PlanarPose::new(MAP, 0.2, 0.0, 0.0).expect("target"),
            max_duration_nanos: 2_000_000_000,
            invocation_id: InvocationId::from_u128(1),
            execution_id: ExecutionId::from_u128(2),
            session_id: SessionId::from_u128(3),
            simulation_clock_id,
            lease_heartbeat_at: control_time(0),
            lease_checked_at: control_time(0),
        },
        new_event_storage(),
    )
    .expect("cross-clock active execution");
    let admission = active
        .take_pending_events()
        .expect("admission evidence delta");
    assert_eq!(admission.event_count, 8);

    let exact_deadline = control_time(
        u64::try_from(SESSION_HEARTBEAT_TTL.as_nanos())
            .expect("configured heartbeat TTL fits u64 nanoseconds"),
    );
    let (progress, next) = active
        .advance(None, exact_deadline)
        .expect("exact source deadline dispatches watchdog fallback");
    assert!(matches!(progress, MotionAdvance::Running(_)));
    active = next.expect("fallback recovery remains active");
    let terminal = loop {
        let (progress, next) = active
            .advance(None, exact_deadline)
            .expect("fallback recovery cycle");
        match progress {
            MotionAdvance::Running(_) => active = next.expect("active fallback recovery"),
            MotionAdvance::Terminated { outcome, .. } => break outcome,
            MotionAdvance::Completed { .. } => panic!("expired watchdog completed as success"),
        }
    };
    assert!(matches!(
        terminal.receipt.termination(),
        kinetra_core::ExecutionTermination::Cancelled {
            reason: CancellationReason::SessionEnded,
            ..
        }
    ));
    assert!(
        terminal.events[..terminal.event_count]
            .iter()
            .flatten()
            .any(|event| {
                matches!(
                    event.payload(),
                    ExecutionEventPayload::WatchdogExpired {
                        detected_at,
                        handled_at,
                        ..
                    } if detected_at == exact_deadline
                        && handled_at.domain().kind() == ClockKind::Simulation
                        && handled_at.domain().id() == simulation_clock_id
                )
            })
    );
    kinetra_runtime::CausalReplay::replay(
        ExecutionId::from_u128(2),
        terminal.events[..terminal.event_count].iter().flatten(),
        None,
    )
    .expect("cross-clock worker watchdog history replays");
}

#[test]
fn renewal_flood_preserves_local_history_and_stationary_recording_failure() {
    let mut config = failure_config(1.0);
    let control_clock = ClockDomain::monotonic(2).expect("clock");
    config.lease_heartbeat_at = Timestamp::from_nanos(control_clock, 0);
    config.lease_checked_at = config.lease_heartbeat_at;
    let mut active = ActiveMotion::start(config, new_event_storage()).expect("active");
    active.take_pending_events().expect("admission delivered");
    for index in 1..=100 {
        active
            .heartbeat(
                config.session_id,
                Timestamp::from_nanos(control_clock, index),
            )
            .expect("bounded renewal ingress");
    }
    assert_eq!(
        active.control.orchestrator().event_count(),
        retention_watermark(64)
    );
    let retained_lease = active.control_lease;
    assert!(
        active
            .heartbeat(config.session_id, Timestamp::from_nanos(control_clock, 101))
            .expect("tail is protected")
            .is_none()
    );
    assert_eq!(
        active.control_lease, retained_lease,
        "unrecorded ingress cannot renew authority"
    );
    let terminal = loop {
        let (progress, next) = active
            .advance(None, Timestamp::from_nanos(control_clock, 102))
            .expect("reserved terminal recording remains available");
        match progress {
            MotionAdvance::Running(_) => active = next.expect("continuation"),
            MotionAdvance::Terminated { outcome, .. } => break outcome,
            MotionAdvance::Completed { .. } => panic!("recording pressure cannot become success"),
        }
    };
    assert!(terminal.event_count <= 64);
    assert!(matches!(
        terminal.receipt.termination(),
        kinetra_core::ExecutionTermination::Failed {
            stage: kinetra_core::ExecutionStage::Recording,
            reason: kinetra_core::ExecutionFailureReason::RecordingDegraded,
            ..
        }
    ));
    let events: Vec<_> = terminal.events[..terminal.event_count]
        .iter()
        .flatten()
        .collect();
    assert_eq!(events.len(), terminal.event_count);
    for (sequence, event) in events.iter().enumerate() {
        assert_eq!(
            event.sequence().get(),
            u64::try_from(sequence).expect("bounded")
        );
        assert_eq!(
            decode_execution_event(encode_execution_event(event).expect("wire")).expect("decode"),
            **event
        );
    }
    assert!(
        events.iter().any(|event| matches!(event.payload(),
        ExecutionEventPayload::Observed { observation } if observation.velocity().is_stationary()))
    );
    assert!(
        events
            .iter()
            .any(|event| event.kind() == ExecutionEventKind::FallbackVerified)
    );
    let replay =
        kinetra_runtime::CausalReplay::replay(config.execution_id, events.iter().copied(), None)
            .expect("complete acquisition/action/Stop/terminal history");
    assert_eq!(replay.phase(), kinetra_runtime::ReplayPhase::Terminal);
}

#[test]
fn cross_clock_watchdog_stop_is_verified_in_all_normal_motion_phases() {
    for phase in 0..4 {
        let mut config = failure_config(0.2);
        let source_clock = ClockDomain::monotonic(2).expect("source clock");
        let source_time = |nanos| Timestamp::from_nanos(source_clock, nanos);
        config.lease_heartbeat_at = source_time(0);
        config.lease_checked_at = source_time(0);
        let mut active = ActiveMotion::start(config, new_event_storage()).expect("admission");
        active.take_pending_events().expect("initial evidence");
        let advances = match phase {
            0 => 0,
            1 => 1,
            2 => 2,
            _ => 32,
        };
        for _ in 0..advances {
            if phase == 3 && active.control.phase() == MotionExecutionPhase::AwaitingVerification {
                break;
            }
            let (progress, next) = active.advance(None, source_time(0)).expect("normal phase");
            assert!(matches!(progress, MotionAdvance::Running(_)));
            active = next.expect("active normal phase");
        }
        if phase == 3 {
            assert_eq!(
                active.control.phase(),
                MotionExecutionPhase::AwaitingVerification
            );
        }
        let expired_at = active.control_lease.valid_until();
        let (progress, next) = active
            .advance(None, expired_at)
            .expect("source-clock expiry Stop");
        assert!(matches!(progress, MotionAdvance::Running(_)));
        active = next.expect("stop recovery");
        let lease = active.control_lease;
        let before_expiry = source_time(expired_at.as_nanos() - 1);
        assert!(
            active
                .heartbeat(config.session_id, before_expiry)
                .expect("late queued renewal is ignored during irrevocable Stop")
                .is_none()
        );
        assert_eq!(active.control_lease, lease);
        let terminal = loop {
            let (progress, next) = active
                .advance(None, expired_at)
                .expect("physical Stop verification");
            match progress {
                MotionAdvance::Running(_) => active = next.expect("continuation"),
                MotionAdvance::Terminated { outcome, .. } => break outcome,
                MotionAdvance::Completed { .. } => panic!("expiry cannot claim success"),
            }
        };
        let retained: Vec<_> = terminal.events[..terminal.event_count]
            .iter()
            .flatten()
            .map(|event| kinetra_platform::process::RetainedExecutionEvent {
                event: decode_execution_event(encode_execution_event(event).expect("wire"))
                    .expect("decode independent event"),
            })
            .collect();
        kinetra_platform::process::validate_watchdog_motion_evidence(
            &retained,
            config.invocation_id,
            config.execution_id,
            config.target,
            terminal.receipt,
        )
        .expect("complete parent profile joins exact source expiry and stationary Stop");
        let replay = kinetra_runtime::CausalReplay::replay(
            config.execution_id,
            retained.iter().map(|entry| &entry.event),
            None,
        )
        .expect("independent causal replay");
        assert_eq!(replay.phase(), kinetra_runtime::ReplayPhase::Terminal);
        assert_watchdog_profile_mutations(&retained, config, terminal.receipt);
        let encoded = encode_terminal_receipt(terminal.receipt);
        assert_eq!(
            decode_terminal_receipt(encoded).expect("wire terminal"),
            terminal.receipt
        );
    }
}

fn assert_watchdog_profile_mutations(
    retained: &[kinetra_platform::process::RetainedExecutionEvent],
    config: ActiveMotionConfig,
    receipt: kinetra_core::ExecutionTerminalReceipt,
) {
    let check = |events: &[kinetra_platform::process::RetainedExecutionEvent]| {
        kinetra_platform::process::validate_watchdog_motion_evidence(
            events,
            config.invocation_id,
            config.execution_id,
            config.target,
            receipt,
        )
    };
    for removed in 0..retained.len() {
        if retained[removed].event.kind() == ExecutionEventKind::WatchdogHeartbeat
            || (retained[removed].event.kind() == ExecutionEventKind::Observed
                && retained[removed + 1..]
                    .iter()
                    .any(|entry| entry.event.kind() == ExecutionEventKind::WatchdogExpired))
        {
            // A normal dispatch may still be awaiting observation at expiry.
            // The fallback's observation remains mandatory.
            continue;
        }
        let mut missing = retained.to_vec();
        missing.remove(removed);
        for (sequence, entry) in missing.iter_mut().enumerate() {
            let old = entry.event;
            entry.event = kinetra_core::ExecutionEvent::new(
                old.event_id(),
                old.episode_id(),
                old.execution_id(),
                kinetra_core::EventSequence::new(u64::try_from(sequence).expect("bounded")),
                old.recorded_at(),
                old.payload(),
            )
            .expect("resequenced corruption");
        }
        assert!(
            check(&missing).is_err(),
            "missing {:?} cannot prove Stop",
            retained[removed].event.kind()
        );
    }
    let index = retained
        .iter()
        .position(|entry| entry.event.kind() == ExecutionEventKind::WatchdogExpired)
        .expect("expiry");
    let old = retained[index].event;
    let ExecutionEventPayload::WatchdogExpired {
        session_id,
        valid_until,
        detected_at,
        handled_at,
    } = old.payload()
    else {
        panic!("expiry");
    };
    for payload in [
        ExecutionEventPayload::WatchdogExpired {
            session_id: SessionId::from_u128(999),
            valid_until,
            detected_at,
            handled_at,
        },
        ExecutionEventPayload::WatchdogExpired {
            session_id,
            valid_until: valid_until
                .checked_add(Duration::from_nanos(1))
                .expect("deadline"),
            detected_at: detected_at
                .checked_add(Duration::from_nanos(1))
                .expect("time"),
            handled_at,
        },
        ExecutionEventPayload::WatchdogExpired {
            session_id,
            valid_until: Timestamp::from_nanos(
                ClockDomain::monotonic(99).expect("clock"),
                valid_until.as_nanos(),
            ),
            detected_at: Timestamp::from_nanos(
                ClockDomain::monotonic(99).expect("clock"),
                detected_at.as_nanos(),
            ),
            handled_at,
        },
    ] {
        let mut forged = retained.to_vec();
        forged[index].event = kinetra_core::ExecutionEvent::new(
            old.event_id(),
            old.episode_id(),
            old.execution_id(),
            old.sequence(),
            old.recorded_at(),
            payload,
        )
        .expect("structurally coherent forged claim");
        assert!(
            check(&forged).is_err(),
            "session/deadline/source clock must match the retained lease"
        );
    }
}

#[test]
fn delayed_transport_pressure_preserves_locally_started_recording_stop() {
    let mut config = failure_config(1.0);
    let source = ClockDomain::monotonic(2).expect("source clock");
    config.lease_heartbeat_at = Timestamp::from_nanos(source, 0);
    config.lease_checked_at = Timestamp::from_nanos(source, 2);
    let mut active = ActiveMotion::start(config, new_event_storage()).expect("admission");
    active.take_pending_events().expect("admission evidence");
    active
        .heartbeat(config.session_id, Timestamp::from_nanos(source, 1))
        .expect("one retained renewal");
    // Six measured cycles plus one renewal cross the local retention watermark.
    for _ in 0..12 {
        let (progress, next) = active
            .advance(None, config.lease_checked_at)
            .expect("normal physical cycle");
        assert!(matches!(progress, MotionAdvance::Running(_)));
        active = next.expect("normal continuation");
    }
    assert_eq!(active.control.orchestrator().event_count(), 45);
    let (progress, next) = active
        .advance(None, config.lease_checked_at)
        .expect("local pressure dispatches Stop");
    assert!(matches!(progress, MotionAdvance::Running(_)));
    active = next.expect("Stop awaiting observation");
    assert!(active.control.orchestrator().fallback_active());
    // The transport watermark notification arrives one cycle later, as in the
    // retained macOS failure. It must not replace the already permitted Stop.
    let (progress, next) = active
        .advance(
            Some(MotionInterruption::RecordingDegraded),
            config.lease_checked_at,
        )
        .expect("delayed pressure preserves recovery");
    let mut progress = progress;
    let mut next = next;
    let terminal = loop {
        match progress {
            MotionAdvance::Terminated { outcome, .. } => break outcome,
            MotionAdvance::Completed { .. } => panic!("recording pressure cannot succeed"),
            MotionAdvance::Running(_) => {
                (progress, next) = next
                    .expect("fallback continuation")
                    .advance(None, config.lease_checked_at)
                    .expect("measured Stop settlement");
            }
        }
    };
    let events: Vec<_> = terminal.events[..terminal.event_count]
        .iter()
        .flatten()
        .collect();
    assert_eq!(
        events
            .iter()
            .filter(|e| e.kind() == ExecutionEventKind::RecordingDegraded)
            .count(),
        1
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| e.kind() == ExecutionEventKind::FallbackStarted)
            .count(),
        1
    );
    assert!(
        matches!(terminal.receipt.termination(), kinetra_core::ExecutionTermination::Failed {
        stage: kinetra_core::ExecutionStage::Recording,
        reason: kinetra_core::ExecutionFailureReason::RecordingDegraded,
        occurred_at,
    } if occurred_at.as_nanos() == 1_950_000_000)
    );
    let retained: Vec<_> = events
        .iter()
        .map(|event| kinetra_platform::process::RetainedExecutionEvent {
            event: decode_execution_event(encode_execution_event(event).expect("wire"))
                .expect("decode"),
        })
        .collect();
    kinetra_runtime::CausalReplay::replay(
        config.execution_id,
        retained.iter().map(|e| &e.event),
        None,
    )
    .expect("original Stop causal history");
    kinetra_platform::process::validate_recording_failure_motion_evidence(
        &retained,
        config.invocation_id,
        config.execution_id,
        config.target,
        terminal.receipt,
    )
    .expect("unchanged strict parent predicate accepts the original Stop");
}

#[test]
fn recording_pressure_after_ack_preserves_parent_verified_stop() {
    let mut config = failure_config(1.0);
    config.lease_heartbeat_at =
        Timestamp::from_nanos(ClockDomain::monotonic(2).expect("source clock"), 0);
    config.lease_checked_at = config.lease_heartbeat_at;
    let mut active = ActiveMotion::start(config, new_event_storage()).expect("admission");
    active.take_pending_events().expect("admission evidence");
    let (progress, next) = active
        .advance(None, config.lease_checked_at)
        .expect("normal dispatch");
    assert!(matches!(progress, MotionAdvance::Running(_)));
    active = next.expect("normal command awaiting acquisition");
    assert_eq!(
        active.control.phase(),
        MotionExecutionPhase::AwaitingObservation
    );
    let (progress, next) = active
        .advance(
            Some(MotionInterruption::RecordingDegraded),
            config.lease_checked_at,
        )
        .expect("recording pressure dispatches Stop without waiting for normal observation");
    assert!(matches!(progress, MotionAdvance::Running(_)));
    active = next.expect("fallback recovery");
    let terminal = loop {
        let (progress, next) = active
            .advance(None, config.lease_checked_at)
            .expect("Stop recovery");
        match progress {
            MotionAdvance::Running(_) => active = next.expect("continuation"),
            MotionAdvance::Terminated { outcome, .. } => break outcome,
            MotionAdvance::Completed { .. } => panic!("recording failure cannot succeed"),
        }
    };
    let retained: Vec<_> = terminal.events[..terminal.event_count]
        .iter()
        .flatten()
        .map(|event| kinetra_platform::process::RetainedExecutionEvent {
            event: decode_execution_event(encode_execution_event(event).expect("wire"))
                .expect("decode"),
        })
        .collect();
    kinetra_runtime::CausalReplay::replay(
        config.execution_id,
        retained.iter().map(|entry| &entry.event),
        None,
    )
    .expect("actual owner causal history");
    kinetra_platform::process::validate_recording_failure_motion_evidence(
        &retained,
        config.invocation_id,
        config.execution_id,
        config.target,
        terminal.receipt,
    )
    .expect("same complete parent predicate");
    assert_recording_partial_missing_evidence_is_rejected(&retained, config, terminal.receipt);
    assert_recording_partial_forged_permit_use_is_rejected(&retained, config, terminal.receipt);
}

fn assert_recording_partial_missing_evidence_is_rejected(
    retained: &[kinetra_platform::process::RetainedExecutionEvent],
    config: ActiveMotionConfig,
    receipt: kinetra_core::ExecutionTerminalReceipt,
) {
    for removed in 0..retained.len() {
        let mut missing = retained.to_vec();
        missing.remove(removed);
        for (sequence, entry) in missing.iter_mut().enumerate() {
            let old = entry.event;
            entry.event = kinetra_core::ExecutionEvent::new(
                old.event_id(),
                old.episode_id(),
                old.execution_id(),
                kinetra_core::EventSequence::new(sequence as u64),
                old.recorded_at(),
                old.payload(),
            )
            .expect("coherent resequenced corruption");
        }
        assert!(
            kinetra_platform::process::validate_recording_failure_motion_evidence(
                &missing,
                config.invocation_id,
                config.execution_id,
                config.target,
                receipt
            )
            .is_err(),
            "missing {:?} cannot prove the interrupted command and Stop",
            retained[removed].event.kind()
        );
    }
}

fn assert_recording_partial_forged_permit_use_is_rejected(
    retained: &[kinetra_platform::process::RetainedExecutionEvent],
    config: ActiveMotionConfig,
    receipt: kinetra_core::ExecutionTerminalReceipt,
) {
    for (index, entry) in retained.iter().enumerate() {
        let ExecutionEventPayload::PermitUsed {
            evidence,
            remaining_uses,
        } = entry.event.payload()
        else {
            continue;
        };
        let mut forged = retained.to_vec();
        let old = entry.event;
        forged[index].event = kinetra_core::ExecutionEvent::new(
            old.event_id(),
            old.episode_id(),
            old.execution_id(),
            old.sequence(),
            old.recorded_at(),
            ExecutionEventPayload::PermitUsed {
                evidence,
                remaining_uses: remaining_uses + 1,
            },
        )
        .expect("typed but forged permit accounting");
        assert!(
            kinetra_platform::process::validate_recording_failure_motion_evidence(
                &forged,
                config.invocation_id,
                config.execution_id,
                config.target,
                receipt
            )
            .is_err(),
            "both unfinished normal dispatch and Stop consume their exact permit use"
        );
    }
}
