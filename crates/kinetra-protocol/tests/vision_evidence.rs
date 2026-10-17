//! Metadata-only fixtures: wire consistency is not a native inference claim.
use kinetra_core::*;
use kinetra_protocol::{decode_execution_event, encode_execution_event, wire};
use prost::Message;

fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(77).expect("clock"), n)
}
fn rectification() -> ImageRectification {
    ImageRectification::IdealPinhole {
        configuration: BulkDataDigest::from_bytes([7; 32]),
    }
}
fn reference(kind: BulkDataKind) -> BulkDataTransportReference {
    let (slot, source, length, dimensions, rank, expiry) = match kind {
        BulkDataKind::Image => (0, 2, 12288, [64, 64, 3, 0], 3, 100),
        _ => (1, 4, 49152, [1, 3, 64, 64], 4, 90),
    };
    let d = BulkDataDescriptor::new(
        BulkDataHandle::new(slot, 1).expect("handle"),
        kind,
        BulkDataSchemaRevision::new(1).expect("schema"),
        length,
        BulkDataShape::new(rank, dimensions).expect("shape"),
        StateSourceId::from_u128(source),
        time(10),
        time(expiry),
        StateVersion::new(1),
        BulkDataDigest::from_bytes([8; 32]),
        Some(FrameId::from_u128(5)),
    )
    .expect("descriptor");
    BulkDataTransportReference::new(
        BulkDataNamespace::new(6).expect("namespace"),
        RuntimeGenerationId::new(7).expect("runtime generation"),
        BulkDataPoolGeneration::new(8).expect("pool"),
        d,
    )
}
fn calibration() -> PlanarImageCalibration {
    PlanarImageCalibration::new(PlanarImageCalibrationSpec {
        id: PlanarCalibrationId::new(9).expect("calibration"),
        source: StateSourceId::from_u128(3),
        version: StateVersion::new(1),
        observed_at: time(1),
        valid_until: time(80),
        camera_frame: FrameId::from_u128(5),
        target_frame: FrameId::from_u128(10),
        width: 64,
        height: 64,
        rectification: rectification(),
        region: CalibratedImageRegion::new(
            ImagePixel::new(1.0, 1.0).expect("min"),
            ImagePixel::new(62.0, 62.0).expect("max"),
        )
        .expect("region"),
        pixel_to_plane: [0.01, 0.0, 0.0, 0.0, 0.01, 0.0, 0.0, 0.0, 1.0],
    })
    .expect("calibration")
}
fn projection() -> VisualProjectionEvidence {
    let image = LandmarkImage::new(reference(BulkDataKind::Image), rectification()).expect("image");
    let prep = VisionPreparationEvidence::new(image, reference(BulkDataKind::Tensor), time(15))
        .expect("prep");
    let centroid = ImagePixel::new(40.0, 35.0).expect("centroid");
    let confidence = WorldEntityConfidence::new(0.95).expect("confidence");
    let detection = LandmarkPixelDetection::new([35, 30, 45, 40], 121, centroid, confidence)
        .expect("detection");
    let calibration = calibration();
    let point = calibration
        .project(image, centroid, time(26))
        .expect("metric point");
    let record = WorldEntityRecord::new(
        WorldEntityId::from_u128(11),
        WorldEntityClass::Landmark,
        WorldEntityGeometry::point(point),
        confidence,
        StateVersion::new(1),
        StateSourceId::from_u128(12),
        time(10),
        time(80),
    )
    .expect("record");
    VisualProjectionEvidence::new(prep, calibration, detection, record, time(26))
        .expect("projection")
}
fn publication() -> WorldVisualPublication {
    let fields = [
        StateFieldLineage::new(
            StateFieldId::from_u128(13),
            StateSourceId::from_u128(2),
            StateVersion::new(1),
            time(10),
            time(100),
        ),
        StateFieldLineage::new(
            StateFieldId::from_u128(14),
            StateSourceId::from_u128(3),
            StateVersion::new(1),
            time(1),
            time(80),
        ),
    ];
    let binding = StateViewBinding::new(StateViewLineage::new(time(20), fields)).expect("binding");
    let input = ModelStateInput::new(
        ModelId::from_u128(15),
        ModelRevision::new(1).expect("revision"),
        InferenceId::from_u128(16),
        ExecutionId::from_u128(17),
        time(20),
        time(50),
        binding,
    )
    .expect("input");
    let projection = projection();
    WorldVisualPublication::new(
        WorldEntitySelection::new(projection.record(), WorldSceneRevision::new(1)),
        ModelStateTransportInput::from_input(input).expect("transport input"),
        projection,
        ModelArtifactDigest::from_bytes([9; 32]),
        [fields[0].field_id(), fields[1].field_id()],
        time(25),
        time(30),
    )
    .expect("visual publication")
}
fn event() -> ExecutionEvent {
    ExecutionEvent::new(
        EventId::from_u128(18),
        EpisodeId::from_u128(19),
        ExecutionId::from_u128(17),
        EventSequence::new(0),
        time(30),
        ExecutionEventPayload::WorldVisualPublicationBound {
            publication: publication(),
        },
    )
    .expect("event")
}
fn mutate(
    mut operation: impl FnMut(&mut wire::WorldVisualPublicationBound),
) -> wire::ExecutionEvent {
    let mut dto = encode_execution_event(&event()).expect("encode");
    let Some(wire::execution_event::Payload::WorldVisualPublicationBound(ref mut publication)) =
        dto.payload
    else {
        panic!("visual DTO")
    };
    operation(publication);
    dto
}

#[test]
fn visual_wire_roundtrip_preserves_every_reference_and_original_causal_identity() {
    let event = event();
    let dto = encode_execution_event(&event).expect("encode");
    let bytes = dto.encode_to_vec();
    assert!(bytes.len() < kinetra_protocol::MAX_EPISODE_EVENT_BYTES);
    let decoded =
        decode_execution_event(wire::ExecutionEvent::decode(bytes.as_slice()).expect("protobuf"))
            .expect("decode");
    assert_eq!(decoded, event);
    assert!(std::mem::size_of::<ExecutionEvent>() < 4096);
}

#[test]
fn visual_wire_rejects_missing_wrong_length_and_unbounded_components() {
    for dto in vec![
        mutate(|p| p.projection = None),
        mutate(|p| {
            p.artifact_digest.pop();
        }),
        mutate(|p| p.image_field.clear()),
        mutate(|p| p.calibration_field = p.image_field.clone()),
        mutate(|p| {
            p.projection
                .as_mut()
                .expect("projection")
                .calibration
                .as_mut()
                .expect("calibration")
                .pixel_to_plane
                .push(1.0);
        }),
        mutate(|p| {
            p.projection
                .as_mut()
                .expect("projection")
                .detection
                .as_mut()
                .expect("detection")
                .bounds
                .push(1);
        }),
        mutate(|p| {
            p.projection
                .as_mut()
                .expect("projection")
                .preparation
                .as_mut()
                .expect("prep")
                .tensor
                .as_mut()
                .expect("tensor")
                .dimensions
                .push(1);
        }),
        mutate(|p| {
            p.projection
                .as_mut()
                .expect("projection")
                .preparation
                .as_mut()
                .expect("prep")
                .image
                .as_mut()
                .expect("image")
                .reference
                .as_mut()
                .expect("reference")
                .digest
                .clear();
        }),
    ]
    .into_boxed_slice()
    {
        assert!(decode_execution_event(dto).is_err());
    }
}

#[test]
fn visual_wire_rejects_renewed_validity_and_pixel_metric_preparation_substitution() {
    for dto in vec![
        mutate(|p| {
            p.projection
                .as_mut()
                .expect("projection")
                .detection
                .as_mut()
                .expect("detection")
                .centroid
                .as_mut()
                .expect("pixel")
                .x += 1.0;
        }),
        mutate(|p| {
            p.projection
                .as_mut()
                .expect("projection")
                .preparation
                .as_mut()
                .expect("prep")
                .tensor
                .as_mut()
                .expect("tensor")
                .source_id = vec![0; 16];
        }),
        mutate(|p| {
            p.projection
                .as_mut()
                .expect("projection")
                .preparation
                .as_mut()
                .expect("prep")
                .tensor
                .as_mut()
                .expect("tensor")
                .slot_index = 0;
        }),
        mutate(|p| {
            p.projection
                .as_mut()
                .expect("projection")
                .preparation
                .as_mut()
                .expect("prep")
                .tensor
                .as_mut()
                .expect("tensor")
                .byte_length = 4;
        }),
        mutate(|p| {
            p.projection
                .as_mut()
                .expect("projection")
                .preparation
                .as_mut()
                .expect("prep")
                .image
                .as_mut()
                .expect("image")
                .rectification
                .as_mut()
                .expect("correction")
                .kind = 0;
        }),
        mutate(|p| {
            p.projection
                .as_mut()
                .expect("projection")
                .record
                .as_mut()
                .expect("record")
                .valid_until
                .as_mut()
                .expect("expiry")
                .nanos = 81;
        }),
        mutate(|p| {
            p.projection
                .as_mut()
                .expect("projection")
                .calibration
                .as_mut()
                .expect("calibration")
                .pixel_to_plane[0] *= 2.0;
        }),
        mutate(|p| p.completed_at.as_mut().expect("completion").nanos = 50),
        mutate(|p| p.published_at.as_mut().expect("publication").nanos = 80),
    ]
    .into_boxed_slice()
    {
        assert!(decode_execution_event(dto).is_err());
    }
}

#[test]
fn visual_wire_requires_two_original_fields_while_old_publication_stays_single_field() {
    let publication = publication();
    assert!(
        WorldModelPublication::new(
            publication.selection(),
            publication.input(),
            publication.completed_at(),
            publication.published_at(),
            Some(time(80))
        )
        .is_err()
    );
    let dto = mutate(|p| {
        p.input
            .as_mut()
            .expect("input")
            .state
            .as_mut()
            .expect("lineage")
            .fields
            .pop();
    });
    assert!(decode_execution_event(dto).is_err());
    let dto = mutate(|p| {
        p.input
            .as_mut()
            .expect("input")
            .state
            .as_mut()
            .expect("lineage")
            .fields[0]
            .source_id = vec![22; 16];
    });
    assert!(decode_execution_event(dto).is_err());
}

#[test]
fn visual_source_prefix_preserves_full_frames_and_cannot_be_forged_as_legacy_stream() {
    use kinetra_protocol::{
        EpisodeStreamRecovery, EpisodeStreamStatus, EpisodeStreamWriter,
        LegacyEpisodeStreamRecovery, WorldSourceArchive,
    };
    let witness = event();
    let publication = publication();
    let commit_id = EventId::from_u128(21);
    let frame = WorldFrameMetadata::new(
        commit_id,
        WorldSceneRevision::new(0),
        WorldSceneRevision::new(1),
        1,
        time(30),
    )
    .expect("frame");
    let entry = WorldFrameEntity::new(frame, 0, publication.selection().record()).expect("entry");
    let events = vec![
        witness,
        ExecutionEvent::new(
            EventId::from_u128(20),
            witness.episode_id(),
            witness.execution_id(),
            EventSequence::new(1),
            time(30),
            ExecutionEventPayload::WorldFrameEntity { entry },
        )
        .expect("entry event"),
        ExecutionEvent::new(
            commit_id,
            witness.episode_id(),
            witness.execution_id(),
            EventSequence::new(2),
            time(30),
            ExecutionEventPayload::WorldFrameCommitted { frame },
        )
        .expect("commit event"),
    ];
    let runtime = RuntimeId::new(1).expect("runtime");
    let generation = RuntimeGenerationId::new(2).expect("generation");
    let source = WorldSourceArchive::<4>::new(runtime, generation, events.clone(), 3)
        .expect("full visual source prefix");
    assert_eq!(source.events(), events.as_slice());
    let mut bytes = Vec::new();
    {
        let mut writer = EpisodeStreamWriter::<_, 4>::new(
            &mut bytes,
            runtime,
            generation,
            witness.episode_id(),
            witness.execution_id(),
        )
        .expect("writer");
        for (index, event) in events.iter().enumerate() {
            writer
                .append(event, u64::try_from(index + 1).expect("producer count"))
                .expect("append visual evidence");
        }
    }
    let recovered =
        EpisodeStreamRecovery::<4>::read_from(&mut bytes.as_slice()).expect("source recovery");
    assert_eq!(recovered.status(), EpisodeStreamStatus::Unfinished);
    assert_eq!(recovered.events(), events.as_slice());
    let forged = relabel_as_legacy(&bytes);
    assert!(LegacyEpisodeStreamRecovery::<4>::read_from(&mut forged.as_slice()).is_err());
}

#[test]
fn visual_motion_wire_recomputes_all_calibration_failure_decisions() {
    let selected = calibration();
    let mut changed = selected.spec();
    changed.version = StateVersion::new(2);
    let changed = PlanarImageCalibration::new(changed).expect("changed calibration");
    let other_clock = Timestamp::from_nanos(ClockDomain::simulation(78).expect("other clock"), 30);
    for (current, at, expected) in [
        (Some(selected), time(30), VisualMotionCheckDecision::Allowed),
        (
            None,
            time(30),
            VisualMotionCheckDecision::Denied(VisualMotionCheckFailure::MissingCalibration),
        ),
        (
            Some(changed),
            time(30),
            VisualMotionCheckDecision::Denied(VisualMotionCheckFailure::CalibrationChanged),
        ),
        (
            Some(selected),
            time(80),
            VisualMotionCheckDecision::Denied(VisualMotionCheckFailure::Expired),
        ),
    ] {
        for stage in [
            WorldMotionCheckStage::Admission,
            WorldMotionCheckStage::Command {
                action_id: ActionId::from_u128(40),
            },
            WorldMotionCheckStage::Verification,
        ] {
            let check = VisualMotionCheck::evaluate(selected, current, stage, at);
            assert_eq!(check.decision(), expected);
            let event = ExecutionEvent::new(
                EventId::from_u128(41),
                EpisodeId::from_u128(42),
                ExecutionId::from_u128(43),
                EventSequence::FIRST,
                at,
                ExecutionEventPayload::VisualMotionChecked {
                    intent_id: IntentId::from_u128(44),
                    check,
                },
            )
            .expect("calibration check event");
            let dto = encode_execution_event(&event).expect("encode check");
            assert_eq!(
                decode_execution_event(dto.clone()).expect("decode check"),
                event
            );
            let mut forged = dto;
            let Some(wire::execution_event::Payload::VisualMotionChecked(v)) =
                forged.payload.as_mut()
            else {
                panic!("check DTO");
            };
            v.decision = if expected == VisualMotionCheckDecision::Allowed {
                2
            } else {
                1
            };
            assert!(
                decode_execution_event(forged).is_err(),
                "cannot relabel decision"
            );
        }
    }
    for at in [other_clock, time(0)] {
        assert!(matches!(
            VisualMotionCheck::evaluate(
                selected,
                Some(selected),
                WorldMotionCheckStage::Admission,
                at
            )
            .decision(),
            VisualMotionCheckDecision::Denied(VisualMotionCheckFailure::InvalidTime(_))
        ));
    }
}

fn relabel_as_legacy(bytes: &[u8]) -> Vec<u8> {
    use kinetra_protocol::episode_wire;
    use sha2::{Digest, Sha256};
    let mut input = bytes;
    let mut forged = Vec::new();
    let mut previous = [0; 32];
    while !input.is_empty() {
        let sealed =
            episode_wire::SealedArchive::decode_length_delimited(&mut input).expect("frame");
        let mut body = episode_wire::Archive::decode(sealed.body.as_slice()).expect("record");
        body.version = 3;
        let body = body.encode_to_vec();
        previous = Sha256::new()
            .chain_update(previous)
            .chain_update(&body)
            .finalize()
            .into();
        episode_wire::SealedArchive {
            body,
            sha256: previous.to_vec(),
        }
        .encode_length_delimited(&mut forged)
        .expect("reseal");
    }
    forged
}

#[test]
fn visual_calibration_checks_roundtrip_current_stream_and_reject_resealed_legacy_stream() {
    use kinetra_protocol::{
        EpisodeStreamRecovery, EpisodeStreamWriter, LegacyEpisodeStreamRecovery,
    };
    let check = VisualMotionCheck::evaluate(
        calibration(),
        None,
        WorldMotionCheckStage::Admission,
        time(30),
    );
    let event = ExecutionEvent::new(
        EventId::from_u128(41),
        EpisodeId::from_u128(42),
        ExecutionId::from_u128(43),
        EventSequence::FIRST,
        time(30),
        ExecutionEventPayload::VisualMotionChecked {
            intent_id: IntentId::from_u128(44),
            check,
        },
    )
    .expect("check event");
    let mut bytes = Vec::new();
    {
        let mut writer = EpisodeStreamWriter::<_, 4>::new(
            &mut bytes,
            RuntimeId::new(1).expect("runtime"),
            RuntimeGenerationId::new(2).expect("generation"),
            event.episode_id(),
            event.execution_id(),
        )
        .expect("writer");
        writer.append(&event, 1).expect("append check");
    }
    assert_eq!(
        EpisodeStreamRecovery::<4>::read_from(&mut bytes.as_slice())
            .expect("current stream")
            .events(),
        &[event]
    );
    let legacy = relabel_as_legacy(&bytes);
    assert!(LegacyEpisodeStreamRecovery::<4>::read_from(&mut legacy.as_slice()).is_err());
}

fn invalidation_event(reason: WorldEntityInvalidationReason) -> ExecutionEvent {
    let publication = publication();
    let invalidation = WorldEntityInvalidation::new(
        publication.selection(),
        WorldSceneRevision::new(2),
        reason,
        time(70),
    )
    .expect("explicit absence");
    ExecutionEvent::new(
        EventId::from_u128(51),
        event().episode_id(),
        event().execution_id(),
        EventSequence::FIRST,
        time(70),
        ExecutionEventPayload::WorldEntityInvalidated { invalidation },
    )
    .expect("absence event")
}

#[test]
fn invalidation_wire_preserves_original_provenance_and_rejects_malformed_absence() {
    for reason in [
        WorldEntityInvalidationReason::PerceptionLost,
        WorldEntityInvalidationReason::SourceUnavailable,
        WorldEntityInvalidationReason::OwnerRevoked,
    ] {
        let event = invalidation_event(reason);
        let dto = encode_execution_event(&event).expect("encode");
        assert_eq!(
            decode_execution_event(dto.clone()).expect("roundtrip"),
            event
        );
        for case in 0..6 {
            let mut forged = dto.clone();
            let Some(wire::execution_event::Payload::WorldEntityInvalidated(value)) =
                forged.payload.as_mut()
            else {
                panic!("absence DTO");
            };
            match case {
                0 => value.selection = None,
                1 => value.revision = 3,
                2 => value.reason = 0,
                3 => value.reason = 99,
                4 => value.invalidated_at = None,
                _ => value.invalidated_at.as_mut().expect("time").nanos = 9,
            }
            assert!(decode_execution_event(forged).is_err());
        }
    }
}

#[test]
fn invalidation_stream_roundtrips_but_cannot_be_resealed_as_legacy_evidence() {
    use kinetra_protocol::{
        EpisodeStreamRecovery, EpisodeStreamWriter, LegacyEpisodeStreamRecovery,
    };
    let event = invalidation_event(WorldEntityInvalidationReason::OwnerRevoked);
    let mut bytes = Vec::new();
    {
        let mut writer = EpisodeStreamWriter::<_, 4>::new(
            &mut bytes,
            RuntimeId::new(1).expect("runtime"),
            RuntimeGenerationId::new(2).expect("generation"),
            event.episode_id(),
            event.execution_id(),
        )
        .expect("writer");
        writer.append(&event, 1).expect("append absence");
    }
    assert_eq!(
        EpisodeStreamRecovery::<4>::read_from(&mut bytes.as_slice())
            .expect("current recovery")
            .events(),
        &[event]
    );
    let legacy = relabel_as_legacy(&bytes);
    assert!(LegacyEpisodeStreamRecovery::<4>::read_from(&mut legacy.as_slice()).is_err());
}

fn trust_data() -> kinetra_protocol::VisualReplayTrustData {
    let resource = |identity, units| {
        ModelResourceRequirement::new(
            ResourceId::from_u128(identity),
            ResourceGeneration::new(2).expect("generation"),
            ResourceCapacity::new(units).expect("capacity"),
        )
    };
    let requirements = ModelRuntimeRequirements::new(
        std::num::NonZeroU16::new(2).expect("threads"),
        1_048_576,
        ModelExecutionTargetId::from_u128(41),
    )
    .expect("requirements")
    .with_cpu_resource(resource(42, 2))
    .expect("CPU")
    .with_memory_resource(resource(43, 1_048_576))
    .expect("memory")
    .with_execution_resource(resource(44, 1))
    .expect("execution");
    let model = ModelDescriptor::new(
        ModelId::from_u128(45),
        ModelRevision::new(3).expect("revision"),
        ModelArtifactDigest::from_bytes([8; 32]),
        ModelBackendId::from_u128(46),
        PolicyId::from_u128(47),
        49152,
        16384,
        1,
        ModelLatencyContract::new(std::time::Duration::from_millis(20)).expect("latency"),
        requirements,
        ModelFallback::new(PolicyId::from_u128(48)),
    )
    .expect("model");
    kinetra_protocol::VisualReplayTrustData {
        runtime: RuntimeId::new(20).expect("runtime"),
        generation: RuntimeGenerationId::new(21).expect("generation"),
        owner: StateSourceId::from_u128(22),
        control_frame: FrameId::from_u128(10),
        minimum_confidence: WorldEntityConfidence::new(0.8).expect("confidence"),
        verification_tolerances: [0.0, 0.01, 0.02, 0.03],
        visual: VisualPublicationProfile {
            model,
            entity: WorldEntityId::from_u128(11),
            producer: StateSourceId::from_u128(12),
            fields: [StateFieldId::from_u128(13), StateFieldId::from_u128(14)],
            camera_source: StateSourceId::from_u128(2),
            preparer_source: StateSourceId::from_u128(4),
            calibration: calibration(),
        },
    }
}

#[test]
fn independent_replay_trust_roundtrips_complete_model_resources_and_calibration() {
    use kinetra_protocol::*;
    let data = trust_data();
    let bytes = encode_visual_replay_trust(&data).expect("independent config");
    assert!(bytes.len() < MAX_VISUAL_REPLAY_TRUST_BYTES);
    assert_eq!(decode_visual_replay_trust(&bytes).expect("decode"), data);
    let mut written = Vec::new();
    write_visual_replay_trust(&data, &mut written).expect("write and flush");
    assert_eq!(written, bytes);
    assert_eq!(
        read_visual_replay_trust(&mut bytes.as_slice()).expect("read"),
        data
    );
}

#[test]
fn independent_replay_trust_rejects_absent_limits_bad_version_and_nested_domains() {
    use kinetra_protocol::*;
    let bytes = encode_visual_replay_trust(&trust_data()).expect("config");
    let original = episode_wire::VisualReplayTrust::decode(bytes.as_slice()).expect("DTO");
    let mut variants = Vec::new();
    let mut dto = original.clone();
    dto.version = 0;
    variants.push(dto);
    let mut dto = original.clone();
    dto.version = 99;
    variants.push(dto);
    let mut dto = original.clone();
    dto.position_tolerance = None;
    variants.push(dto);
    let mut dto = original.clone();
    dto.heading_tolerance = None;
    variants.push(dto);
    let mut dto = original.clone();
    dto.linear_speed_tolerance = None;
    variants.push(dto);
    let mut dto = original.clone();
    dto.yaw_speed_tolerance = None;
    variants.push(dto);
    let mut dto = original.clone();
    dto.minimum_confidence = None;
    variants.push(dto);
    let mut dto = original.clone();
    dto.minimum_confidence = Some(f64::NAN);
    variants.push(dto);
    let mut dto = original.clone();
    dto.runtime_generation = vec![0; 16];
    variants.push(dto);
    let mut dto = original.clone();
    dto.model = None;
    variants.push(dto);
    let mut dto = original.clone();
    dto.model.as_mut().expect("model").revision = 0;
    variants.push(dto);
    let mut dto = original.clone();
    dto.model.as_mut().expect("model").cpu_threads = 65536;
    variants.push(dto);
    let mut dto = original.clone();
    dto.model.as_mut().expect("model").maximum_inference_nanos = 0;
    variants.push(dto);
    let mut dto = original.clone();
    dto.model
        .as_mut()
        .expect("model")
        .memory_resource
        .as_mut()
        .expect("resource")
        .units = 1;
    variants.push(dto);
    let mut dto = original.clone();
    dto.model.as_mut().expect("model").artifact_digest.pop();
    variants.push(dto);
    let mut dto = original.clone();
    dto.calibration
        .as_mut()
        .expect("calibration")
        .pixel_to_plane
        .pop();
    variants.push(dto);
    let mut dto = original.clone();
    dto.calibration = None;
    variants.push(dto);
    for (index, dto) in variants.into_iter().enumerate() {
        assert!(
            decode_visual_replay_trust(&dto.encode_to_vec()).is_err(),
            "invalid configuration {index}"
        );
    }
}

#[test]
fn independent_replay_trust_rejects_noncanonical_duplicate_unknown_and_truncated_bytes() {
    use kinetra_protocol::*;
    let bytes = encode_visual_replay_trust(&trust_data()).expect("config");
    let mut duplicate = bytes.clone();
    duplicate.extend_from_slice(&[8, 1]);
    let mut unknown = bytes.clone();
    unknown.extend_from_slice(&[0xa0, 6, 1]);
    for malformed in [
        duplicate,
        unknown,
        vec![10, 0],
        bytes[..bytes.len() - 1].to_vec(),
        Vec::new(),
    ] {
        assert!(decode_visual_replay_trust(&malformed).is_err());
    }
}

#[test]
fn independent_replay_trust_bounds_io_and_retains_writer_reader_failures() {
    use kinetra_protocol::*;
    use std::io::{self, Read, Write};
    struct Counting {
        consumed: usize,
    }
    impl Read for Counting {
        fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
            bytes.fill(0);
            self.consumed += bytes.len();
            Ok(bytes.len())
        }
    }
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("reader failure"))
        }
    }
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("writer failure"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("flush failure"))
        }
    }
    struct FlushFailure;
    impl Write for FlushFailure {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("flush failure"))
        }
    }
    let mut data = trust_data();
    let m = data.visual.model;
    data.visual.model = ModelDescriptor::new(
        m.model_id(),
        m.revision(),
        m.artifact_digest(),
        m.backend_id(),
        m.policy_id(),
        m.maximum_input_bytes(),
        m.maximum_output_bytes(),
        m.policy_contract_revision(),
        ModelLatencyContract::new(std::time::Duration::MAX).expect("domain duration"),
        m.requirements(),
        m.fallback(),
    )
    .expect("valid domain model with unrepresentable wire duration");
    assert!(matches!(
        encode_visual_replay_trust(&data),
        Err(VisualReplayTrustError::Bounds)
    ));
    let mut reader = Counting { consumed: 0 };
    assert!(matches!(
        read_visual_replay_trust(&mut reader),
        Err(VisualReplayTrustError::Bounds)
    ));
    assert_eq!(reader.consumed, MAX_VISUAL_REPLAY_TRUST_BYTES + 1);
    assert!(matches!(
        decode_visual_replay_trust(&vec![0; MAX_VISUAL_REPLAY_TRUST_BYTES + 1]),
        Err(VisualReplayTrustError::Bounds)
    ));
    let error = read_visual_replay_trust(&mut Broken).expect_err("reader failure");
    assert!(std::error::Error::source(&error).is_some());
    assert!(matches!(
        write_visual_replay_trust(&trust_data(), &mut Broken),
        Err(VisualReplayTrustError::Io(_))
    ));
    assert!(matches!(
        write_visual_replay_trust(&trust_data(), &mut FlushFailure),
        Err(VisualReplayTrustError::Io(_))
    ));
}

fn output_metadata_fixture() -> kinetra_protocol::episode_wire::VisualModelOutput {
    let dto = encode_execution_event(&event()).expect("publication DTO");
    let Some(wire::execution_event::Payload::WorldVisualPublicationBound(publication)) =
        dto.payload
    else {
        panic!("publication");
    };
    kinetra_protocol::episode_wire::VisualModelOutput {
        version: 1,
        runtime_id: 1_u128.to_be_bytes().to_vec(),
        runtime_generation: 7_u128.to_be_bytes().to_vec(),
        episode_id: 19_u128.to_be_bytes().to_vec(),
        execution_id: 17_u128.to_be_bytes().to_vec(),
        publication: Some(publication),
        output_sha256: vec![9; 32],
    }
}
fn seal_output_metadata(data: &kinetra_protocol::episode_wire::VisualModelOutput) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    let body = data.encode_to_vec();
    kinetra_protocol::episode_wire::SealedArchive {
        sha256: Sha256::digest(&body).to_vec(),
        body,
    }
    .encode_to_vec()
}
#[test]
fn output_metadata_codec_requires_canonical_integrity_version_and_complete_publication() {
    use kinetra_protocol::{VisualModelOutputArchive, VisualModelOutputArchiveError};
    let data = output_metadata_fixture();
    let bytes = seal_output_metadata(&data);
    let decoded = VisualModelOutputArchive::decode(&bytes)
        .expect("bounded structural metadata, not episode trust");
    assert_eq!(decoded.encode().expect("canonical"), bytes);
    assert_eq!(decoded.publication(), &publication());
    for change in 0..5 {
        let mut altered = data.clone();
        match change {
            0 => altered.version = 2,
            1 => altered.publication = None,
            2 => altered.output_sha256.pop().map(|_| ()).expect("digest"),
            3 => altered.episode_id = vec![0; 16],
            _ => altered
                .publication
                .as_mut()
                .expect("publication")
                .input
                .as_mut()
                .expect("input")
                .state
                .as_mut()
                .expect("state")
                .fields
                .pop()
                .map(|_| ())
                .expect("field"),
        }
        assert!(VisualModelOutputArchive::decode(&seal_output_metadata(&altered)).is_err());
    }
    let mut extra = bytes.clone();
    extra.extend_from_slice(&[0x78, 1]);
    assert!(matches!(
        VisualModelOutputArchive::decode(&extra),
        Err(VisualModelOutputArchiveError::Format)
    ));
    let mut damaged = bytes;
    let last = damaged.len() - 1;
    damaged[last] ^= 1;
    assert!(matches!(
        VisualModelOutputArchive::decode(&damaged),
        Err(VisualModelOutputArchiveError::Format)
    ));
}
#[test]
fn output_metadata_reader_is_bounded_and_keeps_io_source() {
    use kinetra_protocol::{
        MAX_VISUAL_MODEL_OUTPUT_BYTES, VisualModelOutputArchive, VisualModelOutputArchiveError,
    };
    struct Fail(bool);
    impl std::io::Read for Fail {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("reader failure"))
        }
    }
    impl std::io::Write for Fail {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if self.0 {
                Ok(bytes.len())
            } else {
                Err(std::io::Error::other("writer failure"))
            }
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::Error::other("flush failure"))
        }
    }
    let mut input = std::io::Cursor::new(vec![0; MAX_VISUAL_MODEL_OUTPUT_BYTES * 2]);
    assert!(matches!(
        VisualModelOutputArchive::read_from(&mut input),
        Err(VisualModelOutputArchiveError::Bounds)
    ));
    assert_eq!(input.position(), (MAX_VISUAL_MODEL_OUTPUT_BYTES + 1) as u64);
    let metadata =
        VisualModelOutputArchive::decode(&seal_output_metadata(&output_metadata_fixture()))
            .expect("metadata");
    let write_error = metadata
        .write_to(&mut Fail(false))
        .expect_err("writer failure");
    assert!(
        std::error::Error::source(&write_error)
            .expect("I/O source")
            .to_string()
            .contains("writer failure")
    );
    let flush_error = metadata
        .write_to(&mut Fail(true))
        .expect_err("flush failure");
    assert!(
        std::error::Error::source(&flush_error)
            .expect("flush source")
            .to_string()
            .contains("flush failure")
    );
    let error = VisualModelOutputArchive::read_from(&mut Fail(false)).expect_err("read failure");
    assert!(
        std::error::Error::source(&error)
            .expect("source")
            .to_string()
            .contains("reader failure")
    );
}

fn input_capture_fixture() -> kinetra_protocol::episode_wire::VisualInputCapture {
    use sha2::{Digest, Sha256};
    let p = output_metadata_fixture()
        .publication
        .expect("complete publication");
    let encoded_time = p.completed_at.clone().map(|mut at| {
        at.nanos = 21;
        at
    });
    kinetra_protocol::episode_wire::VisualInputCapture {
        version: 1,
        runtime_id: 1_u128.to_be_bytes().to_vec(),
        runtime_generation: 7_u128.to_be_bytes().to_vec(),
        episode_id: 19_u128.to_be_bytes().to_vec(),
        execution_id: 17_u128.to_be_bytes().to_vec(),
        publication_sha256: Sha256::digest(p.encode_to_vec()).to_vec(),
        captured_at: encoded_time,
    }
}
fn seal_capture(data: &kinetra_protocol::episode_wire::VisualInputCapture) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    let body = data.encode_to_vec();
    kinetra_protocol::episode_wire::SealedArchive {
        sha256: Sha256::digest(&body).to_vec(),
        body,
    }
    .encode_to_vec()
}
#[test]
fn input_capture_preserves_historical_time_and_rejects_temporal_or_publication_substitution() {
    use kinetra_protocol::{
        VisualInputCaptureArchive as Capture, VisualInputCaptureError as Failure,
    };
    let data = input_capture_fixture();
    let capture = Capture::decode(&seal_capture(&data)).expect("metadata");
    assert_eq!(capture.captured_at(), time(21));
    capture
        .validate_publication(&publication())
        .expect("original timing");
    for at in [19, 26] {
        let mut altered = data.clone();
        altered.captured_at.as_mut().expect("time").nanos = at;
        let error = Capture::decode(&seal_capture(&altered))
            .expect("structural metadata")
            .validate_publication(&publication())
            .expect_err("outside retention interval");
        assert!(matches!(error, Failure::Time(_)));
        assert!(std::error::Error::source(&error).is_some());
    }
    let mut altered = data.clone();
    altered.captured_at.as_mut().expect("time").clock_id = 999_u128.to_be_bytes().to_vec();
    assert!(matches!(
        Capture::decode(&seal_capture(&altered))
            .expect("valid foreign clock")
            .validate_publication(&publication()),
        Err(Failure::Time(_))
    ));
    altered = data;
    altered.publication_sha256[0] ^= 1;
    assert!(matches!(
        Capture::decode(&seal_capture(&altered))
            .expect("valid other digest")
            .validate_publication(&publication()),
        Err(Failure::Publication)
    ));
}
#[test]
fn input_capture_codec_rejects_missing_fields_versions_corruption_and_noncanonical_data() {
    use kinetra_protocol::VisualInputCaptureArchive as Capture;
    let data = input_capture_fixture();
    let bytes = seal_capture(&data);
    assert_eq!(
        Capture::decode(&bytes)
            .expect("decode")
            .encode()
            .expect("encode"),
        bytes
    );
    for mutation in 0..6 {
        let mut changed = data.clone();
        match mutation {
            0 => changed.version = 2,
            1 => changed.captured_at = None,
            2 => changed
                .publication_sha256
                .pop()
                .map(|_| ())
                .expect("digest byte"),
            3 => changed.runtime_id.fill(0),
            4 => changed.episode_id.fill(0),
            _ => changed.execution_id.clear(),
        }
        assert!(Capture::decode(&seal_capture(&changed)).is_err());
    }
    for unknown in [vec![0x40, 1], vec![0x08, 1]] {
        use sha2::{Digest, Sha256};
        let mut seal =
            kinetra_protocol::episode_wire::SealedArchive::decode(bytes.as_slice()).expect("seal");
        seal.body.extend_from_slice(&unknown);
        seal.sha256 = Sha256::digest(&seal.body).to_vec();
        assert!(Capture::decode(&seal.encode_to_vec()).is_err());
    }
    let mut corrupt = bytes.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 1;
    assert!(Capture::decode(&corrupt).is_err());
    let mut extra = bytes;
    extra.extend_from_slice(&[0x18, 1]);
    assert!(Capture::decode(&extra).is_err());
}
#[test]
fn input_capture_streams_are_bounded_and_preserve_reader_writer_flush_causes() {
    use kinetra_protocol::{
        MAX_VISUAL_INPUT_CAPTURE_BYTES, VisualInputCaptureArchive as Capture,
        VisualInputCaptureError as Failure,
    };
    struct Endless(usize);
    impl std::io::Read for Endless {
        fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
            bytes.fill(0);
            self.0 += bytes.len();
            Ok(bytes.len())
        }
    }
    struct Broken(bool);
    impl std::io::Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("capture read"))
        }
    }
    impl std::io::Write for Broken {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if self.0 {
                Ok(bytes.len())
            } else {
                Err(std::io::Error::other("capture write"))
            }
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::Error::other("capture flush"))
        }
    }
    let mut stream = Endless(0);
    assert!(matches!(
        Capture::read_from(&mut stream),
        Err(Failure::Bounds)
    ));
    assert_eq!(stream.0, MAX_VISUAL_INPUT_CAPTURE_BYTES + 1);
    let capture = Capture::decode(&seal_capture(&input_capture_fixture())).expect("capture");
    for error in [
        Capture::read_from(&mut Broken(false)).expect_err("read"),
        capture.write_to(&mut Broken(false)).expect_err("write"),
        capture.write_to(&mut Broken(true)).expect_err("flush"),
    ] {
        assert!(matches!(error, Failure::Io(_)));
        assert!(std::error::Error::source(&error).is_some());
    }
    let mut bytes = Vec::new();
    capture.write_to(&mut bytes).expect("write full capture");
    assert_eq!(
        Capture::read_from(&mut std::io::Cursor::new(bytes)).expect("read capture"),
        capture
    );
}

fn attempt_spec() -> kinetra_protocol::VisualAttemptSpec {
    use kinetra_protocol::*;
    let publication = publication();
    VisualAttemptSpec {
        configured: trust_data(),
        request: publication.input(),
        preparation: publication.projection().preparation(),
        requested_calibration: calibration(),
        fields: publication.fields(),
        leases: ModelResourceLeaseSet::default(),
        attempted_at: time(21),
        captured_at: None,
        native_completed_at: None,
        output_digest: None,
        outcome: VisualAttemptOutcome::Pending,
        diagnostic: String::new(),
    }
}
#[test]
fn visual_attempt_preserves_original_rejected_profile_and_late_output() {
    use kinetra_protocol::*;
    let mut s = attempt_spec();
    // Independent profile intentionally differs from the original request model.
    assert_ne!(s.configured.visual.model.model_id(), s.request.model_id());
    let pending = VisualAttemptArchive::new(s.clone()).expect("original request");
    assert_eq!(
        VisualAttemptArchive::decode(&pending.encode().expect("encode"))
            .expect("decode")
            .spec(),
        &s
    );
    s.captured_at = Some(time(22));
    s.native_completed_at = Some(time(55));
    s.output_digest = Some(BulkDataDigest::from_bytes([4; 32]));
    s.outcome = VisualAttemptOutcome::Rejected(VisualAttemptRejection::Deadline);
    let late = VisualAttemptArchive::new(s.clone()).expect("late actual output");
    let mut bytes = Vec::new();
    late.write_to(&mut bytes).expect("write");
    assert_eq!(
        VisualAttemptArchive::read_from(&mut bytes.as_slice())
            .expect("read")
            .spec(),
        &s
    );
}
#[test]
fn visual_attempt_rejects_corruption_noncanonical_fields_and_stage_contradictions() {
    use kinetra_protocol::*;
    use sha2::{Digest, Sha256};
    let bytes = VisualAttemptArchive::new(attempt_spec())
        .expect("pending")
        .encode()
        .expect("encode");
    let mut corrupt = bytes.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 1;
    assert!(VisualAttemptArchive::decode(&corrupt).is_err());
    let seal = episode_wire::SealedArchive::decode(bytes.as_slice()).expect("seal");
    for tail in [vec![8, 1], vec![0x98, 0x06, 1]] {
        let mut body = seal.body.clone();
        body.extend(tail);
        let malformed = episode_wire::SealedArchive {
            sha256: Sha256::digest(&body).to_vec(),
            body,
        }
        .encode_to_vec();
        assert!(VisualAttemptArchive::decode(&malformed).is_err());
    }
    let mut s = attempt_spec();
    s.native_completed_at = Some(time(23));
    assert!(VisualAttemptArchive::new(s).is_err());
    let mut s = attempt_spec();
    s.output_digest = Some(BulkDataDigest::from_bytes([4; 32]));
    assert!(VisualAttemptArchive::new(s).is_err());
    let mut s = attempt_spec();
    s.captured_at = Some(time(50));
    assert!(VisualAttemptArchive::new(s).is_err());
    let mut s = attempt_spec();
    s.fields.swap(0, 1);
    assert!(VisualAttemptArchive::new(s).is_err());
    let mut s = attempt_spec();
    s.captured_at = Some(time(22));
    s.native_completed_at = Some(time(25));
    s.output_digest = Some(BulkDataDigest::from_bytes([4; 32]));
    s.outcome = VisualAttemptOutcome::Candidate(Box::new(projection()));
    assert!(VisualAttemptArchive::new(s).is_err());
}
#[test]
fn visual_attempt_bounds_and_original_io_source() {
    use kinetra_protocol::*;
    struct Broken;
    impl std::io::Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("attempt read failed"))
        }
    }
    let e = VisualAttemptArchive::read_from(&mut Broken).expect_err("failure");
    assert_eq!(
        std::error::Error::source(&e).expect("source").to_string(),
        "attempt read failed"
    );
    assert!(matches!(
        VisualAttemptArchive::read_from(&mut vec![0; MAX_VISUAL_ATTEMPT_BYTES + 1].as_slice()),
        Err(VisualAttemptError::Bounds)
    ));
    let mut s = attempt_spec();
    s.diagnostic = "界".repeat(171);
    assert!(matches!(
        VisualAttemptArchive::new(s),
        Err(VisualAttemptError::Bounds)
    ));
}
