//! Behavioral contract tests for bounded protocol framing.

use std::{io::Cursor, time::Duration};

use kinetra_core::{
    ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityId, ClockDomain,
    CommandSafetyDecision, CorrelationId, DeviceDispatchAck, DeviceId, EpisodeId, EventId,
    EventSequence, ExecutionEvent, ExecutionEventPayload, ExecutionId, ExecutionPermit,
    GripperForce, GripperObservation, GripperVelocity, GripperWidth, InferenceId, IntentId,
    IntentSafetyDecision, ModelId, ModelRevision, ModelStateInput, ModelStateTransportInput,
    ModelStateTransportReceipt, OrphanBehavior, PermitStateEvidence, PermitUseLimit,
    PermitValidity, PrincipalId, ResourceCapacity, ResourceGeneration, ResourceId, ResourceLease,
    ResourceRequest, RuntimeGenerationId, RuntimeId, SafetyEvaluation, StateFieldId,
    StateFieldLineage, StateSourceId, StateVersion, StateViewBinding, StateViewLineage, Timestamp,
};
use kinetra_protocol::{
    FrameContext, FrameIoError, FrameReader, FrameWriter, GripperBoundStatus,
    GripperMismatchEvidence, HEADER_LEN, Header, HeaderError, MAX_BODY_LEN, MessageKind,
    PROTOCOL_MAJOR, PROTOCOL_MINOR, ProtocolSequence, VerifiedGripperEvidence,
    decode_execution_event, decode_verified_gripper_receipt, encode_execution_event,
    encode_verified_gripper_receipt, wire,
};
use prost::Message;
use sha2::{Digest, Sha256};

fn runtime() -> RuntimeId {
    RuntimeId::new(1).expect("non-zero")
}
fn generation() -> RuntimeGenerationId {
    RuntimeGenerationId::new(2).expect("non-zero")
}
fn correlation() -> CorrelationId {
    CorrelationId::new(3).expect("non-zero")
}

fn shutdown_header() -> [u8; HEADER_LEN] {
    Header::new(
        MessageKind::GracefulShutdown,
        runtime(),
        generation(),
        correlation(),
        ProtocolSequence::FIRST,
        0,
    )
    .expect("bounded header")
    .encode()
}

fn context() -> FrameContext {
    FrameContext::new(runtime(), generation(), ProtocolSequence::FIRST)
}

fn model_time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::monotonic(77).expect("non-zero clock"), nanos)
}

fn failure_event(payload: &ExecutionEventPayload) -> ExecutionEvent {
    ExecutionEvent::new(
        EventId::from_u128(20),
        EpisodeId::from_u128(21),
        ExecutionId::from_u128(22),
        EventSequence::FIRST,
        model_time(100),
        *payload,
    )
    .expect("coherent failure event")
}

#[test]
fn admission_lease_expiry_preserves_separate_clocks_and_rejects_false_expiry() {
    let control = ClockDomain::monotonic(88).expect("control clock");
    let event = failure_event(&ExecutionEventPayload::AdmissionLeaseExpired {
        session_id: kinetra_core::SessionId::from_u128(1),
        heartbeat_at: Timestamp::from_nanos(control, 1_000),
        valid_until: Timestamp::from_nanos(control, 2_000),
        checked_at: Timestamp::from_nanos(control, 2_000),
        rejected_at: model_time(50),
    });
    assert_eq!(event.evidence_at(), model_time(50));
    let encoded = encode_execution_event(&event).expect("expired lease encodes");
    assert_eq!(
        decode_execution_event(encoded.clone()).expect("separate clocks decode"),
        event
    );
    let Some(wire::execution_event::Payload::AdmissionLeaseExpired(base)) = encoded.payload.clone()
    else {
        panic!("admission lease payload");
    };
    let mut mixed_clock = base.clone();
    mixed_clock.checked_at = encoded.recorded_at.clone();
    for invalid in [
        wire::AdmissionLeaseExpired {
            checked_at: base.heartbeat_at.clone(),
            ..base.clone()
        },
        wire::AdmissionLeaseExpired {
            valid_until: base.heartbeat_at.clone(),
            ..base.clone()
        },
        wire::AdmissionLeaseExpired {
            heartbeat_at: None,
            ..base.clone()
        },
        wire::AdmissionLeaseExpired {
            rejected_at: None,
            ..base.clone()
        },
        wire::AdmissionLeaseExpired {
            session_id: vec![0; 16],
            ..base
        },
        mixed_clock,
    ] {
        let mut mutation = encoded.clone();
        mutation.payload = Some(wire::execution_event::Payload::AdmissionLeaseExpired(
            invalid,
        ));
        assert!(decode_execution_event(mutation).is_err());
    }
}

#[test]
fn failure_events_roundtrip_without_erasing_safety_or_causal_evidence() {
    use kinetra_core::{
        AuthorityReason, EmergencyStopLatch, ExecutionStage, SafetyFinding, SafetyReason,
        SafetyRuleId,
    };
    let evaluation = SafetyEvaluation::new(
        model_time(20),
        StateSourceId::from_u128(1),
        StateVersion::new(2),
    );
    let finding = SafetyFinding::new(
        SafetyRuleId::from_u128(3),
        SafetyReason::WorkspaceLimit,
        evaluation,
    );
    let action_id = ActionId::from_u128(4);
    let payloads = vec![
        ExecutionEventPayload::DeadlineExceeded {
            stage: ExecutionStage::Policy,
            deadline_at: model_time(20),
            detected_at: model_time(20),
        },
        ExecutionEventPayload::IntentClamped { finding },
        ExecutionEventPayload::IntentRejected { finding },
        ExecutionEventPayload::CommandClamped { action_id, finding },
        ExecutionEventPayload::CommandRejected { action_id, finding },
        ExecutionEventPayload::CommandInterrupted {
            action_id,
            finding,
            orphan_behavior: OrphanBehavior::ControlledStop,
        },
        ExecutionEventPayload::ResourceLeaseExpired {
            resource_id: ResourceId::from_u128(5),
            generation: ResourceGeneration::new(u64::MAX).expect("nonzero generation"),
            valid_until: model_time(20),
            detected_at: model_time(20),
            handled_at: model_time(30),
        },
        ExecutionEventPayload::EmergencyStopLatched {
            latch: EmergencyStopLatch::new(SafetyRuleId::from_u128(6), model_time(10)),
            detected_at: model_time(20),
        },
    ];
    for payload in payloads {
        let event = failure_event(&payload);
        let encoded = encode_execution_event(&event).expect("fault event encodes");
        let wire = wire::ExecutionEvent::decode(encoded.encode_to_vec().as_slice())
            .expect("protobuf roundtrip");
        assert_eq!(
            decode_execution_event(wire).expect("fault event decodes"),
            event
        );
    }
    for reason in [
        AuthorityReason::PrincipalUnavailable,
        AuthorityReason::CapabilityNotAllowed,
        AuthorityReason::OperatingMode,
        AuthorityReason::SessionInvalid,
        AuthorityReason::DeviceScopeUnavailable,
    ] {
        let event = failure_event(&ExecutionEventPayload::AuthorityRejected {
            evaluation: AuthorityEvaluation::new(
                AuthorityId::from_u128(1),
                PrincipalId::from_u128(2),
                kinetra_core::CapabilityId::from_u128(3),
                DeviceId::from_u128(4),
                model_time(10),
                model_time(90),
            )
            .expect("authority interval"),
            reason,
        });
        assert_eq!(
            decode_execution_event(encode_execution_event(&event).expect("encode"))
                .expect("decode"),
            event
        );
    }
}

#[test]
fn malformed_failure_events_fail_closed() {
    use wire::execution_event::Payload;
    let mut wire =
        encode_execution_event(&failure_event(&ExecutionEventPayload::DeadlineExceeded {
            stage: kinetra_core::ExecutionStage::Policy,
            deadline_at: model_time(20),
            detected_at: model_time(30),
        }))
        .expect("valid base event");
    let Some(Payload::DeadlineExceeded(base)) = wire.payload.clone() else {
        panic!("deadline payload");
    };
    for invalid in [
        wire::DeadlineExceeded {
            stage: 0,
            ..base.clone()
        },
        wire::DeadlineExceeded {
            stage: i32::MAX,
            ..base.clone()
        },
        wire::DeadlineExceeded {
            detected_at: None,
            ..base.clone()
        },
        wire::DeadlineExceeded {
            deadline_at: None,
            ..base.clone()
        },
        wire::DeadlineExceeded {
            deadline_at: base.detected_at.clone(),
            detected_at: base.deadline_at.clone(),
            ..base.clone()
        },
    ] {
        wire.payload = Some(Payload::DeadlineExceeded(invalid));
        assert!(decode_execution_event(wire.clone()).is_err());
    }
    wire.payload = Some(Payload::IntentClamped(wire::IntentIntervention {
        finding: None,
    }));
    assert!(decode_execution_event(wire.clone()).is_err());
    wire.payload = Some(Payload::ResourceLeaseExpired(wire::ResourceLeaseExpired {
        resource_id: 5_u128.to_be_bytes().to_vec(),
        generation: 0,
        valid_until: base.deadline_at.clone(),
        detected_at: base.detected_at.clone(),
        handled_at: base.detected_at.clone(),
    }));
    assert!(decode_execution_event(wire.clone()).is_err());
    wire.payload = Some(Payload::EmergencyStopLatched(wire::EmergencyStopLatched {
        rule_id: 6_u128.to_be_bytes().to_vec(),
        latched_at: base.detected_at,
        detected_at: base.deadline_at,
    }));
    assert!(decode_execution_event(wire).is_err());
}

fn model_input() -> ModelStateTransportInput {
    let binding = StateViewBinding::new(StateViewLineage::new(
        model_time(10),
        [StateFieldLineage::new(
            StateFieldId::from_u128(10),
            StateSourceId::from_u128(11),
            StateVersion::new(1),
            model_time(0),
            model_time(50),
        )],
    ))
    .expect("state binding is coherent");
    ModelStateTransportInput::from_input(
        ModelStateInput::new(
            ModelId::from_u128(12),
            ModelRevision::new(1).expect("non-zero model revision"),
            InferenceId::from_u128(13),
            ExecutionId::from_u128(14),
            model_time(10),
            model_time(40),
            binding,
        )
        .expect("model input is coherent"),
    )
    .expect("transport input is bounded")
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the resource-bound fixture keeps issuance and use evidence visible"
)]
fn resource_bound_action_evidence_round_trips_without_dropping_lease() {
    let execution = ExecutionId::from_u128(41);
    let source = StateSourceId::from_u128(42);
    let authority = AuthorityEvaluation::new(
        AuthorityId::from_u128(43),
        PrincipalId::from_u128(44),
        kinetra_core::CapabilityId::from_u128(45),
        DeviceId::from_u128(46),
        model_time(10),
        model_time(100),
    )
    .expect("authority evidence is coherent");
    let grant = AuthorityDecision::Allow {
        evaluation: authority,
    }
    .into_grant()
    .expect("authority grant is coherent");
    let intent_evidence = PermitStateEvidence::from_intent_decision(&IntentSafetyDecision::Allow {
        evaluation: SafetyEvaluation::new(model_time(10), source, StateVersion::new(1)),
        intent: (),
    })
    .expect("intent evidence is coherent");
    let resource_request = ResourceRequest::new(
        ResourceId::from_u128(47),
        ResourceGeneration::new(3).expect("resource generation is non-zero"),
        execution,
        ResourceCapacity::new(8 * 1024 * 1024 * 1024)
            .expect("eight-gibibyte resource quantity is non-zero"),
        7,
        model_time(20),
        model_time(90),
    )
    .expect("resource request is coherent");
    let lease = ResourceLease::from_request(resource_request, model_time(20));
    let validity = PermitValidity::new(
        model_time(20),
        model_time(80),
        PermitUseLimit::new(2).expect("permit use limit is non-zero"),
    )
    .expect("permit validity is coherent");
    let mut permit = ExecutionPermit::issue_with_resource(
        execution,
        IntentId::from_u128(48),
        grant,
        OrphanBehavior::ControlledStop,
        validity,
        intent_evidence,
        lease,
    )
    .expect("resource-bound permit is coherent");
    let approved = CommandSafetyDecision::Allow {
        action: (),
        evaluation: SafetyEvaluation::new(model_time(30), source, StateVersion::new(2)),
    }
    .into_approved(ActionId::from_u128(49))
    .expect("command approval is coherent");
    let evidence = permit
        .authorize(approved, model_time(40))
        .expect("resource-bound use is live")
        .evidence();
    let permit_event = ExecutionEvent::new(
        EventId::from_u128(50),
        EpisodeId::from_u128(51),
        execution,
        EventSequence::FIRST,
        model_time(20),
        ExecutionEventPayload::PermitIssued {
            subject: permit.subject(),
            scope: permit.scope(),
            validity: permit.validity(),
            evidence: permit.evidence(),
            resource_lease: permit.resource_lease(),
        },
    )
    .expect("permit issuance event is coherent");
    let event = ExecutionEvent::new(
        EventId::from_u128(50),
        EpisodeId::from_u128(51),
        execution,
        EventSequence::new(1),
        model_time(40),
        ExecutionEventPayload::PermitUsed {
            evidence,
            remaining_uses: 1,
        },
    )
    .expect("permit event is coherent");

    let decoded = decode_execution_event(
        encode_execution_event(&event).expect("resource-bound evidence encodes"),
    )
    .expect("resource-bound evidence decodes");
    assert_eq!(decoded, event);
    assert!(matches!(
        decoded.payload(),
        ExecutionEventPayload::PermitUsed { evidence, .. }
            if evidence.resource_lease() == Some(lease)
    ));
    let decoded_permit = decode_execution_event(
        encode_execution_event(&permit_event).expect("resource-bound issuance encodes"),
    )
    .expect("resource-bound issuance decodes");
    assert!(matches!(
        decoded_permit.payload(),
        ExecutionEventPayload::PermitIssued {
            resource_lease: Some(decoded_lease),
            ..
        } if decoded_lease == lease
    ));
}

#[test]
fn malformed_resource_lease_evidence_is_rejected_before_replay() {
    let execution = ExecutionId::from_u128(61);
    let source = StateSourceId::from_u128(62);
    let authority = AuthorityEvaluation::new(
        AuthorityId::from_u128(63),
        PrincipalId::from_u128(64),
        kinetra_core::CapabilityId::from_u128(65),
        DeviceId::from_u128(66),
        model_time(10),
        model_time(100),
    )
    .expect("authority evidence is coherent");
    let grant = AuthorityDecision::Allow {
        evaluation: authority,
    }
    .into_grant()
    .expect("authority grant is coherent");
    let intent_evidence = PermitStateEvidence::from_intent_decision(&IntentSafetyDecision::Allow {
        evaluation: SafetyEvaluation::new(model_time(10), source, StateVersion::new(1)),
        intent: (),
    })
    .expect("intent evidence is coherent");
    let request = ResourceRequest::new(
        ResourceId::from_u128(67),
        ResourceGeneration::new(1).expect("generation is non-zero"),
        execution,
        ResourceCapacity::new(1).expect("units are non-zero"),
        1,
        model_time(20),
        model_time(90),
    )
    .expect("resource request is coherent");
    let lease = ResourceLease::from_request(request, model_time(20));
    let validity = PermitValidity::new(
        model_time(20),
        model_time(80),
        PermitUseLimit::new(2).expect("use limit is non-zero"),
    )
    .expect("validity is coherent");
    let mut permit = ExecutionPermit::issue_with_resource(
        execution,
        IntentId::from_u128(68),
        grant,
        OrphanBehavior::ControlledStop,
        validity,
        intent_evidence,
        lease,
    )
    .expect("permit is coherent");
    let approved = CommandSafetyDecision::Allow {
        action: (),
        evaluation: SafetyEvaluation::new(model_time(30), source, StateVersion::new(2)),
    }
    .into_approved(ActionId::from_u128(69))
    .expect("approval is coherent");
    let evidence = permit
        .authorize(approved, model_time(40))
        .expect("permit use is live")
        .evidence();
    let event = ExecutionEvent::new(
        EventId::from_u128(70),
        EpisodeId::from_u128(71),
        execution,
        EventSequence::FIRST,
        model_time(40),
        ExecutionEventPayload::PermitUsed {
            evidence,
            remaining_uses: 1,
        },
    )
    .expect("event is coherent");
    let mut malformed = encode_execution_event(&event).expect("evidence encodes");
    if let Some(kinetra_protocol::wire::execution_event::Payload::PermitUsed(permit_used)) =
        malformed.payload.as_mut()
    {
        permit_used
            .evidence
            .as_mut()
            .expect("permit evidence is present")
            .resource_lease
            .as_mut()
            .expect("resource lease is present")
            .units = 0;
    } else {
        panic!("encoded event is not permit evidence");
    }
    assert!(decode_execution_event(malformed).is_err());
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the receipt fixture keeps every cross-process causal field visible"
)]
fn gripper_observation_and_receipt_round_trip_with_causal_metrics() {
    let execution = ExecutionId::from_u128(81);
    let source = StateSourceId::from_u128(82);
    let authority = AuthorityEvaluation::new(
        AuthorityId::from_u128(83),
        PrincipalId::from_u128(84),
        kinetra_core::CapabilityId::from_u128(85),
        DeviceId::from_u128(86),
        model_time(10),
        model_time(100),
    )
    .expect("authority evidence is coherent");
    let grant = AuthorityDecision::Allow {
        evaluation: authority,
    }
    .into_grant()
    .expect("authority grant is coherent");
    let intent_evidence = PermitStateEvidence::from_intent_decision(&IntentSafetyDecision::Allow {
        evaluation: SafetyEvaluation::new(model_time(10), source, StateVersion::new(1)),
        intent: (),
    })
    .expect("intent evidence is coherent");
    let validity = PermitValidity::new(
        model_time(20),
        model_time(80),
        PermitUseLimit::new(2).expect("use limit is non-zero"),
    )
    .expect("validity is coherent");
    let mut permit = ExecutionPermit::issue(
        execution,
        IntentId::from_u128(87),
        grant,
        OrphanBehavior::HoldPosition,
        validity,
        intent_evidence,
    )
    .expect("permit is coherent");
    let approved = CommandSafetyDecision::Allow {
        action: (),
        evaluation: SafetyEvaluation::new(model_time(30), source, StateVersion::new(2)),
    }
    .into_approved(ActionId::from_u128(88))
    .expect("approval is coherent");
    let action_evidence = permit
        .authorize(approved, model_time(40))
        .expect("permit use is live")
        .evidence();
    let acknowledgement = DeviceDispatchAck::new(
        DeviceId::from_u128(86),
        execution,
        IntentId::from_u128(87),
        ActionId::from_u128(88),
        model_time(40),
        model_time(45),
    )
    .expect("acknowledgement is coherent");
    let observation = GripperObservation::new(
        DeviceId::from_u128(86),
        model_time(50),
        GripperWidth::new(80.0).expect("width is valid"),
        GripperForce::new(0.0).expect("force is valid"),
        GripperVelocity::new(0.0).expect("velocity is valid"),
        false,
    );
    let verification = VerifiedGripperEvidence::new(
        observation,
        None,
        None,
        None,
        0.0,
        None,
        kinetra_core::VerificationConclusion::Verified,
        model_time(60),
    )
    .expect("verification is coherent");
    let receipt = kinetra_core::ExecutionReceipt::new(
        action_evidence,
        acknowledgement,
        observation,
        verification,
        model_time(70),
    )
    .expect("receipt is coherent");
    let decoded = decode_verified_gripper_receipt(encode_verified_gripper_receipt(&receipt))
        .expect("gripper receipt decodes");
    assert_eq!(decoded, receipt);
    let mut tampered = encode_verified_gripper_receipt(&receipt);
    tampered
        .verified_observation
        .as_mut()
        .expect("verified observation is present")
        .width_millimetres = 79.0;
    assert!(decode_verified_gripper_receipt(tampered).is_err());

    let event = ExecutionEvent::new(
        EventId::from_u128(89),
        EpisodeId::from_u128(90),
        execution,
        EventSequence::FIRST,
        model_time(50),
        ExecutionEventPayload::GripperObserved { observation },
    )
    .expect("gripper observation event is coherent");
    let decoded_event = decode_execution_event(
        encode_execution_event(&event).expect("gripper observation encodes"),
    )
    .expect("gripper observation decodes");
    assert_eq!(decoded_event, event);

    let mismatch = GripperMismatchEvidence::new(
        GripperBoundStatus::Exceeded,
        GripperBoundStatus::WithinTolerance,
        Some(GripperBoundStatus::Exceeded),
    );
    assert!(
        VerifiedGripperEvidence::new(
            observation,
            Some(70.0),
            Some(10.0),
            Some(1.0),
            0.0,
            Some(mismatch),
            kinetra_core::VerificationConclusion::OutcomeMismatch,
            model_time(60),
        )
        .is_ok()
    );
}

fn overwrite_u16(bytes: &mut [u8; HEADER_LEN], offset: usize, value: u16) {
    bytes[offset..offset + 2].copy_from_slice(&value.to_be_bytes());
}

fn overwrite_u32(bytes: &mut [u8; HEADER_LEN], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
}

#[test]
fn fixed_header_round_trips_concrete_body() {
    let body = wire::Hello {
        challenge: vec![7; 32],
        role: "sim-worker".into(),
        configuration_digest: vec![8; 32],
    };
    let mut bytes = Vec::new();
    FrameWriter::new(runtime(), generation())
        .write(&mut bytes, MessageKind::Hello, correlation(), &body)
        .expect("encode frame");
    assert_eq!(&bytes[..4], b"KTR4");
    assert_eq!(bytes.len(), HEADER_LEN + body.encoded_len());

    let received = FrameReader::new(runtime(), generation())
        .read::<wire::Hello>(&mut Cursor::new(bytes), MessageKind::Hello)
        .expect("decode frame");
    assert_eq!(received.header.runtime_id(), runtime());
    assert_eq!(received.header.generation_id(), generation());
    assert_eq!(received.body, body);
}

#[test]
fn heterogeneous_model_frames_use_dedicated_concrete_kinds() {
    let request = wire::ModelStateInferenceRequest { input: None };
    let mut bytes = Vec::new();
    FrameWriter::new(runtime(), generation())
        .write(
            &mut bytes,
            MessageKind::ModelStateInferenceRequest,
            correlation(),
            &request,
        )
        .expect("encode heterogeneous model request frame");
    let received = FrameReader::new(runtime(), generation())
        .read::<wire::ModelStateInferenceRequest>(
            &mut Cursor::new(bytes),
            MessageKind::ModelStateInferenceRequest,
        )
        .expect("decode heterogeneous model request frame");
    assert_eq!(received.body, request);
    assert_eq!(
        MessageKind::try_from(17),
        Ok(MessageKind::ModelStateInferenceResult)
    );
}

#[test]
fn heterogeneous_model_episode_events_round_trip_without_payload_bytes() {
    let input = model_input();
    let requested = ExecutionEvent::new(
        EventId::from_u128(20),
        EpisodeId::from_u128(21),
        input.execution_id(),
        EventSequence::FIRST,
        model_time(10),
        ExecutionEventPayload::ModelStateInferenceRequested { input },
    )
    .expect("request event is coherent");
    let requested_wire = encode_execution_event(&requested).expect("request event encodes");
    let requested_decoded = decode_execution_event(requested_wire).expect("request decodes");
    assert_eq!(requested_decoded, requested);

    let receipt = ModelStateTransportReceipt::completed(input, model_time(20))
        .expect("result is before deadline");
    let completed = ExecutionEvent::new(
        EventId::from_u128(22),
        EpisodeId::from_u128(21),
        input.execution_id(),
        EventSequence::new(1),
        model_time(20),
        ExecutionEventPayload::ModelStateInferenceCompleted { receipt },
    )
    .expect("result event is coherent");
    let completed_wire = encode_execution_event(&completed).expect("result event encodes");
    let completed_decoded = decode_execution_event(completed_wire).expect("result decodes");
    assert_eq!(completed_decoded, completed);
}

#[test]
fn header_rejects_wrong_generation_before_body_read() {
    let header = Header::new(
        MessageKind::GracefulShutdown,
        runtime(),
        generation(),
        correlation(),
        ProtocolSequence::new(1).expect("non-zero"),
        0,
    )
    .expect("header");
    let mut reader = FrameReader::new(runtime(), RuntimeGenerationId::new(9).expect("non-zero"));
    let error = reader
        .read::<wire::GracefulShutdown>(
            &mut Cursor::new(header.encode()),
            MessageKind::GracefulShutdown,
        )
        .expect_err("generation mismatch");
    assert!(matches!(
        error,
        FrameIoError::Header(HeaderError::GenerationMismatch)
    ));
}

#[test]
fn body_limit_is_exact() {
    assert!(
        Header::new(
            MessageKind::Hello,
            runtime(),
            generation(),
            correlation(),
            ProtocolSequence::new(1).expect("non-zero"),
            MAX_BODY_LEN,
        )
        .is_ok()
    );
    assert_eq!(
        Header::new(
            MessageKind::Hello,
            runtime(),
            generation(),
            correlation(),
            ProtocolSequence::new(1).expect("non-zero"),
            MAX_BODY_LEN + 1,
        ),
        Err(HeaderError::BodyTooLarge(MAX_BODY_LEN + 1))
    );
}

#[test]
fn sequence_does_not_wrap() {
    let sequence = ProtocolSequence::new(u64::MAX).expect("non-zero");
    assert_eq!(sequence.checked_next(), Err(HeaderError::SequenceExhausted));
}

#[test]
fn fixed_preamble_fields_fail_closed() {
    let cases: &[(usize, u16, HeaderError)] = &[
        (4, 2, HeaderError::HeaderVersion(2)),
        (6, 79, HeaderError::HeaderLength(79)),
        (
            8,
            PROTOCOL_MAJOR + 1,
            HeaderError::ProtocolVersion {
                major: PROTOCOL_MAJOR + 1,
                minor: PROTOCOL_MINOR,
            },
        ),
        (12, u16::MAX, HeaderError::UnknownMessageKind(u16::MAX)),
        (14, 1, HeaderError::Flags(1)),
    ];

    for (offset, value, expected) in cases {
        let mut bytes = shutdown_header();
        overwrite_u16(&mut bytes, *offset, *value);
        assert_eq!(Header::decode(&bytes, context()), Err(expected.clone()));
    }

    let mut wrong_magic = shutdown_header();
    wrong_magic[0] = b'X';
    assert_eq!(
        Header::decode(&wrong_magic, context()),
        Err(HeaderError::Magic)
    );
}

#[test]
fn zero_identity_and_sequence_fields_fail_closed() {
    let cases = [
        (16..32, HeaderError::ZeroRuntimeId),
        (32..48, HeaderError::ZeroGenerationId),
        (48..64, HeaderError::ZeroCorrelationId),
        (64..72, HeaderError::ZeroSequence),
    ];

    for (range, expected) in cases {
        let mut bytes = shutdown_header();
        bytes[range].fill(0);
        assert_eq!(Header::decode(&bytes, context()), Err(expected));
    }
}

#[test]
fn skipped_sequence_is_rejected_before_semantic_admission() {
    let mut bytes = shutdown_header();
    bytes[64..72].copy_from_slice(&2_u64.to_be_bytes());
    assert_eq!(
        Header::decode(&bytes, context()),
        Err(HeaderError::Sequence {
            expected: 1,
            actual: 2,
        })
    );
}

#[test]
fn duplicate_sequence_is_rejected_before_semantic_admission() {
    let frame = shutdown_header();
    let mut stream = Vec::with_capacity(HEADER_LEN * 2);
    stream.extend_from_slice(&frame);
    stream.extend_from_slice(&frame);
    let mut cursor = Cursor::new(stream);
    let mut reader = FrameReader::new(runtime(), generation());

    reader
        .read::<wire::GracefulShutdown>(&mut cursor, MessageKind::GracefulShutdown)
        .expect("first sequence");
    let error = reader
        .read::<wire::GracefulShutdown>(&mut cursor, MessageKind::GracefulShutdown)
        .expect_err("duplicate sequence");
    assert!(matches!(
        error,
        FrameIoError::Header(HeaderError::Sequence {
            expected: 2,
            actual: 1,
        })
    ));
}

#[test]
fn oversized_body_and_reserved_bytes_fail_during_header_validation() {
    let mut oversized = shutdown_header();
    overwrite_u32(
        &mut oversized,
        72,
        u32::try_from(MAX_BODY_LEN + 1).expect("fixed body limit fits u32"),
    );
    assert_eq!(
        Header::decode(&oversized, context()),
        Err(HeaderError::BodyTooLarge(MAX_BODY_LEN + 1))
    );

    let mut reserved = shutdown_header();
    overwrite_u32(&mut reserved, 76, 1);
    assert_eq!(
        Header::decode(&reserved, context()),
        Err(HeaderError::Reserved(1))
    );
}

#[test]
fn concrete_body_kind_never_falls_back_to_an_alternate_schema() {
    let mut bytes = Vec::new();
    FrameWriter::new(runtime(), generation())
        .write(
            &mut bytes,
            MessageKind::GracefulShutdown,
            correlation(),
            &wire::GracefulShutdown {},
        )
        .expect("encode frame");

    let error = FrameReader::new(runtime(), generation())
        .read::<wire::Hello>(&mut Cursor::new(bytes), MessageKind::Hello)
        .expect_err("kind mismatch");
    assert!(matches!(
        error,
        FrameIoError::UnexpectedKind {
            expected: MessageKind::Hello,
            actual: MessageKind::GracefulShutdown,
        }
    ));
}

#[test]
fn truncated_body_is_a_bounded_io_failure() {
    let header = Header::new(
        MessageKind::Hello,
        runtime(),
        generation(),
        correlation(),
        ProtocolSequence::FIRST,
        1,
    )
    .expect("bounded header");

    let error = FrameReader::new(runtime(), generation())
        .read::<wire::Hello>(&mut Cursor::new(header.encode()), MessageKind::Hello)
        .expect_err("truncated body");
    assert!(matches!(
        error,
        FrameIoError::Io(ref io_error)
            if io_error.kind() == std::io::ErrorKind::UnexpectedEof
    ));
}

#[test]
fn malformed_protobuf_body_is_a_typed_decode_failure() {
    let header = Header::new(
        MessageKind::Hello,
        runtime(),
        generation(),
        correlation(),
        ProtocolSequence::FIRST,
        1,
    )
    .expect("bounded header");
    let mut bytes = header.encode().to_vec();
    bytes.push(0x80);

    let error = FrameReader::new(runtime(), generation())
        .read::<wire::Hello>(&mut Cursor::new(bytes), MessageKind::Hello)
        .expect_err("malformed protobuf");
    assert!(matches!(error, FrameIoError::Decode(_)));
}

#[test]
fn committed_schema_digest_detects_stale_generated_code() {
    let bytes = include_bytes!("../proto/kinetra/control/v1/control.proto");
    let actual: [u8; 32] = Sha256::digest(bytes).into();
    assert_eq!(actual, kinetra_protocol::CONTROL_V1_SCHEMA_SHA256);
}

#[test]
fn committed_agent_schema_digest_detects_stale_generated_code() {
    let bytes = include_bytes!("../proto/kinetra/agent/v1/agent.proto");
    let actual: [u8; 32] = Sha256::digest(bytes).into();
    assert_eq!(actual, kinetra_protocol::AGENT_V1_SCHEMA_SHA256);
}

#[test]
fn joint_state_event_roundtrip_preserves_signed_quantities_and_rejects_invalid_wire_values() {
    use kinetra_core::{JointAngle, JointCurrent, JointObservation, JointState, JointVelocity};
    let state = JointState::new(
        JointObservation::new(
            DeviceId::from_u128(70),
            model_time(50),
            JointAngle::new(-0.3).expect("angle"),
            JointVelocity::new(-0.2).expect("velocity"),
            JointCurrent::new(-0.1).expect("signed electrical current"),
        ),
        StateSourceId::from_u128(71),
        StateVersion::new(9),
        model_time(100),
    )
    .expect("coherent state");
    let event = failure_event(&ExecutionEventPayload::JointObserved { state });
    assert_eq!(
        event.kind(),
        kinetra_core::ExecutionEventKind::JointObserved
    );
    assert_eq!(event.evidence_at(), model_time(50));
    let encoded = encode_execution_event(&event).expect("encode");
    let bytes = encoded.encode_to_vec();
    let decoded = wire::ExecutionEvent::decode(bytes.as_slice()).expect("Protobuf decode");
    assert_eq!(
        decode_execution_event(decoded).expect("domain decode"),
        event
    );
    for mutation in 0..7 {
        let mut malformed = encoded.clone();
        let Some(wire::execution_event::Payload::JointObserved(value)) = malformed.payload.as_mut()
        else {
            panic!("joint payload expected");
        };
        match mutation {
            0 => value.position_radians = f64::NAN,
            1 => value.velocity_radians_per_second = f64::INFINITY,
            2 => value.current_amperes = f64::NEG_INFINITY,
            3 => value.valid_until = value.observed_at.clone(),
            4 => value.state_source = vec![1],
            5 => value.observed_at = None,
            _ => value.valid_until = None,
        }
        assert!(
            decode_execution_event(malformed).is_err(),
            "invalid joint mutation {mutation}"
        );
    }
}

#[test]
fn live_peer_without_joint_evidence_support_is_rejected_at_header_boundary() {
    let mut bytes = shutdown_header();
    bytes[10..12].copy_from_slice(&(PROTOCOL_MINOR - 1).to_be_bytes());
    assert_eq!(
        Header::decode(&bytes, context()),
        Err(HeaderError::ProtocolVersion {
            major: PROTOCOL_MAJOR,
            minor: PROTOCOL_MINOR - 1
        })
    );
}

fn joint_proposal_event(target: f64) -> ExecutionEvent {
    use kinetra_core::{
        CancellationSupport, CapabilityDescriptor, CapabilityEvidence, CapabilityId,
        ConfigurationRevision, Health, HealthStatus, InvocationId, JointAngle, JointIntent,
        LifecycleState, OperatingMode, SessionId, SkillContext, SkillDescriptor, SkillId,
        SkillRequirementLimit, SkillRevision,
    };
    let capability = CapabilityId::from_u128(1);
    let skill = SkillId::from_u128(2);
    let revision = SkillRevision::new(1).expect("revision");
    let descriptor = SkillDescriptor::new(
        skill,
        revision,
        &[capability],
        SkillRequirementLimit::new(1).expect("limit"),
        CancellationSupport::Supported,
    )
    .expect("skill");
    let availability = CapabilityDescriptor::new(
        capability,
        DeviceId::from_u128(3),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        true,
    )
    .evaluate(
        CapabilityEvidence::new(
            Health::new(HealthStatus::Healthy, model_time(10)),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            Some(ConfigurationRevision::new(1)),
            model_time(100),
        )
        .expect("evidence"),
        model_time(20),
    )
    .expect("availability");
    let context = SkillContext::new(
        InvocationId::from_u128(4),
        ExecutionId::from_u128(22),
        IntentId::from_u128(5),
        skill,
        revision,
        PrincipalId::from_u128(6),
        SessionId::from_u128(7),
        capability,
        model_time(10),
        model_time(90),
        availability,
    )
    .expect("context");
    let proposal = context
        .propose(
            &descriptor,
            JointIntent::MoveTo(JointAngle::new(target).expect("target")),
            model_time(20),
        )
        .expect("proposal");
    failure_event(&ExecutionEventPayload::JointIntentProposed { proposal })
}

#[test]
fn joint_proposal_wire_requires_explicit_finite_target_and_coherent_identity_and_time() {
    for target in [-0.3, 0.0, 0.3] {
        let event = joint_proposal_event(target);
        let encoded = encode_execution_event(&event).expect("encode");
        let bytes = encoded.encode_to_vec();
        assert_eq!(
            decode_execution_event(wire::ExecutionEvent::decode(bytes.as_slice()).expect("bytes"))
                .expect("domain"),
            event
        );
        for mutation in 0..7 {
            let mut malformed = encoded.clone();
            let Some(wire::execution_event::Payload::JointIntentProposed(value)) =
                malformed.payload.as_mut()
            else {
                panic!("joint proposal");
            };
            match mutation {
                0 => value.target_radians = None,
                1 => value.target_radians = Some(f64::NAN),
                2 => value.revision = 0,
                3 => value.deadline = value.proposed_at.clone(),
                4 => value.execution_id = 99_u128.to_be_bytes().to_vec(),
                5 => value.session_id = vec![1],
                _ => value.availability = None,
            }
            assert!(
                decode_execution_event(malformed).is_err(),
                "mutation {mutation}"
            );
        }
    }
}

#[test]
fn joint_command_evidence_preserves_action_and_rejects_invalid_handoff_windows() {
    use kinetra_core::{JointAction, JointCommandEvidence, JointVelocity};
    let grant = AuthorityDecision::Allow {
        evaluation: AuthorityEvaluation::new(
            AuthorityId::from_u128(1),
            PrincipalId::from_u128(2),
            kinetra_core::CapabilityId::from_u128(3),
            DeviceId::from_u128(4),
            model_time(10),
            model_time(100),
        )
        .expect("authority"),
    }
    .into_grant()
    .expect("grant");
    let evaluation = SafetyEvaluation::new(
        model_time(20),
        StateSourceId::from_u128(5),
        StateVersion::new(1),
    );
    let state = PermitStateEvidence::from_intent_decision(&IntentSafetyDecision::Allow {
        evaluation,
        intent: (),
    })
    .expect("state");
    for action in [
        JointAction::Stop,
        JointAction::Velocity(JointVelocity::ZERO),
        JointAction::Velocity(JointVelocity::new(-0.2).expect("finite")),
        JointAction::Velocity(JointVelocity::new(0.2).expect("finite")),
    ] {
        let mut permit = ExecutionPermit::issue(
            ExecutionId::from_u128(22),
            IntentId::from_u128(6),
            grant,
            OrphanBehavior::ControlledStop,
            PermitValidity::new(
                model_time(20),
                model_time(80),
                PermitUseLimit::new(1).expect("one"),
            )
            .expect("validity"),
            state,
        )
        .expect("permit");
        let approved = CommandSafetyDecision::Allow { action, evaluation }
            .into_approved(ActionId::from_u128(7))
            .expect("approval");
        let token = permit.authorize(approved, model_time(20)).expect("use");
        for deadline in [
            model_time(19),
            model_time(20),
            model_time(81),
            Timestamp::from_nanos(ClockDomain::monotonic(78).expect("clock"), 40),
        ] {
            assert!(JointCommandEvidence::new(action, token.evidence(), deadline).is_err());
        }
        let command =
            JointCommandEvidence::new(action, token.evidence(), model_time(40)).expect("window");
        assert_eq!(command.action(), action);
        assert_stop_reservation_wire(&command);
        let event = failure_event(&ExecutionEventPayload::JointCommandPrepared { command });
        let encoded = encode_execution_event(&event).expect("encode");
        let bytes = encoded.encode_to_vec();
        assert_eq!(
            decode_execution_event(wire::ExecutionEvent::decode(bytes.as_slice()).expect("bytes"))
                .expect("decode"),
            event
        );
        for mutation in 0..7 {
            let mut malformed = encoded.clone();
            let Some(wire::execution_event::Payload::JointCommandPrepared(value)) =
                malformed.payload.as_mut()
            else {
                panic!("command");
            };
            match mutation {
                0 => value.action = None,
                1 => {
                    value.action = Some(
                        wire::joint_command_prepared::Action::VelocityRadiansPerSecond(f64::NAN),
                    );
                }
                2 => value.dispatch_before = None,
                3 => {
                    value.dispatch_before =
                        value.evidence.as_ref().expect("evidence").used_at.clone();
                }
                4 => value.dispatch_before = encoded.recorded_at.clone(),
                5 => value.evidence = None,
                _ => malformed.execution_id = 99_u128.to_be_bytes().to_vec(),
            }
            assert!(
                decode_execution_event(malformed).is_err(),
                "mutation {mutation}"
            );
        }
    }
}

fn assert_stop_reservation_wire(command: &kinetra_core::JointCommandEvidence) {
    let event = failure_event(&ExecutionEventPayload::JointStopReserved {
        primary_action_id: ActionId::from_u128(99),
        stop: *command,
    });
    let encoded = encode_execution_event(&event).expect("encode reservation");
    let bytes = encoded.encode_to_vec();
    let decoded =
        decode_execution_event(wire::ExecutionEvent::decode(bytes.as_slice()).expect("bytes"));
    if command.action() != kinetra_core::JointAction::Stop {
        assert!(decoded.is_err());
        return;
    }
    assert_eq!(decoded.expect("Stop reservation"), event);
    for mutation in 0..4 {
        let mut malformed = encoded.clone();
        let Some(wire::execution_event::Payload::JointStopReserved(value)) =
            malformed.payload.as_mut()
        else {
            panic!("reservation");
        };
        match mutation {
            0 => {
                value.primary_action_id = command
                    .permit()
                    .action_id()
                    .as_u128()
                    .to_be_bytes()
                    .to_vec();
            }
            1 => value.primary_action_id = vec![1],
            2 => value.stop = None,
            _ => malformed.execution_id = 99_u128.to_be_bytes().to_vec(),
        }
        assert!(
            decode_execution_event(malformed).is_err(),
            "mutation {mutation}"
        );
    }
}

#[test]
fn arrival_stop_submission_wire_retains_distinct_ids_and_finite_completion_window() {
    let event = failure_event(&ExecutionEventPayload::JointArrivalStopSubmitted {
        primary_action_id: ActionId::from_u128(1),
        stop_action_id: ActionId::from_u128(2),
        submitted_at: model_time(20),
        complete_before: model_time(40),
    });
    let encoded = encode_execution_event(&event).expect("encode");
    let bytes = encoded.encode_to_vec();
    assert_eq!(
        decode_execution_event(wire::ExecutionEvent::decode(bytes.as_slice()).expect("bytes"))
            .expect("decode"),
        event
    );
    for mutation in 0..5 {
        let mut malformed = encoded.clone();
        let Some(wire::execution_event::Payload::JointArrivalStopSubmitted(value)) =
            malformed.payload.as_mut()
        else {
            panic!("arrival event");
        };
        match mutation {
            0 => value.stop_action_id.clone_from(&value.primary_action_id),
            1 => value.primary_action_id = vec![1],
            2 => value.submitted_at = None,
            3 => value.complete_before = None,
            _ => value.complete_before.clone_from(&value.submitted_at),
        }
        assert!(
            decode_execution_event(malformed).is_err(),
            "mutation {mutation}"
        );
    }
}

fn joint_failed_event() -> ExecutionEvent {
    failure_event(&ExecutionEventPayload::JointCompletionReceived {
        completion: kinetra_core::JointDeviceCompletion::Failed {
            action_id: ActionId::from_u128(31),
            detected_at: model_time(50),
            reason: kinetra_core::JointDeviceFailure::Expired,
        },
        received_at: model_time(60),
    })
}

#[test]
fn joint_completion_wire_roundtrips_every_owner_outcome() {
    use kinetra_core::{JointDeviceCompletion as Completion, JointDeviceFailure as Failure};
    let ack = DeviceDispatchAck::new(
        DeviceId::from_u128(30),
        ExecutionId::from_u128(22),
        IntentId::from_u128(32),
        ActionId::from_u128(31),
        model_time(40),
        model_time(50),
    )
    .expect("ACK");
    let mut completions = vec![
        Completion::Acknowledged(ack),
        Completion::Superseded {
            action_id: ActionId::from_u128(31),
            superseded_at: model_time(50),
        },
    ];
    completions.extend(
        [
            Failure::Transport,
            Failure::Timeout,
            Failure::Clock,
            Failure::Expired,
            Failure::Rejected,
        ]
        .map(|reason| Completion::Failed {
            action_id: ActionId::from_u128(31),
            detected_at: model_time(50),
            reason,
        }),
    );
    for completion in completions {
        let event = failure_event(&ExecutionEventPayload::JointCompletionReceived {
            completion,
            received_at: model_time(60),
        });
        assert_eq!(event.evidence_at(), model_time(60));
        let bytes = encode_execution_event(&event)
            .expect("encode")
            .encode_to_vec();
        let wire = wire::ExecutionEvent::decode(bytes.as_slice()).expect("protobuf");
        assert_eq!(decode_execution_event(wire).expect("domain"), event);
    }
}

#[test]
fn joint_completion_wire_rejects_missing_unknown_and_impossible_evidence() {
    let encoded = encode_execution_event(&joint_failed_event()).expect("encode");
    for mutation in 0..9 {
        let mut malformed = encoded.clone();
        let Some(wire::execution_event::Payload::JointCompletionReceived(value)) =
            malformed.payload.as_mut()
        else {
            panic!("joint completion");
        };
        if mutation == 0 {
            value.completion = None;
        } else if mutation == 1 {
            value.received_at = None;
        } else {
            let Some(wire::joint_completion_received::Completion::Failed(failure)) =
                value.completion.as_mut()
            else {
                panic!("failure");
            };
            match mutation {
                2 => failure.reason = 0,
                3 => failure.reason = 99,
                4 => failure.action_id = vec![1],
                5 => failure.detected_at = None,
                6 => failure.detected_at.as_mut().expect("time").nanos = 61,
                7 => failure.detected_at.as_mut().expect("time").nanos = 101,
                _ => value.received_at.as_mut().expect("time").nanos = 101,
            }
        }
        assert!(
            decode_execution_event(malformed).is_err(),
            "mutation {mutation}"
        );
    }
}

#[test]
fn joint_completion_event_rejects_foreign_clock_and_ack_execution() {
    use kinetra_core::JointDeviceCompletion as Completion;
    let foreign = Timestamp::from_nanos(ClockDomain::monotonic(78).expect("clock"), 50);
    let wrong_ack = DeviceDispatchAck::new(
        DeviceId::from_u128(30),
        ExecutionId::from_u128(999),
        IntentId::from_u128(32),
        ActionId::from_u128(31),
        model_time(40),
        model_time(50),
    )
    .expect("ACK");
    for completion in [
        Completion::Acknowledged(wrong_ack),
        Completion::Superseded {
            action_id: ActionId::from_u128(31),
            superseded_at: foreign,
        },
        Completion::Failed {
            action_id: ActionId::from_u128(31),
            detected_at: foreign,
            reason: kinetra_core::JointDeviceFailure::Clock,
        },
    ] {
        assert!(
            ExecutionEvent::new(
                EventId::from_u128(20),
                EpisodeId::from_u128(21),
                ExecutionId::from_u128(22),
                EventSequence::FIRST,
                model_time(100),
                ExecutionEventPayload::JointCompletionReceived {
                    completion,
                    received_at: model_time(60)
                }
            )
            .is_err()
        );
    }
}

#[test]
fn joint_holding_deadline_wire_preserves_identity_and_rejects_invalid_chronology() {
    let event = failure_event(&ExecutionEventPayload::JointHoldingDeadlineReached {
        action_id: ActionId::from_u128(31),
        deadline: model_time(50),
        detected_at: model_time(60),
    });
    assert_eq!(event.evidence_at(), model_time(60));
    let encoded = encode_execution_event(&event).expect("encode");
    let bytes = encoded.encode_to_vec();
    assert_eq!(
        decode_execution_event(wire::ExecutionEvent::decode(bytes.as_slice()).expect("protobuf"))
            .expect("domain"),
        event
    );
    for mutation in 0..6 {
        let mut malformed = encoded.clone();
        let Some(wire::execution_event::Payload::JointHoldingDeadlineReached(value)) =
            malformed.payload.as_mut()
        else {
            panic!("holding deadline");
        };
        match mutation {
            0 => value.action_id = vec![1],
            1 => value.deadline = None,
            2 => value.detected_at = None,
            3 => value.detected_at.as_mut().expect("time").nanos = 49,
            4 => value.detected_at.as_mut().expect("time").nanos = 101,
            _ => value.deadline.as_mut().expect("time").clock_id = vec![9; 16],
        }
        assert!(
            decode_execution_event(malformed).is_err(),
            "mutation {mutation}"
        );
    }
}

#[test]
fn fault_stop_binding_wire_preserves_prior_submission_without_resetting_deadline() {
    for bound in [40, 60] {
        let event = failure_event(&ExecutionEventPayload::JointFaultStopBound {
            primary_action_id: ActionId::from_u128(30),
            stop_action_id: ActionId::from_u128(31),
            submitted_at: model_time(40),
            complete_before: model_time(50),
            bound_at: model_time(bound),
        });
        let encoded = encode_execution_event(&event).expect("encode");
        let bytes = encoded.encode_to_vec();
        assert_eq!(
            decode_execution_event(
                wire::ExecutionEvent::decode(bytes.as_slice()).expect("protobuf")
            )
            .expect("domain"),
            event
        );
        for mutation in 0..8 {
            let mut bad = encoded.clone();
            let Some(wire::execution_event::Payload::JointFaultStopBound(value)) =
                bad.payload.as_mut()
            else {
                panic!("binding");
            };
            match mutation {
                0 => value.stop_action_id.clone_from(&value.primary_action_id),
                1 => value.primary_action_id = vec![1],
                2 => value.submitted_at = None,
                3 => value.complete_before = None,
                4 => value.bound_at = None,
                5 => value.complete_before.as_mut().expect("time").nanos = 40,
                6 => value.bound_at.as_mut().expect("time").nanos = 39,
                _ => value.bound_at.as_mut().expect("time").clock_id = vec![9; 16],
            }
            assert!(decode_execution_event(bad).is_err(), "mutation {mutation}");
        }
    }
}

#[test]
fn joint_owner_failure_wire_preserves_each_reason_and_distinct_supervision_time() {
    use kinetra_core::{JointDeviceCompletion as Completion, JointDeviceFailure as Failure};
    let completions = [
        Failure::Transport,
        Failure::Timeout,
        Failure::Clock,
        Failure::Expired,
        Failure::Rejected,
    ]
    .map(|reason| Completion::Failed {
        action_id: ActionId::from_u128(31),
        detected_at: model_time(50),
        reason,
    });
    for completion in completions.into_iter().chain([Completion::Superseded {
        action_id: ActionId::from_u128(31),
        superseded_at: model_time(50),
    }]) {
        for detected_at in [model_time(60), model_time(70)] {
            let event = failure_event(&ExecutionEventPayload::JointOwnerFailureDetected {
                completion,
                received_at: model_time(60),
                detected_at,
            });
            assert_eq!(event.evidence_at(), detected_at);
            let bytes = encode_execution_event(&event)
                .expect("encode")
                .encode_to_vec();
            assert_eq!(
                decode_execution_event(
                    wire::ExecutionEvent::decode(bytes.as_slice()).expect("protobuf")
                )
                .expect("domain"),
                event
            );
        }
    }
}

#[test]
fn joint_owner_failure_rejects_missing_and_incoherent_supervision_evidence() {
    let event = failure_event(&ExecutionEventPayload::JointOwnerFailureDetected {
        completion: kinetra_core::JointDeviceCompletion::Failed {
            action_id: ActionId::from_u128(31),
            detected_at: model_time(50),
            reason: kinetra_core::JointDeviceFailure::Transport,
        },
        received_at: model_time(60),
        detected_at: model_time(70),
    });
    let encoded = encode_execution_event(&event).expect("encode");
    for mutation in 0..10 {
        let mut malformed = encoded.clone();
        let Some(wire::execution_event::Payload::JointOwnerFailureDetected(value)) =
            malformed.payload.as_mut()
        else {
            panic!("owner failure");
        };
        match mutation {
            0 => value.completion = None,
            1 => value.detected_at = None,
            2 => value.detected_at.as_mut().expect("time").nanos = 59,
            3 => value.detected_at.as_mut().expect("time").nanos = 101,
            4 => value.detected_at.as_mut().expect("time").clock_id = vec![9; 16],
            5 => value.completion.as_mut().expect("completion").received_at = None,
            6 => {
                value
                    .completion
                    .as_mut()
                    .expect("completion")
                    .received_at
                    .as_mut()
                    .expect("time")
                    .nanos = 49;
            }
            7 => value.completion.as_mut().expect("completion").completion = None,
            8 => {
                value
                    .completion
                    .as_mut()
                    .expect("completion")
                    .received_at
                    .as_mut()
                    .expect("time")
                    .clock_id = vec![9; 16];
            }
            _ => {
                let completion = value.completion.as_mut().expect("completion");
                let Some(wire::joint_completion_received::Completion::Failed(failed)) =
                    completion.completion.as_mut()
                else {
                    panic!("failed");
                };
                failed.reason = 99;
            }
        }
        assert!(
            decode_execution_event(malformed).is_err(),
            "mutation {mutation}"
        );
    }
    reject_ack_as_owner_failure(&encoded);
}

fn reject_ack_as_owner_failure(encoded: &wire::ExecutionEvent) {
    let ack = DeviceDispatchAck::new(
        DeviceId::from_u128(30),
        ExecutionId::from_u128(22),
        IntentId::from_u128(32),
        ActionId::from_u128(31),
        model_time(40),
        model_time(50),
    )
    .expect("ACK");
    assert!(matches!(
        ExecutionEvent::new(
            EventId::from_u128(20),
            EpisodeId::from_u128(21),
            ExecutionId::from_u128(22),
            EventSequence::FIRST,
            model_time(100),
            ExecutionEventPayload::JointOwnerFailureDetected {
                completion: kinetra_core::JointDeviceCompletion::Acknowledged(ack),
                received_at: model_time(60),
                detected_at: model_time(70),
            }
        ),
        Err(kinetra_core::EventCreationError::InvalidJointOwnerFailure)
    ));
    let acknowledgement = encode_execution_event(&failure_event(
        &ExecutionEventPayload::JointCompletionReceived {
            completion: kinetra_core::JointDeviceCompletion::Acknowledged(ack),
            received_at: model_time(60),
        },
    ))
    .expect("ACK wire");
    let Some(wire::execution_event::Payload::JointCompletionReceived(ack_wire)) =
        acknowledgement.payload
    else {
        panic!("ACK completion");
    };
    let mut malformed = encoded.clone();
    let Some(wire::execution_event::Payload::JointOwnerFailureDetected(value)) =
        malformed.payload.as_mut()
    else {
        panic!("owner failure");
    };
    value.completion = Some(ack_wire);
    assert!(decode_execution_event(malformed).is_err());
}

#[test]
fn joint_comparison_wire_distinguishes_acquisition_check_and_capture() {
    use kinetra_core::{JointAngle, JointCurrent, JointObservation, JointState, JointVelocity};
    let state = JointState::new(
        JointObservation::new(
            DeviceId::from_u128(70),
            model_time(50),
            JointAngle::ZERO,
            JointVelocity::ZERO,
            JointCurrent::ZERO,
        ),
        StateSourceId::from_u128(71),
        StateVersion::new(9),
        model_time(100),
    )
    .expect("state");
    let event = failure_event(&ExecutionEventPayload::JointObservationChecked {
        state,
        checked_at: model_time(60),
    });
    assert_eq!(event.evidence_at(), model_time(60));
    let encoded = encode_execution_event(&event).expect("encode");
    let bytes = encoded.encode_to_vec();
    assert_eq!(
        decode_execution_event(wire::ExecutionEvent::decode(bytes.as_slice()).expect("protobuf"))
            .expect("domain"),
        event
    );
    for mutation in 0..5 {
        let mut malformed = encoded.clone();
        let Some(wire::execution_event::Payload::JointObservationChecked(value)) =
            malformed.payload.as_mut()
        else {
            panic!("comparison");
        };
        match mutation {
            0 => value.state = None,
            1 => value.checked_at = None,
            2 => value.checked_at.as_mut().expect("time").nanos = 49,
            3 => value.checked_at.as_mut().expect("time").nanos = 101,
            _ => value.checked_at.as_mut().expect("time").clock_id = vec![9; 16],
        }
        assert!(
            decode_execution_event(malformed).is_err(),
            "mutation {mutation}"
        );
    }
}

#[test]
fn joint_timeout_preserves_action_phase_and_separate_supervision_time() {
    use kinetra_core::ExecutionStage;
    for action_id in [ActionId::from_u128(31), ActionId::from_u128(32)] {
        for stage in [ExecutionStage::Acknowledgement, ExecutionStage::Observation] {
            for (detected, supervised) in [(50, 50), (50, 70), (60, 80)] {
                let event = failure_event(&ExecutionEventPayload::JointCompletionDeadlineReached {
                    action_id,
                    stage,
                    deadline: model_time(50),
                    detected_at: model_time(detected),
                    supervised_at: model_time(supervised),
                });
                assert_eq!(event.evidence_at(), model_time(supervised));
                let bytes = encode_execution_event(&event)
                    .expect("encode")
                    .encode_to_vec();
                assert_eq!(
                    decode_execution_event(
                        wire::ExecutionEvent::decode(bytes.as_slice()).expect("protobuf")
                    )
                    .expect("timeout roundtrip"),
                    event
                );
            }
        }
    }
}

#[test]
fn joint_timeout_rejects_missing_reordered_foreign_clock_and_nonflight_evidence() {
    use kinetra_core::ExecutionStage;
    let event = failure_event(&ExecutionEventPayload::JointCompletionDeadlineReached {
        action_id: ActionId::from_u128(31),
        stage: ExecutionStage::Acknowledgement,
        deadline: model_time(50),
        detected_at: model_time(60),
        supervised_at: model_time(70),
    });
    for mutation in 0..13 {
        let mut bad = encode_execution_event(&event).expect("encode");
        let Some(wire::execution_event::Payload::JointCompletionDeadlineReached(value)) =
            bad.payload.as_mut()
        else {
            panic!("joint timeout payload")
        };
        match mutation {
            0 => value.action_id.clear(),
            1 => value.stage = 0,
            2 => value.stage = i32::MAX,
            3 => value.stage = wire::ExecutionStage::Supervisor as i32,
            4 => value.deadline = None,
            5 => value.detected_at = None,
            6 => value.supervised_at = None,
            7 => value.detected_at.as_mut().expect("time").nanos = 49,
            8 => value.supervised_at.as_mut().expect("time").nanos = 59,
            9 => value.supervised_at.as_mut().expect("time").nanos = 101,
            10 => value.deadline.as_mut().expect("time").clock_id = vec![9; 16],
            11 => value.detected_at.as_mut().expect("time").clock_id = vec![9; 16],
            _ => value.supervised_at.as_mut().expect("time").clock_id = vec![9; 16],
        }
        assert!(decode_execution_event(bad).is_err(), "mutation {mutation}");
    }
}

fn world_check_event(stage: kinetra_core::WorldMotionCheckStage, case: u8) -> ExecutionEvent {
    use kinetra_core::{
        WorldEntityClass, WorldEntityConfidence, WorldEntityGeometry, WorldEntityId,
        WorldEntityRecord, WorldEntitySelection, WorldMotionCheck, WorldMotionIntent,
        WorldSceneRevision,
    };
    let frame = kinetra_core::FrameId::from_u128(10);
    let pose = kinetra_core::PlanarPose::new(frame, 1.0, 2.0, 0.5).expect("finite pose");
    let record = WorldEntityRecord::new(
        WorldEntityId::from_u128(11),
        WorldEntityClass::Landmark,
        WorldEntityGeometry::point(pose),
        WorldEntityConfidence::new(0.8).expect("confidence"),
        StateVersion::new(3),
        StateSourceId::from_u128(12),
        model_time(10),
        model_time(30),
    )
    .expect("entity");
    let intent = WorldMotionIntent::new(WorldEntitySelection::new(
        record,
        WorldSceneRevision::new(4),
    ))
    .expect("intent");
    let mut current = Some(record);
    let mut revision = WorldSceneRevision::new(4);
    let mut checked_at = model_time(20);
    let mut control_frame = frame;
    let mut minimum = 0.8;
    match case {
        1 => revision = WorldSceneRevision::new(5),
        2 => current = None,
        3 => {
            current = Some(
                WorldEntityRecord::new(
                    record.entity_id(),
                    WorldEntityClass::Object,
                    WorldEntityGeometry::planar_box(pose, 0.2, 0.3).expect("box"),
                    record.confidence(),
                    record.version(),
                    record.source(),
                    record.observed_at(),
                    record.valid_until(),
                )
                .expect("changed record"),
            );
        }
        4 => checked_at = model_time(9),
        5 => checked_at = model_time(30),
        6 => control_frame = kinetra_core::FrameId::from_u128(99),
        7 => minimum = 0.9,
        _ => {}
    }
    let check = WorldMotionCheck::evaluate(
        intent,
        stage,
        control_frame,
        WorldEntityConfidence::new(minimum).expect("confidence"),
        revision,
        current,
        checked_at,
    );
    ExecutionEvent::new(
        EventId::from_u128(1),
        EpisodeId::from_u128(2),
        ExecutionId::from_u128(3),
        EventSequence::FIRST,
        checked_at,
        ExecutionEventPayload::WorldMotionChecked {
            intent_id: IntentId::from_u128(4),
            check,
        },
    )
    .expect("check event")
}

#[test]
fn world_checks_roundtrip_complete_evidence_at_every_stage_and_denial() {
    use kinetra_core::WorldMotionCheckStage as Stage;
    for stage in [
        Stage::Admission,
        Stage::Command {
            action_id: ActionId::from_u128(5),
        },
        Stage::Verification,
    ] {
        for case in 0..8 {
            let event = world_check_event(stage, case);
            assert_eq!(
                decode_execution_event(encode_execution_event(&event).expect("encode"))
                    .expect("decode"),
                event
            );
        }
    }
}

#[test]
fn world_check_decoder_rejects_forged_decision_and_missing_profile_evidence() {
    use kinetra_core::WorldMotionCheckStage;
    use kinetra_protocol::wire::execution_event::Payload;
    let encoded = encode_execution_event(&world_check_event(WorldMotionCheckStage::Admission, 0))
        .expect("encode");
    for case in 0..11 {
        let mut altered = encoded.clone();
        let Some(Payload::WorldMotionChecked(check)) = altered.payload.as_mut() else {
            panic!("check payload")
        };
        match case {
            0 => check.decision = 0,
            1 => check.decision = 99,
            2 => check.current_revision += 1,
            3 => check.current_entity = None,
            4 => check.minimum_confidence = None,
            5 => check.minimum_confidence = Some(f64::NAN),
            6 => check.control_frame_id.clear(),
            7 => check.stage = None,
            8 => {
                check
                    .selection
                    .as_mut()
                    .expect("selection")
                    .record
                    .as_mut()
                    .expect("record")
                    .confidence = None;
            }
            9 => check.current_entity.as_mut().expect("record").state_version += 1,
            _ => check.checked_at.as_mut().expect("time").nanos = 30,
        }
        assert!(decode_execution_event(altered).is_err(), "mutation {case}");
    }
}

fn world_proposal_event(deadline: u64, capability_expiry: u64) -> ExecutionEvent {
    use kinetra_core::{
        CancellationSupport, CapabilityDescriptor, CapabilityEvidence, CapabilityId,
        ConfigurationRevision, Health, HealthStatus, InvocationId, LifecycleState, OperatingMode,
        SessionId, SkillContext, SkillDescriptor, SkillId, SkillRequirementLimit, SkillRevision,
    };
    let capability = CapabilityId::from_u128(1);
    let skill = SkillId::from_u128(2);
    let revision = SkillRevision::new(1).expect("revision");
    let descriptor = SkillDescriptor::new(
        skill,
        revision,
        &[capability],
        SkillRequirementLimit::new(1).expect("limit"),
        CancellationSupport::Supported,
    )
    .expect("skill");
    let availability = CapabilityDescriptor::new(
        capability,
        DeviceId::from_u128(3),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        true,
    )
    .evaluate(
        CapabilityEvidence::new(
            Health::new(HealthStatus::Healthy, model_time(10)),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            Some(ConfigurationRevision::new(1)),
            model_time(capability_expiry),
        )
        .expect("evidence"),
        model_time(20),
    )
    .expect("availability");
    let context = SkillContext::new(
        InvocationId::from_u128(4),
        ExecutionId::from_u128(22),
        IntentId::from_u128(5),
        skill,
        revision,
        PrincipalId::from_u128(6),
        SessionId::from_u128(7),
        capability,
        model_time(10),
        model_time(deadline),
        availability,
    )
    .expect("context");
    let proposal = context
        .propose(
            &descriptor,
            {
                let ExecutionEventPayload::WorldMotionChecked { check, .. } =
                    world_check_event(kinetra_core::WorldMotionCheckStage::Admission, 0).payload()
                else {
                    panic!("check")
                };
                check.intent()
            },
            model_time(20),
        )
        .expect("proposal");
    failure_event(&ExecutionEventPayload::WorldIntentProposed { proposal })
}

#[test]
fn world_proposal_roundtrip_preserves_complete_selection_and_rejects_extended_deadlines() {
    use kinetra_protocol::wire::execution_event::Payload;
    let event = world_proposal_event(30, 100);
    let encoded = encode_execution_event(&event).expect("encode");
    assert_eq!(
        decode_execution_event(encoded.clone()).expect("decode"),
        event
    );
    for case in 0..8 {
        let mut altered = encoded.clone();
        let Some(Payload::WorldIntentProposed(value)) = altered.payload.as_mut() else {
            panic!("World proposal")
        };
        match case {
            0 => value.deadline.as_mut().expect("deadline").nanos = 31,
            1 => value.selection = None,
            2 => {
                value
                    .selection
                    .as_mut()
                    .expect("selection")
                    .record
                    .as_mut()
                    .expect("record")
                    .class = 0;
            }
            3 => {
                value
                    .selection
                    .as_mut()
                    .expect("selection")
                    .record
                    .as_mut()
                    .expect("record")
                    .class = 1;
            }
            4 => value
                .selection
                .as_mut()
                .expect("selection")
                .record
                .as_mut()
                .expect("record")
                .entity_id
                .clear(),
            5 => value.proposed_at.as_mut().expect("time").nanos = 30,
            6 => value.execution_id = vec![0; 16],
            _ => {
                value
                    .availability
                    .as_mut()
                    .expect("availability")
                    .evidence
                    .as_mut()
                    .expect("evidence")
                    .valid_until
                    .as_mut()
                    .expect("time")
                    .nanos = 25;
            }
        }
        assert!(decode_execution_event(altered).is_err(), "mutation {case}");
    }
    assert!(encode_execution_event(&world_proposal_event(31, 100)).is_err());
    assert!(encode_execution_event(&world_proposal_event(30, 25)).is_err());
}

fn world_command_event(action: kinetra_core::MotionAction) -> ExecutionEvent {
    ExecutionEvent::new(
        EventId::from_u128(1),
        EpisodeId::from_u128(2),
        ExecutionId::from_u128(3),
        EventSequence::FIRST,
        model_time(20),
        ExecutionEventPayload::WorldCommandPrepared {
            intent_id: IntentId::from_u128(4),
            action_id: ActionId::from_u128(5),
            target: kinetra_core::PlanarPose::new(
                kinetra_core::FrameId::from_u128(10),
                1.0,
                2.0,
                0.5,
            )
            .expect("target"),
            action,
            prepared_at: model_time(20),
        },
    )
    .expect("command witness")
}

#[test]
fn world_command_witness_preserves_stop_and_velocity_in_distinct_device_frame() {
    use kinetra_core::{MotionAction, PlanarVelocity};
    for action in [
        MotionAction::Stop,
        MotionAction::ApplyVelocity {
            velocity: PlanarVelocity::new(kinetra_core::FrameId::from_u128(11), 0.2, -0.1, 0.3)
                .expect("device-frame velocity"),
        },
    ] {
        let event = world_command_event(action);
        assert_eq!(
            decode_execution_event(encode_execution_event(&event).expect("encode"))
                .expect("decode"),
            event
        );
        assert_eq!(event.evidence_at(), model_time(20));
    }
}

#[test]
fn world_command_decoder_rejects_missing_or_invalid_witness_fields() {
    use kinetra_core::{MotionAction, PlanarVelocity};
    use kinetra_protocol::wire::execution_event::Payload;
    let encoded = encode_execution_event(&world_command_event(MotionAction::ApplyVelocity {
        velocity: PlanarVelocity::new(kinetra_core::FrameId::from_u128(11), 0.2, -0.1, 0.3)
            .expect("velocity"),
    }))
    .expect("encode");
    for case in 0..10 {
        let mut altered = encoded.clone();
        let Some(Payload::WorldCommandPrepared(command)) = altered.payload.as_mut() else {
            panic!("command payload")
        };
        match case {
            0 => command.intent_id.clear(),
            1 => command.action_id = vec![0; 17],
            2 => command.target = None,
            3 => command.prepared_at = None,
            4 => command.action = None,
            5 => command.target.as_mut().expect("target").x_meters = f64::NAN,
            6 => command.target.as_mut().expect("target").frame_id.clear(),
            7 => command.prepared_at.as_mut().expect("time").nanos = 21,
            8 => command.prepared_at.as_mut().expect("time").clock_id = vec![9; 16],
            _ => {
                let Some(wire::world_command_prepared::Action::ApplyVelocity(velocity)) =
                    command.action.as_mut()
                else {
                    panic!("velocity")
                };
                velocity.yaw_radians_per_second = f64::INFINITY;
            }
        }
        assert!(decode_execution_event(altered).is_err(), "mutation {case}");
    }
}

fn calibration_acceptance_wire_event() -> kinetra_core::ExecutionEvent {
    use kinetra_core::*;
    let clock = ClockDomain::simulation(7).expect("clock");
    let at = |nanos| Timestamp::from_nanos(clock, nanos);
    let calibration = PlanarImageCalibration::new(PlanarImageCalibrationSpec {
        id: PlanarCalibrationId::new(23).expect("identity"),
        source: StateSourceId::from_u128(10),
        version: StateVersion::new(1),
        observed_at: at(1),
        valid_until: at(100),
        camera_frame: FrameId::from_u128(8),
        target_frame: FrameId::from_u128(11),
        width: 64,
        height: 64,
        rectification: ImageRectification::IdealPinhole {
            configuration: BulkDataDigest::from_bytes([5; 32]),
        },
        region: CalibratedImageRegion::new(
            ImagePixel::new(1.0, 1.0).expect("lower"),
            ImagePixel::new(62.0, 62.0).expect("upper"),
        )
        .expect("region"),
        pixel_to_plane: [0.01, 0.0, 0.0, 0.0, 0.01, 0.0, 0.0, 0.0, 1.0],
    })
    .expect("calibration");
    let acceptance = CalibrationAcceptance::new(
        StateSourceId::from_u128(77),
        StateVersion::new(3),
        at(20),
        CalibrationAcceptanceChange::Accepted(calibration),
    )
    .expect("acceptance");
    ExecutionEvent::new(
        EventId::from_u128(4),
        EpisodeId::from_u128(3),
        ExecutionId::from_u128(2),
        EventSequence::new(0),
        at(21),
        ExecutionEventPayload::CalibrationAcceptanceRecorded { acceptance },
    )
    .expect("recorded original acceptance")
}

#[test]
fn calibration_acceptance_event_roundtrips_owner_time_configuration_and_all_invalidations() {
    use kinetra_core::*;
    let event = calibration_acceptance_wire_event();
    assert_eq!(
        event.kind(),
        ExecutionEventKind::CalibrationAcceptanceRecorded
    );
    assert_eq!(event.evidence_at().as_nanos(), 20);
    let encoded = kinetra_protocol::encode_execution_event(&event).expect("encode");
    assert_eq!(
        kinetra_protocol::decode_execution_event(encoded).expect("decode"),
        event
    );
    for reason in [
        CalibrationInvalidationReason::Withdrawn,
        CalibrationInvalidationReason::CameraConfigurationChanged,
        CalibrationInvalidationReason::QualificationRejected,
    ] {
        let acceptance = CalibrationAcceptance::new(
            StateSourceId::from_u128(77),
            StateVersion::new(4),
            event.evidence_at(),
            CalibrationAcceptanceChange::Invalidated(reason),
        )
        .expect("explicit absence");
        let invalidated = ExecutionEvent::new(
            event.event_id(),
            event.episode_id(),
            event.execution_id(),
            event.sequence(),
            event.recorded_at(),
            ExecutionEventPayload::CalibrationAcceptanceRecorded { acceptance },
        )
        .expect("invalidation event");
        assert_eq!(
            kinetra_protocol::decode_execution_event(
                kinetra_protocol::encode_execution_event(&invalidated).expect("encode")
            )
            .expect("decode invalidation"),
            invalidated
        );
    }
}

#[test]
fn calibration_acceptance_wire_rejects_missing_unknown_expired_and_substituted_fields() {
    use kinetra_protocol::wire::calibration_acceptance_recorded::Change;
    use kinetra_protocol::wire::execution_event::Payload;
    let encoded = kinetra_protocol::encode_execution_event(&calibration_acceptance_wire_event())
        .expect("encode");
    let Some(Payload::CalibrationAcceptanceRecorded(original)) = encoded.payload.clone() else {
        panic!("acceptance");
    };
    for mutation in 0..7 {
        let mut value = original.clone();
        match mutation {
            0 => value.change = None,
            1 => value.owner_source_id = vec![0; 16],
            2 => value.revision = 0,
            3 => value.accepted_at = None,
            4 => value.change = Some(Change::InvalidationReason(0)),
            5 => value.change = Some(Change::InvalidationReason(4)),
            _ => {
                let Some(Change::Accepted(ref mut calibration)) = value.change else {
                    panic!("calibration");
                };
                calibration.valid_until = value.accepted_at.clone();
            }
        }
        let mut forged = encoded.clone();
        forged.payload = Some(Payload::CalibrationAcceptanceRecorded(value));
        assert!(
            kinetra_protocol::decode_execution_event(forged).is_err(),
            "mutation {mutation}"
        );
    }
}

#[test]
fn entity_only_world_frames_are_distinct_and_reject_previous_minor_before_body_decode() {
    let request = kinetra_protocol::WorldMoveToInvocationRequest::new(
        kinetra_core::WorldEntityId::from_u128(42),
        kinetra_protocol::MIN_WORLD_DURATION_NANOS,
    )
    .expect("entity-only request");
    let body = kinetra_protocol::encode_world_invocation(request);
    let mut bytes = Vec::new();
    FrameWriter::new(runtime(), generation())
        .write(
            &mut bytes,
            MessageKind::WorldMoveToSkillInvocation,
            correlation(),
            &body,
        )
        .expect("distinct framed request");
    assert_eq!(
        MessageKind::try_from(33),
        Ok(MessageKind::WorldMoveToSkillInvocation)
    );
    let frame = FrameReader::new(runtime(), generation())
        .read::<wire::WorldMoveToSkillInvocation>(
            &mut Cursor::new(bytes.clone()),
            MessageKind::WorldMoveToSkillInvocation,
        )
        .expect("World frame");
    assert_eq!(
        kinetra_protocol::decode_world_invocation(&frame.body),
        Ok(request)
    );
    assert!(matches!(
        FrameReader::new(runtime(), generation()).read::<wire::MoveToSkillInvocation>(
            &mut Cursor::new(bytes.clone()),
            MessageKind::MoveToSkillInvocation,
        ),
        Err(FrameIoError::UnexpectedKind {
            actual: MessageKind::WorldMoveToSkillInvocation,
            ..
        })
    ));
    bytes[10..12].copy_from_slice(&(PROTOCOL_MINOR - 1).to_be_bytes());
    // The previous minor is rejected by the header, even with an absent body.
    bytes.truncate(HEADER_LEN);
    assert!(
        matches!(FrameReader::new(runtime(), generation()).read::<wire::WorldMoveToSkillInvocation>(
        &mut Cursor::new(bytes), MessageKind::WorldMoveToSkillInvocation,
    ), Err(FrameIoError::Header(HeaderError::ProtocolVersion { minor, .. })) if minor == PROTOCOL_MINOR - 1)
    );
}

fn preparation_fixture() -> kinetra_protocol::WorldSessionPreparation {
    let ExecutionEventPayload::WorldIntentProposed { proposal } =
        world_proposal_event(30, 100).payload()
    else {
        panic!("proposal");
    };
    kinetra_protocol::WorldSessionPreparation::new(kinetra_protocol::WorldSessionPreparationSpec {
        runtime: runtime(),
        generation: generation(),
        correlation: correlation(),
        proposal,
        authority: kinetra_core::AuthorityEvaluation::new(
            kinetra_core::AuthorityId::from_u128(88),
            proposal.principal_id(),
            proposal.capability_id(),
            DeviceId::from_u128(3),
            model_time(25),
            model_time(200_000_000),
        )
        .expect("finite grant"),
        heartbeat_at: model_time(25),
        lease_until: model_time(100_000_025),
        heartbeat_window: Duration::from_millis(100),
    })
    .expect("original preparation")
}

#[test]
fn world_preparation_roundtrip_retains_original_scope_without_physical_events() {
    let original = preparation_fixture();
    let bytes = original.encode().expect("canonical finite metadata");
    let decoded =
        kinetra_protocol::WorldSessionPreparation::decode(&bytes).expect("sealed original");
    assert_eq!(decoded, original);
    let mut sink = Vec::new();
    original.write_to(&mut sink).expect("ordinary file writer");
    assert_eq!(sink, bytes);
    assert_eq!(
        kinetra_protocol::WorldSessionPreparation::read_from(&mut Cursor::new(bytes))
            .expect("bounded independent read"),
        original
    );
}

#[test]
fn world_preparation_rejects_noncanonical_corrupt_missing_and_oversized_files() {
    use kinetra_protocol::{
        WorldSessionPreparation as P, WorldSessionPreparationError as E, episode_wire as dto,
    };
    use sha2::{Digest, Sha256};
    let original = preparation_fixture();
    let bytes = original.encode().expect("original");
    let sealed = dto::SealedArchive::decode(bytes.as_slice()).expect("outer");
    let body = dto::WorldSessionPreparation::decode(sealed.body.as_slice()).expect("body");
    for case in 0..7 {
        let mut changed = sealed.clone();
        match case {
            0 => changed.sha256[0] ^= 1,
            1 => changed.body.extend([0x78, 1]),
            _ => {
                let mut body = body.clone();
                match case {
                    2 => body.version += 1,
                    3 => body.authority = None,
                    4 => body.heartbeat_window_nanos = 99_000_000,
                    5 => body.runtime_generation = vec![0; 16],
                    _ => body.correlation_id.clear(),
                }
                changed.body = body.encode_to_vec();
            }
        }
        if case != 0 {
            changed.sha256 = Sha256::digest(&changed.body).to_vec();
        }
        assert!(
            P::decode(&changed.encode_to_vec()).is_err(),
            "reject sealed mutation {case}"
        );
    }
    let mut unknown = bytes.clone();
    unknown.extend([0x78, 1]);
    assert!(matches!(P::decode(&unknown), Err(E::Encoding)));
    assert!(P::decode(&bytes[..bytes.len() - 1]).is_err());
    let oversized = vec![0; kinetra_protocol::MAX_WORLD_SESSION_PREPARATION_BYTES + 20];
    let mut reader = Cursor::new(oversized);
    assert!(matches!(P::read_from(&mut reader), Err(E::Bounds)));
    assert_eq!(
        reader.position(),
        (kinetra_protocol::MAX_WORLD_SESSION_PREPARATION_BYTES + 1) as u64
    );
}

#[test]
fn world_preparation_rejects_changed_lease_clock_grant_and_unbounded_policy() {
    use kinetra_protocol::WorldSessionPreparation as P;
    let original = preparation_fixture().spec();
    for case in 0..7 {
        let mut changed = original;
        match case {
            0 => changed.lease_until = model_time(100_000_031),
            1 => changed.heartbeat_window = Duration::from_secs(6),
            2 => changed.heartbeat_at = model_time(31),
            3 => {
                changed.heartbeat_at =
                    Timestamp::from_nanos(ClockDomain::simulation(99).expect("foreign"), 25);
            }
            4 => {
                changed.authority = kinetra_core::AuthorityEvaluation::new(
                    kinetra_core::AuthorityId::from_u128(88),
                    PrincipalId::from_u128(999),
                    original.authority.capability_id(),
                    original.authority.device_id(),
                    model_time(25),
                    model_time(200_000_000),
                )
                .expect("standalone foreign grant");
            }
            5 => {
                changed.authority = kinetra_core::AuthorityEvaluation::new(
                    kinetra_core::AuthorityId::from_u128(88),
                    original.authority.principal_id(),
                    original.authority.capability_id(),
                    original.authority.device_id(),
                    model_time(25),
                    model_time(90_000_000),
                )
                .expect("standalone insufficient grant");
            }
            _ => {
                changed.heartbeat_at = original.proposal.deadline();
                changed.lease_until = changed
                    .heartbeat_at
                    .checked_add(changed.heartbeat_window)
                    .expect("bounded but expired proposal");
                changed.authority = kinetra_core::AuthorityEvaluation::new(
                    original.authority.authority_id(),
                    original.authority.principal_id(),
                    original.authority.capability_id(),
                    original.authority.device_id(),
                    changed.heartbeat_at,
                    original.authority.valid_until(),
                )
                .expect("finite grant cannot revive task");
            }
        }
        assert!(P::new(changed).is_err(), "original scope rejected {case}");
    }
}
