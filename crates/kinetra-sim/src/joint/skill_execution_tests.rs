use super::tests::{DEVICE, flight_verifier, sim, time};
use kinetra_core::*;
use kinetra_runtime::*;
use std::time::Duration;

struct Fixture {
    request: JointSkillRequest,
    registry: CapabilityRegistry,
    authority: AuthorityGrant,
    state: JointState,
    config: JointPreparationConfig,
}
fn fixture(target: f64) -> Fixture {
    let capability = CapabilityId::from_u128(4);
    let mut registry = CapabilityRegistry::new(RegistryCapacity::new(1).expect("capacity"));
    let descriptor = CapabilityDescriptor::new(
        capability,
        DEVICE,
        LifecycleState::Running,
        OperatingMode::Autonomous,
        true,
    );
    let availability = descriptor
        .evaluate(
            CapabilityEvidence::new(
                Health::new(HealthStatus::Healthy, time(0)),
                LifecycleState::Running,
                OperatingMode::Autonomous,
                Some(ConfigurationRevision::new(1)),
                time(500),
            )
            .expect("evidence"),
            time(0),
        )
        .expect("availability");
    registry.register(descriptor).expect("registration");
    let revision = SkillRevision::new(1).expect("revision");
    let skill_id = SkillId::from_u128(10);
    let skill = JointSkill::new(
        SkillDescriptor::new(
            skill_id,
            revision,
            &[capability],
            SkillRequirementLimit::new(1).expect("limit"),
            CancellationSupport::Supported,
        )
        .expect("skill"),
    );
    let session = SessionId::from_u128(44);
    let context = SkillContext::new(
        InvocationId::from_u128(9),
        ExecutionId::from_u128(6),
        IntentId::from_u128(7),
        skill_id,
        revision,
        PrincipalId::from_u128(3),
        session,
        capability,
        time(0),
        time(200),
        availability,
    )
    .expect("context");
    let proposal = skill
        .propose(&JointAngle::new(target).expect("target"), context)
        .expect("proposal");
    let request = JointSkillRequest::from_proposal(
        proposal,
        &registry,
        SessionLease::new(session, time(0), time(300)).expect("lease"),
        time(0),
    )
    .expect("request");
    let authority = grant(PrincipalId::from_u128(3), time(500));
    let state = JointState::new(
        sim().observe().expect("feedback"),
        StateSourceId::from_u128(5),
        StateVersion::new(1),
        time(500),
    )
    .expect("state");
    let config = JointPreparationConfig::new(
        JointSafetyRuntime::new(
            DEVICE,
            flight_verifier().limits(),
            Duration::from_millis(100),
            SafetyRuleId::from_u128(8),
        )
        .expect("safety"),
        flight_verifier(),
        ActionId::from_u128(10),
        ActionId::from_u128(11),
        Duration::from_millis(20),
    )
    .expect("configuration");
    Fixture {
        request,
        registry,
        authority,
        state,
        config,
    }
}
fn grant(principal: PrincipalId, until: Timestamp) -> AuthorityGrant {
    AuthorityDecision::Allow {
        evaluation: AuthorityEvaluation::new(
            AuthorityId::from_u128(2),
            principal,
            CapabilityId::from_u128(4),
            DEVICE,
            time(0),
            until,
        )
        .expect("authority"),
    }
    .into_grant()
    .expect("grant")
}

#[test]
fn unified_execution_drives_original_skill_target_and_only_issues_success_after_settlement() {
    for target in [-0.025, 0.025] {
        let (mut device, mut execution) = started(target);
        assert_eq!(
            execution.primary().evidence().validity().expires_at(),
            time(100)
        );
        assert_eq!(
            execution.primary().evidence().validity().use_limit().get(),
            1
        );
        assert!(execution.successful_receipt(time(0)).is_err());
        reach_target(&mut device, &mut execution);
        assert!(matches!(
            execution.supervise(&mut device).expect("automatic Stop"),
            JointWatchdogStatus::Stopping(_)
        ));
        assert!(execution.successful_receipt(time(99)).is_err());
        verify_stop(&mut device, &mut execution);
        assert!(
            execution.successful_receipt(time(99)).is_err(),
            "physical receipt alone is not settled task success"
        );
        assert_eq!(
            execution.supervise(&mut device).expect("completion"),
            JointWatchdogStatus::Completed
        );
        let receipt = execution
            .successful_receipt(time(100))
            .expect("successful task receipt");
        assert_eq!(
            receipt.action_evidence().subject().intent_id(),
            execution.request().proposal().intent_id()
        );
        assert_eq!(
            receipt.verification().goal(),
            JointVerificationGoal::Arrive(JointAngle::new(target).expect("unchanged goal"))
        );
        device.advance_to(time(600)).expect("late owner tick");
        assert_eq!(
            execution.supervise(&mut device).expect("settled"),
            JointWatchdogStatus::Completed
        );
        assert!(execution.successful_receipt(time(600)).is_ok());
    }
}

fn started(target: f64) -> (super::SimJoint, JointExecution) {
    let f = fixture(target);
    let prepared = PreparedJointExecution::prepare(
        f.request,
        &f.registry,
        f.authority,
        f.state,
        time(0),
        f.config,
    )
    .expect("prepared");
    assert_eq!(prepared.request().proposal(), f.request.proposal());
    let mut device = sim();
    let execution = JointExecution::start(prepared, &mut device).expect("bound goal admission");
    (device, execution)
}
fn feedback(device: &super::SimJoint, version: u64) -> JointState {
    JointState::new(
        device.observe().expect("state"),
        StateSourceId::from_u128(5),
        StateVersion::new(version),
        time(150),
    )
    .expect("feedback")
}
fn reach_target(device: &mut super::SimJoint, execution: &mut JointExecution) {
    device.advance_to(time(0)).expect("write");
    execution.route_one(device).expect("primary ACK");
    device.advance_to(time(99)).expect("near target");
    execution
        .observe(device, feedback(device, 2))
        .expect("moving target proof");
}
fn verify_stop(device: &mut super::SimJoint, execution: &mut JointExecution) {
    device.advance_to(time(99)).expect("independent Stop write");
    execution.route_one(device).expect("Stop ACK");
    execution
        .observe(device, feedback(device, 3))
        .expect("stationary target proof");
}

#[test]
fn unified_execution_never_promotes_cancelled_physical_stop_receipt_to_task_success() {
    let (mut device, mut execution) = started(0.025);
    reach_target(&mut device, &mut execution);
    execution
        .supervise(&mut device)
        .expect("normal Stop starts");
    execution
        .cancel(
            &mut device,
            SessionId::from_u128(44),
            CancellationReason::CallerRequested,
        )
        .expect("cancel");
    verify_stop(&mut device, &mut execution);
    assert!(
        execution.stop().expect("Stop").receipt(time(99)).is_ok(),
        "physical Stop is verified"
    );
    assert_eq!(
        execution.supervise(&mut device).expect("cancelled stop"),
        JointWatchdogStatus::Stopped
    );
    assert!(matches!(
        execution.successful_receipt(time(100)),
        Err(JointExecutionError::NotCompleted(
            JointWatchdogStatus::Stopped
        ))
    ));
    assert!(matches!(
        execution.cause(),
        Some(JointWatchdogCause::Cancelled { .. })
    ));
    assert!(
        execution
            .renew(SessionId::from_u128(44), time(100), time(400))
            .is_err()
    );
}

#[test]
fn unified_execution_handles_already_at_target_without_fabricating_a_second_stop() {
    let (mut device, mut execution) = started(0.0);
    device.advance_to(time(1)).expect("primary Stop write");
    execution.route_one(&mut device).expect("ACK");
    execution
        .observe(&device, feedback(&device, 2))
        .expect("stationary arrival");
    assert_eq!(
        execution
            .supervise(&mut device)
            .expect("completed primary Stop"),
        JointWatchdogStatus::Completed
    );
    assert!(execution.stop().is_none());
    assert!(execution.successful_receipt(time(2)).is_ok());
    assert!(device.poll_completion().expect("one action").is_none());
}

#[test]
fn unified_execution_rejects_foreign_observation_owner_and_expired_start_without_writes() {
    let (_device, mut execution) = started(0.025);
    let foreign = super::SimJoint::new(
        DeviceId::from_u128(99),
        flight_verifier().limits(),
        JointAngle::ZERO,
        time(0),
        Duration::from_millis(200),
    )
    .expect("foreign device");
    assert!(matches!(
        execution.observe(&foreign, feedback(&foreign, 2)),
        Err(JointExecutionError::DeviceMismatch)
    ));
    assert!(execution.successful_receipt(time(0)).is_err());
    let f = fixture(0.025);
    let prepared = PreparedJointExecution::prepare(
        f.request,
        &f.registry,
        f.authority,
        f.state,
        time(0),
        f.config,
    )
    .expect("prepared");
    let mut late = sim();
    late.advance_to(time(100))
        .expect("primary validity expired");
    assert!(JointExecution::start(prepared, &mut late).is_err());
    late.advance_to(time(101)).expect("no accepted work");
    assert!(late.poll_completion().expect("no ACK").is_none());
    assert_eq!(
        late.observe().expect("stationary").velocity(),
        JointVelocity::ZERO
    );
}

#[test]
fn preparation_rejects_wrong_authority_insufficient_stop_reserve_and_unsafe_target() {
    let f = fixture(0.025);
    assert!(matches!(
        PreparedJointExecution::prepare(
            f.request,
            &f.registry,
            grant(PrincipalId::from_u128(99), time(500)),
            f.state,
            time(0),
            f.config
        ),
        Err(JointPreparationError::AuthorityScope)
    ));
    assert!(matches!(
        PreparedJointExecution::prepare(
            f.request,
            &f.registry,
            grant(PrincipalId::from_u128(3), time(100)),
            f.state,
            time(0),
            f.config
        ),
        Err(JointPreparationError::Permit(_))
    ));
    assert!(matches!(
        PreparedJointExecution::prepare(
            f.request,
            &f.registry,
            f.authority,
            f.state,
            time(200),
            f.config
        ),
        Err(JointPreparationError::Request(_))
    ));
    let unsafe_target = fixture(2.0);
    assert!(matches!(
        PreparedJointExecution::prepare(
            unsafe_target.request,
            &unsafe_target.registry,
            unsafe_target.authority,
            unsafe_target.state,
            time(0),
            unsafe_target.config
        ),
        Err(JointPreparationError::Intent(_))
    ));
}

#[test]
fn preparation_rejects_rebound_capability_and_conflicting_configuration() {
    let f = fixture(0.025);
    let mut rebound = CapabilityRegistry::new(RegistryCapacity::new(1).expect("capacity"));
    rebound
        .register(CapabilityDescriptor::new(
            CapabilityId::from_u128(4),
            DeviceId::from_u128(99),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            true,
        ))
        .expect("replacement registry");
    assert!(matches!(
        PreparedJointExecution::prepare(
            f.request,
            &rebound,
            f.authority,
            f.state,
            time(0),
            f.config
        ),
        Err(JointPreparationError::AuthorityScope)
    ));
    let safety = JointSafetyRuntime::new(
        DEVICE,
        flight_verifier().limits(),
        Duration::from_millis(100),
        SafetyRuleId::from_u128(8),
    )
    .expect("safety");
    assert!(matches!(
        JointPreparationConfig::new(
            safety,
            flight_verifier(),
            ActionId::from_u128(10),
            ActionId::from_u128(10),
            Duration::from_millis(20)
        ),
        Err(JointPreparationError::Configuration)
    ));
    let other = JointVerifier::new(
        DeviceId::from_u128(99),
        flight_verifier().limits(),
        JointAngle::ZERO,
        JointVelocity::ZERO,
    )
    .expect("other device");
    assert!(matches!(
        JointPreparationConfig::new(
            safety,
            other,
            ActionId::from_u128(10),
            ActionId::from_u128(11),
            Duration::from_millis(20)
        ),
        Err(JointPreparationError::Configuration)
    ));
}

#[test]
fn preparation_record_preserves_independent_stop_authorization_through_execution() {
    for cancelled in [false, true] {
        let fixture = fixture(0.025);
        let prepared = PreparedJointExecution::prepare(
            fixture.request,
            &fixture.registry,
            fixture.authority,
            fixture.state,
            time(0),
            fixture.config,
        )
        .expect("preparation");
        let evidence = prepared.evidence();
        assert_eq!(evidence.request().proposal(), fixture.request.proposal());
        assert_eq!(evidence.authority(), fixture.authority.evaluation());
        assert_eq!(evidence.state(), fixture.state);
        assert_eq!(evidence.prepared_at(), time(0));
        assert_eq!(evidence.stop_budget(), Duration::from_millis(20));
        assert_eq!(evidence.verifier(), flight_verifier());
        assert_eq!(evidence.safety().maximum_hold(), Duration::from_millis(100));
        assert_eq!(
            evidence
                .safety()
                .policy_action(
                    evidence.state(),
                    evidence.prepared_at(),
                    *evidence.request().proposal().intent()
                )
                .expect("recompute candidate"),
            evidence.primary().action()
        );
        assert_eq!(evidence.primary().dispatch_before(), time(100));
        assert_eq!(evidence.stop().dispatch_before(), time(320));
        assert_eq!(evidence.stop().action(), JointAction::Stop);
        assert_eq!(
            evidence.stop_reservation(),
            ExecutionEventPayload::JointStopReserved {
                primary_action_id: evidence.primary().permit().action_id(),
                stop: evidence.stop(),
            }
        );
        assert_ne!(
            evidence.primary().permit().action_id(),
            evidence.stop().permit().action_id()
        );
        assert_eq!(
            evidence.primary().permit().subject(),
            evidence.stop().permit().subject()
        );
        assert_eq!(evidence.primary().permit().used_at(), time(0));
        assert_eq!(evidence.stop().permit().used_at(), time(0));
        assert_eq!(evidence.stop().permit().validity().use_limit().get(), 1);
        let mut device = sim();
        let mut execution = JointExecution::start(prepared, &mut device).expect("admission");
        assert_eq!(execution.primary().command_evidence(), evidence.primary());
        assert!(
            execution.stop().is_none(),
            "reserved does not mean submitted"
        );
        if cancelled {
            execution
                .cancel(
                    &mut device,
                    fixture.request.lease().session_id(),
                    CancellationReason::CallerRequested,
                )
                .expect("cancel");
        } else {
            reach_target(&mut device, &mut execution);
            execution.supervise(&mut device).expect("arrival Stop");
        }
        assert_eq!(
            execution.stop().expect("submitted Stop").command_evidence(),
            evidence.stop()
        );
        assert_eq!(execution.arrival_stop_submission().is_some(), !cancelled);
        if let Some(ExecutionEventPayload::JointArrivalStopAdmitted {
            primary_action_id,
            stop_action_id,
            selected_at,
            submitted_at,
            complete_before,
        }) = execution.arrival_stop_submission()
        {
            assert!(submitted_at.checked_duration_since(selected_at).is_ok());
            assert_eq!(primary_action_id, evidence.primary().permit().action_id());
            assert_eq!(stop_action_id, evidence.stop().permit().action_id());
            assert_eq!(submitted_at, execution.stop().expect("stop").submitted_at());
            assert_eq!(complete_before, execution.stop().expect("stop").deadline());
        }
        assert_eq!(execution.preparation().stop(), evidence.stop());
        assert_eq!(execution.preparation().primary(), evidence.primary());
        assert_eq!(execution.preparation().state(), fixture.state);
        assert_eq!(execution.preparation().prepared_at(), time(0));
    }
}

#[test]
fn preparation_events_preserve_real_preissued_authority_and_replay_without_device_access() {
    for at in [0, 10] {
        let f = fixture(0.025);
        let prepared = PreparedJointExecution::prepare(
            f.request,
            &f.registry,
            f.authority,
            f.state,
            time(at),
            f.config,
        )
        .expect("real trusted preparation");
        let evidence = prepared.evidence();
        let events = evidence.events(PolicyId::from_u128(12));
        assert_eq!(events.len(), 13);
        let mut recorder = BoundedEventRecorder::new(
            EpisodeId::from_u128(50),
            EventBufferCapacity::new(13).expect("capacity"),
        );
        let batch = events
            .enumerate()
            .map(|(index, payload)| {
                ExecutionEvent::new(
                    EventId::from_u128(index as u128),
                    recorder.episode_id(),
                    f.request.proposal().execution_id(),
                    EventSequence::new(index as u64),
                    time(at),
                    payload,
                )
                .expect("original evidence times remain intact")
            })
            .collect::<Vec<_>>();
        recorder
            .record_batch(&batch)
            .expect("whole preparation append");
        assert_eq!(batch[4].evidence_at(), time(0));
        assert_eq!(batch[3].evidence_at(), time(at));
        assert_eq!(*batch[12].payload_ref(), evidence.stop_reservation());
        let summary = CausalReplay::replay_joint_with_timing(
            f.request.proposal().execution_id(),
            recorder.events(),
            recorder.loss(),
            JointReplayConfig::new(
                flight_verifier(),
                Duration::from_millis(100),
                Duration::from_millis(20),
            )
            .expect("timing"),
        )
        .expect("generated preparation is a valid prefix, not task success");
        assert_eq!(summary.phase(), ReplayPhase::PermitUsed);
    }
}

#[test]
fn generated_preparation_joins_real_two_command_arrival_and_replays_success() {
    let (mut device, mut execution) = started(0.025);
    let mut recorder = BoundedEventRecorder::new(
        EpisodeId::from_u128(50),
        EventBufferCapacity::new(21).expect("capacity"),
    );
    let execution_id = execution.request().proposal().execution_id();
    for payload in execution.preparation().events(PolicyId::from_u128(12)) {
        append_joint_event(&mut recorder, execution_id, time(0), &payload);
    }
    reach_target(&mut device, &mut execution);
    append_joint_flight(&mut recorder, execution_id, execution.primary(), time(99));
    execution
        .supervise(&mut device)
        .expect("arrival Stop admitted");
    append_joint_event(
        &mut recorder,
        execution_id,
        time(99),
        &execution
            .arrival_stop_submission()
            .expect("accepted arrival Stop"),
    );
    verify_stop(&mut device, &mut execution);
    let stop = execution.stop().expect("independent Stop");
    append_joint_flight(&mut recorder, execution_id, stop, time(99));
    let proof = stop.verification().expect("verified stationary target");
    execution.supervise(&mut device).expect("settlement");
    execution
        .successful_receipt(time(99))
        .expect("actual task success");
    append_joint_event(
        &mut recorder,
        execution_id,
        time(99),
        &ExecutionEventPayload::VerificationCompleted {
            conclusion: proof.conclusion(),
            verified_at: proof.verified_at(),
        },
    );
    let summary = CausalReplay::replay_joint_with_timing(
        execution_id,
        recorder.events(),
        recorder.loss(),
        JointReplayConfig::new(
            flight_verifier(),
            Duration::from_millis(100),
            Duration::from_millis(20),
        )
        .expect("independent timing contract"),
    )
    .expect("replay of actual trusted execution");
    assert_eq!(summary.phase(), ReplayPhase::Completed);
    assert_eq!(summary.events_replayed(), 19);
}

fn append_joint_event(
    recorder: &mut BoundedEventRecorder,
    execution: ExecutionId,
    at: Timestamp,
    payload: &ExecutionEventPayload,
) {
    let id = EventId::from_u128(recorder.next_sequence().expect("space").get().into());
    recorder
        .record(id, execution, at, *payload)
        .expect("coherent transition");
}

fn append_joint_flight(
    recorder: &mut BoundedEventRecorder,
    execution: ExecutionId,
    flight: &JointCommandFlight,
    at: Timestamp,
) {
    let Some(JointDeviceCompletion::Acknowledged(acknowledgement)) = flight.completion() else {
        panic!("real device ACK required");
    };
    for payload in [
        ExecutionEventPayload::JointCompletionReceived {
            completion: JointDeviceCompletion::Acknowledged(acknowledgement),
            received_at: flight.completion_received_at().expect("received"),
        },
        ExecutionEventPayload::JointObservationChecked {
            state: flight.verification().expect("feedback").state(),
            checked_at: kinetra_core::VerificationEvidence::verified_at(
                &flight.verification().expect("proof"),
            ),
        },
    ] {
        append_joint_event(recorder, execution, at, &payload);
    }
}

pub(super) fn prepared_recording(target: f64) -> PreparedJointExecution {
    let f = fixture(target);
    PreparedJointExecution::prepare(
        f.request,
        &f.registry,
        f.authority,
        f.state,
        time(0),
        f.config.with_stop_reservation_until(time(400)),
    )
    .expect("reserved renewal horizon")
}

fn recorded(target: f64, capacity: usize) -> (super::SimJoint, JointExecution) {
    let prepared = prepared_recording(target);
    let mut device = sim();
    let execution = JointExecution::start_recorded(
        prepared,
        &mut device,
        EpisodeId::from_u128(88),
        EventBufferCapacity::new(capacity).expect("capacity"),
        PolicyId::from_u128(12),
    )
    .expect("recorded admission");
    (device, execution)
}

#[test]
fn automatic_joint_recording_captures_renewals_delayed_acks_and_repeated_feedback() {
    let (mut device, mut execution) = recorded(0.025, 24);
    device
        .advance_to(time(0))
        .expect("primary physically written");
    device
        .advance_to(time(1))
        .expect("heartbeat before delayed ACK routing");
    execution
        .renew(SessionId::from_u128(44), time(1), time(310))
        .expect("first renewal");
    device.advance_to(time(2)).expect("second heartbeat time");
    execution
        .renew(SessionId::from_u128(44), time(2), time(320))
        .expect("second renewal");
    device.advance_to(time(2)).expect("actual routing time");
    execution.route_one(&mut device).expect("deferred ACK");
    assert_eq!(execution.primary().dispatch_before(), time(100));
    device.advance_to(time(50)).expect("intermediate feedback");
    execution
        .observe(&device, feedback(&device, 2))
        .expect("not yet at target");
    device.advance_to(time(99)).expect("arrival");
    execution
        .observe(&device, feedback(&device, 3))
        .expect("moving arrival");
    execution.supervise(&mut device).expect("automatic Stop");
    device.advance_to(time(99)).expect("Stop write");
    execution.route_one(&mut device).expect("Stop ACK");
    execution
        .observe(&device, feedback(&device, 4))
        .expect("new stationary state version");
    execution.supervise(&mut device).expect("complete");
    execution
        .supervise(&mut device)
        .expect("repeat does not duplicate terminal event");
    execution
        .successful_receipt(time(99))
        .expect("physical and recorded success");
    let recording = execution.recording().expect("journal");
    assert_eq!(recording.episode_id(), EpisodeId::from_u128(88));
    assert_eq!(recording.capacity(), 24);
    assert_eq!(recording.failure(), None);
    assert_eq!(recording.events().len(), 22);
    assert_eq!(
        recording
            .events()
            .filter(|e| e.kind() == ExecutionEventKind::WatchdogHeartbeat)
            .count(),
        2
    );
    let summary = CausalReplay::replay_joint_with_timing(
        execution.request().proposal().execution_id(),
        recording.events(),
        None,
        JointReplayConfig::new(
            flight_verifier(),
            Duration::from_millis(100),
            Duration::from_millis(20),
        )
        .expect("timing"),
    )
    .expect("all transitions automatically recorded");
    assert_eq!(summary.phase(), ReplayPhase::Completed);
    assert!(
        execution
            .recording()
            .expect("journal")
            .fault_snapshot()
            .is_none()
    );
    reject_recorded_joint_mutations(recording, execution.request().proposal().execution_id());
}

#[test]
fn automatic_joint_recording_handles_primary_stop_without_a_second_command() {
    let (mut device, mut execution) = recorded(0.0, 18);
    device.advance_to(time(0)).expect("primary Stop write");
    execution.route_one(&mut device).expect("ACK");
    execution
        .observe(&device, feedback(&device, 2))
        .expect("stationary target");
    device
        .advance_to(time(1))
        .expect("heartbeat after verification");
    execution
        .renew(SessionId::from_u128(44), time(1), time(310))
        .expect("renew before settlement");
    execution.supervise(&mut device).expect("settlement");
    execution
        .successful_receipt(time(1))
        .expect("recorded success");
    let recording = execution.recording().expect("journal");
    assert_eq!(recording.events().len(), 17);
    assert_eq!(recording.failure(), None);
    assert!(execution.stop().is_none());
    assert_eq!(
        CausalReplay::replay_joint_with_timing(
            execution.request().proposal().execution_id(),
            recording.events(),
            None,
            JointReplayConfig::new(
                flight_verifier(),
                Duration::from_millis(100),
                Duration::from_millis(20)
            )
            .expect("timing")
        )
        .expect("primary Stop replay")
        .phase(),
        ReplayPhase::Completed
    );
}

#[test]
fn recording_exhaustion_does_not_disable_physical_stop() {
    let (mut device, mut execution) = recorded(0.025, 21);
    device.advance_to(time(0)).expect("moving primary write");
    execution
        .route_one(&mut device)
        .expect("physical ACK still routes despite journal exhaustion");
    for index in 1_u64..=8 {
        device
            .advance_to(time(index.min(7) * 10))
            .expect("feedback time");
        execution
            .observe(&device, feedback(&device, index + 1))
            .expect("physical comparison continues");
    }
    let expected = Some(JointRecordingError::Recorder(
        RecorderError::InsufficientCapacity,
    ));
    assert_eq!(execution.recording().expect("journal").failure(), expected);
    assert_eq!(
        execution.recording().expect("journal").events().len(),
        21,
        "bounded history freezes without overwriting"
    );
    execution
        .cancel(
            &mut device,
            SessionId::from_u128(44),
            CancellationReason::CallerRequested,
        )
        .expect("recording failure cannot prevent Stop submission");
    device
        .advance_to(time(70))
        .expect("Stop physically written");
    execution
        .route_one(&mut device)
        .expect("Stop ACK still accepted");
    execution
        .observe(&device, feedback(&device, 10))
        .expect("stationary proof");
    execution.supervise(&mut device).expect("Stop settlement");
    execution
        .stop()
        .expect("reserved Stop")
        .receipt(time(70))
        .expect("physical Stop verified");
    assert!(matches!(
        execution.successful_receipt(time(70)),
        Err(JointExecutionError::Recording(_))
    ));
    let recording = execution.recording().expect("journal");
    assert_eq!(
        recording.failure(),
        expected,
        "first failure survives later cancellation"
    );
    assert_eq!(recording.events().len(), 21);
    assert!(
        recording
            .events()
            .all(|e| e.kind() != ExecutionEventKind::VerificationCompleted)
    );
}

#[test]
fn recorded_admission_retains_failure_without_submitting_and_checks_reserve_horizon() {
    let f = fixture(0.025);
    for until in [319, 501] {
        assert!(
            PreparedJointExecution::prepare(
                f.request,
                &f.registry,
                f.authority,
                f.state,
                time(0),
                f.config.with_stop_reservation_until(time(until))
            )
            .is_err()
        );
    }
    let prepared = PreparedJointExecution::prepare(
        f.request,
        &f.registry,
        f.authority,
        f.state,
        time(0),
        f.config,
    )
    .expect("prepared");
    let mut device = sim();
    let error = JointExecution::start_recorded(
        prepared,
        &mut device,
        EpisodeId::from_u128(88),
        EventBufferCapacity::new(20).expect("capacity"),
        PolicyId::from_u128(12),
    )
    .expect_err("insufficient complete-path capacity");
    let JointRecordedStartError::Recording { recording, .. } = *error else {
        panic!("recording failure expected")
    };
    assert_eq!(recording.events().len(), 0);
    device.advance_to(time(0)).expect("owner tick");
    assert_eq!(
        device.poll_completion().expect("no submitted command"),
        None
    );
    assert_eq!(
        device.observe().expect("state").velocity(),
        JointVelocity::ZERO
    );
}

fn reject_recorded_joint_mutations(recording: &JointRecording, execution: ExecutionId) {
    let original = recording.events().copied().collect::<Vec<_>>();
    let observation_index = original
        .iter()
        .enumerate()
        .filter(|(_, event)| event.kind() == ExecutionEventKind::JointObservationChecked)
        .nth(1)
        .expect("second feedback")
        .0;
    let ExecutionEventPayload::JointObservationChecked { state, checked_at } =
        *original[observation_index].payload_ref()
    else {
        panic!("typed feedback");
    };
    let dispatch_index = original
        .iter()
        .position(|event| event.kind() == ExecutionEventKind::JointCompletionReceived)
        .expect("primary dispatch");
    let ExecutionEventPayload::JointCompletionReceived {
        completion: JointDeviceCompletion::Acknowledged(ack),
        received_at,
    } = original[dispatch_index].payload()
    else {
        panic!("typed ACK");
    };
    for (index, payload) in [
        (
            observation_index,
            ExecutionEventPayload::JointObservationChecked {
                checked_at,
                state: JointState::new(
                    state.observation(),
                    state.source(),
                    StateVersion::new(2),
                    state.valid_until(),
                )
                .expect("conflicting same version"),
            },
        ),
        (
            observation_index,
            ExecutionEventPayload::JointObservationChecked {
                checked_at,
                state: JointState::new(
                    state.observation(),
                    StateSourceId::from_u128(99),
                    state.version(),
                    state.valid_until(),
                )
                .expect("foreign lineage"),
            },
        ),
        (
            dispatch_index,
            ExecutionEventPayload::JointCompletionReceived {
                completion: JointDeviceCompletion::Acknowledged(
                    kinetra_core::DeviceDispatchAck::new(
                        ack.device_id(),
                        ack.execution_id(),
                        ack.intent_id(),
                        ActionId::from_u128(999),
                        ack.dispatched_at(),
                        ack.acknowledged_at(),
                    )
                    .expect("foreign action"),
                ),
                received_at,
            },
        ),
    ] {
        let mut events = original.clone();
        let old = events[index];
        events[index] = ExecutionEvent::new(
            old.event_id(),
            old.episode_id(),
            execution,
            old.sequence(),
            old.recorded_at(),
            payload,
        )
        .expect("individually coherent tampered event");
        assert!(
            CausalReplay::replay_joint_with_timing(
                execution,
                events.iter(),
                None,
                JointReplayConfig::new(
                    flight_verifier(),
                    Duration::from_millis(100),
                    Duration::from_millis(20)
                )
                .expect("timing")
            )
            .is_err()
        );
    }
}

#[test]
fn full_recording_retains_complete_stop_ack_before_terminal_exhaustion() {
    let (mut device, mut execution) = recorded(0.025, 21);
    device.advance_to(time(0)).expect("primary write");
    execution.route_one(&mut device).expect("primary ACK");
    for (version, at) in [20, 40, 60, 99].into_iter().enumerate() {
        device.advance_to(time(at)).expect("feedback time");
        execution
            .observe(&device, feedback(&device, version as u64 + 2))
            .expect("feedback");
    }
    execution.supervise(&mut device).expect("arrival Stop");
    assert_eq!(execution.recording().expect("journal").events().len(), 19);
    device.advance_to(time(99)).expect("Stop write");
    execution
        .route_one(&mut device)
        .expect("physical Stop ACK routes");
    execution
        .observe(&device, feedback(&device, 6))
        .expect("Stop feedback");
    execution
        .supervise(&mut device)
        .expect("physical settlement");
    execution
        .stop()
        .expect("Stop")
        .receipt(time(99))
        .expect("stationary Stop verified");
    assert!(matches!(
        execution.successful_receipt(time(99)),
        Err(JointExecutionError::Recording(_))
    ));
    let recording = execution.recording().expect("journal");
    assert_eq!(
        recording.failure(),
        Some(JointRecordingError::Recorder(
            RecorderError::InsufficientCapacity
        ))
    );
    assert_eq!(
        recording.events().len(),
        21,
        "full ACK and comparison fit; terminal cannot overwrite them"
    );
    assert_eq!(
        recording
            .events()
            .filter(|e| e.kind() == ExecutionEventKind::JointCompletionReceived)
            .count(),
        2
    );
}

#[test]
fn recorded_cancellation_retains_terminal_without_claiming_task_success() {
    let (mut device, mut execution) = recorded(0.025, 32);
    reach_target(&mut device, &mut execution);
    execution.supervise(&mut device).expect("arrival Stop");
    execution
        .cancel(
            &mut device,
            SessionId::from_u128(44),
            CancellationReason::CallerRequested,
        )
        .expect("cancellation joins existing Stop");
    verify_stop(&mut device, &mut execution);
    execution
        .supervise(&mut device)
        .expect("physical settlement");
    execution
        .stop()
        .expect("Stop")
        .receipt(time(99))
        .expect("physical Stop verified");
    let recording = execution.recording().expect("journal");
    assert_eq!(recording.failure(), None);
    assert!(matches!(
        recording
            .terminal_receipt()
            .expect("cancelled terminal")
            .termination(),
        ExecutionTermination::Cancelled {
            reason: CancellationReason::CallerRequested,
            ..
        }
    ));
    assert!(
        recording
            .events()
            .all(|event| event.kind() != ExecutionEventKind::VerificationCompleted)
    );
    assert!(execution.successful_receipt(time(99)).is_err());
    let events = recording
        .export_events()
        .expect("complete cancellation history");
    let replay = CausalReplay::replay_joint_with_timing(
        ExecutionId::from_u128(6),
        &events,
        None,
        JointReplayConfig::new(
            flight_verifier(),
            Duration::from_millis(100),
            Duration::from_millis(20),
        )
        .expect("timing"),
    )
    .expect("cancelled replay");
    assert_eq!(replay.phase(), ReplayPhase::Terminal);
}

#[test]
fn recorded_primary_admission_failure_returns_preparation_without_dispatch_claims() {
    let f = fixture(0.025);
    let prepared = PreparedJointExecution::prepare(
        f.request,
        &f.registry,
        f.authority,
        f.state,
        time(0),
        f.config,
    )
    .expect("prepared");
    let mut device = sim();
    device
        .advance_to(time(100))
        .expect("expired primary admission time");
    let error = JointExecution::start_recorded(
        prepared,
        &mut device,
        EpisodeId::from_u128(88),
        EventBufferCapacity::new(21).expect("capacity"),
        PolicyId::from_u128(12),
    )
    .expect_err("expired primary");
    let JointRecordedStartError::Admission { recording, .. } = *error else {
        panic!("admission error expected")
    };
    assert_eq!(recording.events().len(), 13);
    assert!(
        recording
            .events()
            .all(|event| event.kind() != ExecutionEventKind::Dispatched)
    );
    assert_eq!(
        device.poll_completion().expect("no accepted submission"),
        None
    );
}

#[test]
fn recording_loss_automatically_stops_on_supervision_and_preserves_fault_precedence() {
    for supervised_at in [70, 100] {
        let (mut device, mut execution) = recorded(0.025, 21);
        device.advance_to(time(0)).expect("primary write");
        execution.route_one(&mut device).expect("ACK");
        for index in 1_u64..=8 {
            device
                .advance_to(time(index.min(7) * 10))
                .expect("feedback time");
            execution
                .observe(&device, feedback(&device, index + 1))
                .expect("feedback");
        }
        assert!(execution.recording().expect("journal").failure().is_some());
        assert!(execution.cause().is_none());
        device
            .advance_to(time(supervised_at))
            .expect("supervision cadence");
        assert!(matches!(
            execution
                .supervise(&mut device)
                .expect("automatic safety response"),
            JointWatchdogStatus::Stopping(_)
        ));
        let cause = execution.cause();
        if supervised_at == 70 {
            assert_eq!(
                cause,
                Some(JointWatchdogCause::RecordingDegraded {
                    detected_at: time(70)
                })
            );
        } else {
            assert_eq!(
                cause,
                Some(JointWatchdogCause::HoldingDeadline {
                    deadline: time(100),
                    detected_at: time(100)
                })
            );
        }
        let stop_id = execution
            .stop()
            .expect("reserved Stop submitted")
            .evidence()
            .action_id();
        execution
            .cancel(
                &mut device,
                SessionId::from_u128(44),
                CancellationReason::Shutdown,
            )
            .expect("later cancellation does not replace the first cause");
        assert_eq!(execution.cause(), cause);
        assert!(matches!(
            execution.renew(SessionId::from_u128(44), time(supervised_at), time(310)),
            Err(JointWatchdogError::Latched)
        ));
        device.advance_to(time(supervised_at)).expect("Stop write");
        execution.route_one(&mut device).expect("Stop ACK");
        execution
            .observe(&device, feedback(&device, 10))
            .expect("stationary outcome");
        assert_eq!(
            execution.supervise(&mut device).expect("Stop settled"),
            JointWatchdogStatus::Stopped
        );
        assert_eq!(
            execution
                .supervise(&mut device)
                .expect("repeated supervision"),
            JointWatchdogStatus::Stopped
        );
        assert_eq!(
            execution.stop().expect("same Stop").evidence().action_id(),
            stop_id
        );
        assert_eq!(device.poll_completion().expect("no repeated Stop"), None);
        execution
            .stop()
            .expect("Stop")
            .receipt(time(supervised_at))
            .expect("physical evidence");
        assert_exhausted_fault_snapshot(&execution, cause, stop_id);
        assert!(execution.successful_receipt(time(supervised_at)).is_err());
    }
}

#[test]
fn recording_failure_after_physical_settlement_does_not_restart_a_stopped_execution() {
    let (mut device, mut execution) = recorded(0.0, 17);
    device.advance_to(time(0)).expect("primary Stop write");
    execution.route_one(&mut device).expect("ACK");
    execution
        .observe(&device, feedback(&device, 2))
        .expect("stationary goal");
    device.advance_to(time(1)).expect("renewal time");
    execution
        .renew(SessionId::from_u128(44), time(1), time(310))
        .expect("renewal slot");
    execution
        .renew(SessionId::from_u128(44), time(1), time(311))
        .expect("last available slot");
    assert_eq!(
        execution
            .supervise(&mut device)
            .expect("physical settlement"),
        JointWatchdogStatus::Completed
    );
    assert_eq!(
        execution.recording().expect("journal").failure(),
        Some(JointRecordingError::Recorder(
            RecorderError::InsufficientCapacity
        ))
    );
    device.advance_to(time(2)).expect("later tick");
    assert_eq!(
        execution
            .supervise(&mut device)
            .expect("settled execution stays settled"),
        JointWatchdogStatus::Completed
    );
    assert!(
        execution.stop().is_none(),
        "no redundant actuator command after settlement"
    );
    assert!(
        execution.successful_receipt(time(2)).is_err(),
        "missing terminal evidence still prevents recorded task success"
    );
}

#[test]
fn fault_snapshot_tracks_stop_evidence_after_frozen_log_and_survives_execution_release() {
    let (mut device, mut execution) = recorded_with_sink_failure();
    assert!(
        execution
            .recording()
            .expect("journal")
            .fault_snapshot()
            .is_none()
    );
    execution
        .cancel(
            &mut device,
            SessionId::from_u128(44),
            CancellationReason::CallerRequested,
        )
        .expect("cancel");
    let initial = initial_fault_snapshot(&execution);
    device.advance_to(time(1)).expect("Stop write");
    execution
        .route_one(&mut device)
        .expect("superseded primary");
    execution.route_one(&mut device).expect("Stop ACK");
    let routed = execution
        .recording()
        .expect("journal")
        .fault_snapshot()
        .expect("fault");
    assert_eq!(
        routed.supervised_at(),
        time(0),
        "routing is not a watchdog check"
    );
    assert!(matches!(
        routed.primary().completion(),
        Some(JointDeviceCompletion::Superseded { .. })
    ));
    assert_eq!(
        routed.stop().expect("Stop").phase(),
        JointFlightPhase::AwaitingObservation
    );
    execution
        .observe(&device, feedback(&device, 2))
        .expect("measured stopping");
    let measured = execution
        .recording()
        .expect("journal")
        .fault_snapshot()
        .expect("fault");
    assert_eq!(
        measured.stop().expect("Stop").phase(),
        JointFlightPhase::Verified
    );
    assert_eq!(
        measured
            .stop()
            .expect("Stop")
            .verification()
            .expect("proof")
            .state(),
        feedback(&device, 2)
    );
    assert_eq!(
        execution.supervise(&mut device).expect("settled"),
        JointWatchdogStatus::Stopped
    );
    execution
        .cancel(
            &mut device,
            SessionId::from_u128(44),
            CancellationReason::Shutdown,
        )
        .expect("repeat");
    let journal = execution.recording().expect("journal");
    let detached = journal.fault_snapshot().expect("retained");
    assert_eq!(detached.cause(), initial.cause());
    assert_eq!(detached.supervised_at(), time(1));
    assert_eq!(journal.events().len(), 14, "event capture stays frozen");
    assert_eq!(journal.failure(), initial.recording_failure());
    assert!(execution.successful_receipt(time(1)).is_err());
    drop(execution);
    assert_eq!(detached.recording_failure(), initial.recording_failure());
    assert_eq!(
        detached
            .stop()
            .expect("Stop")
            .verification()
            .expect("proof")
            .conclusion(),
        VerificationConclusion::Verified
    );
    assert!(
        initial
            .stop()
            .expect("old immutable copy")
            .completion()
            .is_none()
    );
}

#[test]
fn fault_snapshot_retains_timeout_and_late_ack_without_reviving_stop_success() {
    let (mut device, mut execution) = recorded(0.025, 21);
    execution
        .cancel(
            &mut device,
            SessionId::from_u128(44),
            CancellationReason::CallerRequested,
        )
        .expect("cancel");
    device.advance_to(time(20)).expect("late Stop dispatch");
    execution
        .route_one(&mut device)
        .expect("primary superseded");
    execution
        .route_one(&mut device)
        .expect("late Stop ACK retained");
    let before = execution
        .recording()
        .expect("journal")
        .fault_snapshot()
        .expect("fault");
    let stop = before.stop().expect("Stop");
    assert_eq!(stop.phase(), JointFlightPhase::TimedOut);
    let timeout = stop.timeout().expect("first timeout");
    assert_eq!(timeout.action_id(), stop.command().permit().action_id());
    assert_eq!(timeout.deadline(), time(20));
    assert!(matches!(
        stop.completion(),
        Some(JointDeviceCompletion::Acknowledged(_))
    ));
    assert!(execution.observe(&device, feedback(&device, 2)).is_err());
    assert!(matches!(
        execution.supervise(&mut device).expect("unverified"),
        JointWatchdogStatus::UnverifiedStop(_)
    ));
    let after = execution
        .recording()
        .expect("journal")
        .fault_snapshot()
        .expect("fault");
    assert_eq!(after.cause(), before.cause());
    assert_eq!(after.stop().expect("Stop").timeout(), Some(timeout));
    assert!(after.stop().expect("Stop").verification().is_none());
    assert!(execution.successful_receipt(time(20)).is_err());
}

fn assert_exhausted_fault_snapshot(
    execution: &JointExecution,
    cause: Option<JointWatchdogCause>,
    stop_id: ActionId,
) {
    let journal = execution.recording().expect("full journal");
    let fault = journal
        .fault_snapshot()
        .expect("independent of exhausted event storage");
    assert_eq!(Some(fault.cause()), cause);
    assert_eq!(fault.recording_failure(), journal.failure());
    assert_eq!(
        fault
            .stop()
            .expect("Stop evidence")
            .command()
            .permit()
            .action_id(),
        stop_id
    );
    assert_eq!(
        fault.stop().expect("Stop evidence").phase(),
        JointFlightPhase::Verified
    );
    assert!(
        fault
            .stop()
            .expect("Stop evidence")
            .verification()
            .is_some()
    );
    assert_eq!(journal.events().len(), 21);
}

fn initial_fault_snapshot(execution: &JointExecution) -> JointFaultSnapshot {
    let initial = execution
        .recording()
        .expect("journal")
        .fault_snapshot()
        .expect("cause");
    assert_eq!(initial.cause(), execution.cause().expect("cause"));
    assert_eq!(
        initial.recording_failure(),
        Some(JointRecordingError::Sink(
            ExecutionEventRecordingError::Full
        )),
        "failure during the same supervision must update its retained snapshot"
    );
    assert_eq!(initial.supervised_at(), time(0));
    assert_eq!(
        initial.primary().command(),
        execution.primary().command_evidence()
    );
    let stop = initial.stop().expect("submitted Stop");
    assert_eq!(stop.submitted_at(), time(0));
    assert_eq!(stop.deadline(), time(20));
    assert_eq!(stop.phase(), JointFlightPhase::AwaitingCompletion);
    assert!(stop.completion().is_none());
    initial
}

#[test]
fn fault_observation_timeout_preserves_distinct_ack_reception_and_prior_measurement() {
    let (mut device, mut execution) = recorded_with_sink_failure();
    execution
        .cancel(
            &mut device,
            SessionId::from_u128(44),
            CancellationReason::CallerRequested,
        )
        .expect("cancel");
    assert!(
        execution
            .stop()
            .expect("Stop")
            .completion_received_at()
            .is_none()
    );
    device.advance_to(time(1)).expect("Stop dispatched");
    device.advance_to(time(5)).expect("delayed routing");
    execution
        .route_one(&mut device)
        .expect("primary superseded");
    execution.route_one(&mut device).expect("Stop ACK");
    let stop = execution.stop().expect("Stop");
    let Some(JointDeviceCompletion::Acknowledged(ack)) = stop.completion() else {
        panic!("ACK");
    };
    assert_eq!(ack.acknowledged_at(), time(1));
    assert_eq!(stop.completion_received_at(), Some(time(5)));
    device.advance_to(time(6)).expect("measurement time");
    let moving = JointState::new(
        JointObservation::new(
            DEVICE,
            time(6),
            JointAngle::ZERO,
            JointVelocity::new(0.1).expect("coherent moving feedback"),
            JointCurrent::ZERO,
        ),
        StateSourceId::from_u128(5),
        StateVersion::new(2),
        time(100),
    )
    .expect("state");
    let proof = execution
        .observe(&device, moving)
        .expect("coherent mismatch");
    assert_eq!(proof.conclusion(), VerificationConclusion::OutcomeMismatch);
    device.advance_to(time(20)).expect("completion deadline");
    assert!(execution.observe(&device, feedback(&device, 3)).is_err());
    // Inspect before another supervision call could capture the timeout.
    let snapshot = execution
        .recording()
        .expect("journal")
        .fault_snapshot()
        .expect("fault");
    let stop = snapshot.stop().expect("Stop snapshot");
    assert_eq!(snapshot.supervised_at(), time(0));
    assert_eq!(stop.phase(), JointFlightPhase::TimedOut);
    assert_eq!(stop.completion_received_at(), Some(time(5)));
    assert_eq!(stop.verification(), Some(proof));
    let timeout = stop
        .timeout()
        .expect("timeout recorded on rejected observation");
    assert_eq!(timeout.detected_at(), time(20));
    assert_eq!(timeout.phase(), JointFlightPhase::AwaitingObservation);
    assert_eq!(timeout.action_id(), stop.command().permit().action_id());
    assert_eq!(execution.recording().expect("journal").events().len(), 14);
    assert!(execution.successful_receipt(time(20)).is_err());
}

#[test]
fn recorded_holding_expiry_replays_exact_deadline_without_claiming_stop_success() {
    let (mut device, mut execution) = recorded(0.025, 21);
    device.advance_to(time(0)).expect("primary dispatch");
    execution.route_one(&mut device).expect("ACK");
    device.advance_to(time(100)).expect("holding deadline");
    execution.supervise(&mut device).expect("reserved Stop");
    let journal = execution.recording().expect("journal");
    assert_eq!(journal.failure(), None);
    let events: Vec<_> = journal.events().copied().collect();
    assert_eq!(events.len(), 16);
    let last = events[14];
    assert_eq!(
        last.payload_ref(),
        &ExecutionEventPayload::JointHoldingDeadlineReached {
            action_id: ActionId::from_u128(10),
            deadline: time(100),
            detected_at: time(100),
        }
    );
    let config = JointReplayConfig::new(
        flight_verifier(),
        Duration::from_millis(100),
        Duration::from_millis(20),
    )
    .expect("timing");
    let summary =
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), &events, None, config)
            .expect("holding prefix");
    assert_eq!(summary.phase(), ReplayPhase::PermitUsed);
    assert_eq!(summary.conclusion(), None);
    assert_eq!(summary.termination(), None);
    assert!(
        CausalReplay::replay_joint(ExecutionId::from_u128(6), &events, None, flight_verifier())
            .is_err()
    );
    for (action, deadline, detected) in [
        (99, 100, 100),
        (10, 99, 100),
        (10, 100, 200),
        (10, 100, 300),
    ] {
        let mut changed = events.clone();
        changed[14] = ExecutionEvent::new(
            last.event_id(),
            last.episode_id(),
            last.execution_id(),
            last.sequence(),
            time(detected),
            ExecutionEventPayload::JointHoldingDeadlineReached {
                action_id: ActionId::from_u128(action),
                deadline: time(deadline),
                detected_at: time(detected),
            },
        )
        .expect("locally coherent event");
        assert!(
            CausalReplay::replay_joint_with_timing(
                ExecutionId::from_u128(6),
                &changed[..15],
                None,
                config
            )
            .is_err()
        );
    }
    let mut forged = events;
    forged.push(
        ExecutionEvent::new(
            EventId::from_u128(99),
            last.episode_id(),
            last.execution_id(),
            last.sequence()
                .checked_next()
                .expect("bound")
                .checked_next()
                .expect("sequence"),
            time(100),
            ExecutionEventPayload::VerificationCompleted {
                conclusion: VerificationConclusion::Verified,
                verified_at: time(100),
            },
        )
        .expect("event"),
    );
    assert!(
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), &forged, None, config)
            .is_err()
    );
    execution.supervise(&mut device).expect("same fault");
    assert_eq!(execution.recording().expect("journal").events().len(), 16);
}

#[test]
fn holding_event_cannot_replace_already_verified_joint_stop_evidence() {
    let (mut device, mut execution) = recorded(0.0, 21);
    device.advance_to(time(0)).expect("Stop dispatch");
    execution.route_one(&mut device).expect("ACK");
    execution
        .observe(&device, feedback(&device, 2))
        .expect("verified stationary state");
    let mut events: Vec<_> = execution
        .recording()
        .expect("journal")
        .events()
        .copied()
        .collect();
    let last = *events.last().expect("observed");
    events.push(
        ExecutionEvent::new(
            EventId::from_u128(99),
            last.episode_id(),
            last.execution_id(),
            last.sequence().checked_next().expect("sequence"),
            time(100),
            ExecutionEventPayload::JointHoldingDeadlineReached {
                action_id: ActionId::from_u128(10),
                deadline: time(100),
                detected_at: time(100),
            },
        )
        .expect("event"),
    );
    let config = JointReplayConfig::new(
        flight_verifier(),
        Duration::from_millis(100),
        Duration::from_millis(20),
    )
    .expect("timing");
    assert!(
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), &events, None, config)
            .is_err()
    );
}

#[test]
fn holding_expiry_keeps_primary_identity_after_arrival_stop_submission() {
    let (mut device, mut execution) = recorded(0.025, 24);
    reach_target(&mut device, &mut execution);
    execution
        .supervise(&mut device)
        .expect("arrival Stop queued");
    device.advance_to(time(100)).expect("holding boundary");
    execution
        .supervise(&mut device)
        .expect("holding wins over arrival timeout");
    assert!(matches!(
        execution.cause(),
        Some(JointWatchdogCause::HoldingDeadline { .. })
    ));
    let events: Vec<_> = execution
        .recording()
        .expect("journal")
        .events()
        .copied()
        .collect();
    let index = events
        .iter()
        .position(|event| {
            matches!(
                event.payload_ref(),
                ExecutionEventPayload::JointHoldingDeadlineReached { .. }
            )
        })
        .expect("holding event");
    let last = events[index];
    assert!(
        matches!(last.payload_ref(), ExecutionEventPayload::JointHoldingDeadlineReached { action_id, .. }
        if *action_id == execution.primary().evidence().action_id())
    );
    let config = JointReplayConfig::new(
        flight_verifier(),
        Duration::from_millis(100),
        Duration::from_millis(20),
    )
    .expect("timing");
    assert_eq!(
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), &events, None, config)
            .expect("primary holding prefix after Stop activation")
            .phase(),
        ReplayPhase::Terminal
    );
    let mut changed = events;
    changed[index] = ExecutionEvent::new(
        last.event_id(),
        last.episode_id(),
        last.execution_id(),
        last.sequence(),
        last.recorded_at(),
        ExecutionEventPayload::JointHoldingDeadlineReached {
            action_id: execution
                .stop()
                .expect("arrival Stop")
                .evidence()
                .action_id(),
            deadline: time(100),
            detected_at: time(100),
        },
    )
    .expect("event");
    assert!(
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), &changed, None, config)
            .is_err()
    );
}

#[test]
fn holding_recovery_records_verified_stop_and_failed_task_with_deferred_primary_results() {
    for mode in 0..3 {
        let (mut device, mut execution) = recorded(0.025, 32);
        if mode != 0 {
            device.advance_to(time(0)).expect("primary write");
        }
        if mode == 2 {
            execution
                .route_one(&mut device)
                .expect("primary ACK before fault");
        }
        device.advance_to(time(100)).expect("holding deadline");
        execution
            .supervise(&mut device)
            .expect("fault Stop submitted");
        device.advance_to(time(100)).expect("physical Stop");
        if mode != 2 {
            execution
                .route_one(&mut device)
                .expect("deferred primary ACK or expiry");
        }
        execution.route_one(&mut device).expect("Stop ACK");
        execution
            .observe(&device, feedback(&device, 2))
            .expect("stationary Stop proof");
        assert_eq!(
            execution.supervise(&mut device).expect("fault settled"),
            JointWatchdogStatus::Stopped
        );
        let journal = execution.recording().expect("journal");
        assert_eq!(journal.failure(), None);
        assert_eq!(
            journal
                .fault_snapshot()
                .expect("physical fault")
                .recording_failure(),
            None,
            "a physical fault does not invent a capture failure"
        );
        let events: Vec<_> = journal.events().copied().collect();
        let config = JointReplayConfig::new(
            flight_verifier(),
            Duration::from_millis(100),
            Duration::from_millis(20),
        )
        .expect("timing");
        let summary = CausalReplay::replay_joint_with_timing(
            ExecutionId::from_u128(6),
            &events,
            None,
            config,
        )
        .expect("complete fault recovery");
        assert_eq!(summary.phase(), ReplayPhase::Terminal);
        assert_eq!(summary.conclusion(), Some(VerificationConclusion::Verified));
        assert_eq!(
            summary.termination(),
            Some(ExecutionTermination::Failed {
                stage: ExecutionStage::Supervisor,
                reason: ExecutionFailureReason::DeadlineExceeded,
                occurred_at: time(100),
            })
        );
        assert!(execution.successful_receipt(time(100)).is_err());
        assert_fault_stop_binding_mutations_rejected(&events, config);
        execution.supervise(&mut device).expect("settled repeat");
        assert_eq!(
            execution.recording().expect("journal").events().len(),
            events.len()
        );
    }
}

fn assert_fault_stop_binding_mutations_rejected(
    events: &[ExecutionEvent],
    config: JointReplayConfig,
) {
    let index = events
        .iter()
        .position(|event| {
            matches!(
                event.payload_ref(),
                ExecutionEventPayload::JointFaultStopBound { .. }
            )
        })
        .expect("binding");
    let original = events[index];
    for (primary, stop, submitted, deadline, bound) in [
        (99, 11, 100, 120, 100),
        (10, 99, 100, 120, 100),
        (10, 11, 99, 120, 100),
        (10, 11, 100, 121, 100),
        (10, 11, 100, 119, 100),
        (10, 11, 100, 120, 101),
    ] {
        let mut changed = events.to_vec();
        changed[index] = ExecutionEvent::new(
            original.event_id(),
            original.episode_id(),
            original.execution_id(),
            original.sequence(),
            time(bound),
            ExecutionEventPayload::JointFaultStopBound {
                primary_action_id: ActionId::from_u128(primary),
                stop_action_id: ActionId::from_u128(stop),
                submitted_at: time(submitted),
                complete_before: time(deadline),
                bound_at: time(bound),
            },
        )
        .expect("locally coherent binding");
        assert!(
            CausalReplay::replay_joint_with_timing(
                ExecutionId::from_u128(6),
                &changed[..=index],
                None,
                config
            )
            .is_err()
        );
    }
    for omitted in [
        ExecutionEventKind::JointFaultStopBound,
        ExecutionEventKind::FallbackVerified,
    ] {
        let changed: Vec<_> = events
            .iter()
            .filter(|event| event.kind() != omitted)
            .enumerate()
            .map(|(index, event)| {
                ExecutionEvent::new(
                    event.event_id(),
                    event.episode_id(),
                    event.execution_id(),
                    EventSequence::new(index as u64 + 1),
                    event.recorded_at(),
                    *event.payload_ref(),
                )
                .expect("resequenced history")
            })
            .collect();
        assert!(
            CausalReplay::replay_joint_with_timing(
                ExecutionId::from_u128(6),
                &changed,
                None,
                config
            )
            .is_err()
        );
    }
}

#[test]
fn holding_terminal_pair_never_partially_fits_into_exhausted_journal() {
    let (mut device, mut execution) = recorded(0.0, 19);
    device.advance_to(time(0)).expect("primary Stop write");
    execution
        .route_one(&mut device)
        .expect("ACK without measurement");
    device.advance_to(time(100)).expect("holding deadline");
    execution
        .supervise(&mut device)
        .expect("independent fault Stop");
    device.advance_to(time(100)).expect("fault Stop write");
    execution.route_one(&mut device).expect("ACK");
    execution
        .observe(&device, feedback(&device, 2))
        .expect("verified stop");
    assert_eq!(
        execution
            .supervise(&mut device)
            .expect("physical settlement"),
        JointWatchdogStatus::Stopped
    );
    let journal = execution.recording().expect("journal");
    assert_eq!(
        journal.failure(),
        Some(JointRecordingError::Recorder(
            RecorderError::InsufficientCapacity
        ))
    );
    assert_eq!(journal.events().len(), 18);
    assert!(journal.events().all(|event| !matches!(
        event.kind(),
        ExecutionEventKind::FallbackVerified | ExecutionEventKind::Terminal
    )));
    assert_eq!(
        journal
            .fault_snapshot()
            .expect("retained physical proof")
            .stop()
            .expect("Stop")
            .phase(),
        JointFlightPhase::Verified
    );
    assert!(execution.successful_receipt(time(100)).is_err());
}

#[test]
fn holding_capture_preserves_timeout_detected_before_fault_binding() {
    let (mut device, mut execution) = recorded(0.025, 32);
    reach_target(&mut device, &mut execution);
    execution.supervise(&mut device).expect("arrival Stop");
    device.advance_to(time(99)).expect("Stop write");
    execution.route_one(&mut device).expect("Stop ACK");
    device.advance_to(time(100)).expect("Stop deadline");
    let state = JointState::new(
        device.observe().expect("feedback"),
        StateSourceId::from_u128(5),
        StateVersion::new(3),
        time(150),
    )
    .expect("state");
    assert!(execution.observe(&device, state).is_err());
    assert_eq!(execution.cause(), None);
    device.advance_to(time(101)).expect("later watchdog");
    execution
        .supervise(&mut device)
        .expect("holding fault binding");
    let journal = execution.recording().expect("journal");
    assert_eq!(journal.failure(), None);
    assert!(journal.events().any(|event| matches!(event.payload_ref(), ExecutionEventPayload::DeadlineExceeded { deadline_at, detected_at, .. } if *deadline_at == time(100) && *detected_at == time(100)) && event.recorded_at() == time(101)));
    let config = JointReplayConfig::new(
        flight_verifier(),
        Duration::from_millis(100),
        Duration::from_millis(20),
    )
    .expect("timing");
    let summary = CausalReplay::replay_joint_with_timing(
        ExecutionId::from_u128(6),
        journal.events(),
        None,
        config,
    )
    .expect("earlier detection remains causal evidence");
    assert_eq!(summary.phase(), ReplayPhase::Terminal);
    assert_eq!(summary.conclusion(), None);
}

#[test]
fn holding_failure_terminal_is_not_exposed_when_storage_is_full() {
    let (mut device, mut execution) = recorded(0.025, 21);
    for at in 1..=5 {
        device.advance_to(time(at)).expect("owner cadence");
        execution
            .renew(SessionId::from_u128(44), time(at), time(300 + at))
            .expect("heartbeat");
    }
    device.advance_to(time(100)).expect("holding deadline");
    execution.supervise(&mut device).expect("Stop accepted");
    device.advance_to(time(120)).expect("Stop deadline");
    execution.supervise(&mut device).expect("unverified Stop");
    let journal = execution.recording().expect("journal");
    assert_eq!(journal.events().len(), 21);
    assert_eq!(
        journal.failure(),
        Some(JointRecordingError::Recorder(
            kinetra_runtime::RecorderError::InsufficientCapacity
        ))
    );
    assert_eq!(journal.terminal_receipt(), None);
    assert!(
        journal
            .events()
            .all(|event| !matches!(event.payload_ref(), ExecutionEventPayload::Terminal { .. }))
    );
    assert!(
        journal
            .fault_snapshot()
            .expect("fault retained")
            .stop()
            .expect("Stop retained")
            .timeout()
            .is_some()
    );
}

#[derive(Debug)]
struct FailAfterPreparation {
    failed: bool,
}
impl ExecutionEventSink for FailAfterPreparation {
    fn episode_id(&self) -> EpisodeId {
        EpisodeId::from_u128(88)
    }
    fn execution_id(&self) -> ExecutionId {
        ExecutionId::from_u128(6)
    }
    fn is_failed(&self) -> bool {
        self.failed
    }
    fn try_record(
        &mut self,
        _: &ExecutionEvent,
        count: u64,
    ) -> Result<(), ExecutionEventRecordingError> {
        if self.failed {
            return Err(ExecutionEventRecordingError::Closed);
        }
        if count > 13 {
            self.failed = true;
            Err(ExecutionEventRecordingError::Full)
        } else {
            Ok(())
        }
    }
    fn finish(self: Box<Self>, _: u64) -> Result<(), ExecutionEventRecordingError> {
        Err(ExecutionEventRecordingError::Closed)
    }
}
fn recorded_with_sink_failure() -> (super::SimJoint, JointExecution) {
    let mut device = sim();
    let execution = JointExecution::start_streamed(
        prepared_recording(0.025),
        &mut device,
        EpisodeId::from_u128(88),
        EventBufferCapacity::new(21).expect("capacity"),
        PolicyId::from_u128(12),
        Box::new(FailAfterPreparation { failed: false }),
    )
    .expect("preparation before injected sink loss");
    (device, execution)
}
