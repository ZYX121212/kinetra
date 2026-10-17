//! Envelope integrity tests. These synthetic events are NOT physical replay proof.

use kinetra_core::*;
use kinetra_protocol::{
    EPISODE_V1_SCHEMA_SHA256, EpisodeArchive, EpisodeArchiveError as Error,
    MAX_EPISODE_ARCHIVE_BYTES, MAX_EPISODE_EVENT_BYTES, ModelDeploymentJournal,
    episode_wire as dto,
};
use prost::Message;
use sha2::{Digest, Sha256};
use std::io;

type Archive = EpisodeArchive<8, 8>;
fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::monotonic(1).unwrap(), n)
}
fn event(id: u128, sequence: u64, at: u64) -> ExecutionEvent {
    ExecutionEvent::new(
        EventId::from_u128(id),
        EpisodeId::from_u128(7),
        ExecutionId::from_u128(9),
        EventSequence::new(sequence),
        time(at),
        ExecutionEventPayload::VerificationCompleted {
            conclusion: VerificationConclusion::Verified,
            verified_at: time(at),
        },
    )
    .unwrap()
}
fn events() -> Vec<ExecutionEvent> {
    vec![event(1, 0, 20), event(2, 1, 30)]
}
fn journal(episode: u128, generation: u128) -> ModelDeploymentJournal<8> {
    let requirement = ModelResourceRequirement::new(
        ResourceId::from_u128(3),
        ResourceGeneration::new(1).unwrap(),
        ResourceCapacity::new(1).unwrap(),
    );
    let mut history = ModelDeploymentHistory::new(ModelId::from_u128(1), requirement).unwrap();
    history
        .push(
            ModelDeploymentReceipt::new(
                CorrelationId::new(1).unwrap(),
                ExecutionId::from_u128(11),
                ModelId::from_u128(1),
                ModelDeploymentAction::InitialLoad {
                    target: ModelRevision::new(1).unwrap(),
                },
                ModelDeploymentSnapshot::default(),
                ModelDeploymentSnapshot::default(),
                time(1),
                time(2),
                None,
                ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::ResourceUnavailable),
            )
            .unwrap(),
        )
        .unwrap();
    ModelDeploymentJournal::new(
        EpisodeId::from_u128(episode),
        RuntimeGenerationId::new(generation).unwrap(),
        history,
        1,
    )
    .unwrap()
}
fn new(events: Vec<ExecutionEvent>, count: u64) -> Result<Archive, Error> {
    Archive::new(
        RuntimeId::new(1).unwrap(),
        RuntimeGenerationId::new(8).unwrap(),
        events,
        count,
        None,
    )
}
fn archive() -> Archive {
    Archive::new(
        RuntimeId::new(1).unwrap(),
        RuntimeGenerationId::new(8).unwrap(),
        events(),
        2,
        Some(journal(7, 8)),
    )
    .unwrap()
}
fn body() -> dto::Archive {
    let sealed = dto::SealedArchive::decode(archive().encode().unwrap().as_slice()).unwrap();
    dto::Archive::decode(sealed.body.as_slice()).unwrap()
}
fn seal(body: &dto::Archive) -> Vec<u8> {
    seal_bytes(body.encode_to_vec())
}
fn seal_bytes(body: Vec<u8>) -> Vec<u8> {
    dto::SealedArchive {
        sha256: Sha256::digest(&body).to_vec(),
        body,
    }
    .encode_to_vec()
}

#[test]
fn canonical_roundtrip_preserves_events_and_bound_deployment_history() {
    let source = archive();
    let bytes = source.encode().unwrap();
    let decoded = Archive::decode(&bytes).unwrap();
    assert_eq!(decoded.encode().unwrap(), bytes);
    assert_eq!(decoded.events(), source.events());
    assert_eq!(decoded.runtime_id(), source.runtime_id());
    assert_eq!(decoded.generation(), source.generation());
    assert_eq!(decoded.episode_id(), source.episode_id());
    assert_eq!(decoded.execution_id(), source.execution_id());
    assert_eq!(
        decoded.deployment().unwrap().history().receipts(),
        source.deployment().unwrap().history().receipts()
    );
    assert!(new(events(), 2).unwrap().deployment().is_none());
}

#[test]
fn frozen_schema_digest_matches_committed_bytes() {
    assert_eq!(
        Sha256::digest(include_bytes!("../proto/episode.proto")).as_slice(),
        EPISODE_V1_SCHEMA_SHA256
    );
}

#[test]
fn constructor_rejects_loss_sequence_identity_time_and_nonterminal_prefix() {
    assert!(matches!(new(events(), 3), Err(Error::Incomplete)));
    assert!(matches!(new(Vec::new(), 0), Err(Error::Incomplete)));
    assert!(matches!(
        new(vec![event(1, 1, 20)], 1),
        Err(Error::Sequence)
    ));
    assert!(matches!(
        new(vec![event(1, 0, 20), event(1, 1, 30)], 2),
        Err(Error::Sequence)
    ));
    assert!(matches!(
        new(vec![event(1, 0, 30), event(2, 1, 20)], 2),
        Err(Error::Time)
    ));
    let foreign = ExecutionEvent::new(
        EventId::from_u128(3),
        EpisodeId::from_u128(900),
        ExecutionId::from_u128(9),
        EventSequence::new(1),
        time(30),
        event(2, 1, 30).payload(),
    )
    .unwrap();
    assert!(matches!(
        new(vec![event(1, 0, 20), foreign], 2),
        Err(Error::Identity)
    ));
    let prefix = ExecutionEvent::new(
        EventId::from_u128(1),
        EpisodeId::from_u128(7),
        ExecutionId::from_u128(9),
        EventSequence::FIRST,
        time(1),
        ExecutionEventPayload::StatePublished {
            field_id: StateFieldId::from_u128(2),
            source: StateSourceId::from_u128(3),
            version: StateVersion::new(1),
            observed_at: time(1),
            valid_until: time(10),
        },
    )
    .unwrap();
    assert!(matches!(new(vec![prefix], 1), Err(Error::Incomplete)));
}

#[test]
fn different_episode_or_generation_cannot_be_bundled() {
    for (episode, generation) in [(8, 8), (7, 9)] {
        assert!(matches!(
            Archive::new(
                RuntimeId::new(1).unwrap(),
                RuntimeGenerationId::new(8).unwrap(),
                events(),
                2,
                Some(journal(episode, generation))
            ),
            Err(Error::Identity)
        ));
    }
    for field in [2, 3, 4, 5] {
        let mut body = body();
        match field {
            2 => body.runtime_id = vec![0; 16],
            3 => body.runtime_generation = 9_u128.to_be_bytes().to_vec(),
            4 => body.episode_id = 9_u128.to_be_bytes().to_vec(),
            _ => body.execution_id = 10_u128.to_be_bytes().to_vec(),
        }
        assert!(Archive::decode(&seal(&body)).is_err());
    }
}

#[test]
fn corruption_truncation_version_unknown_and_duplicate_fields_are_rejected() {
    let bytes = archive().encode().unwrap();
    for length in 0..bytes.len() {
        assert!(Archive::decode(&bytes[..length]).is_err());
    }
    let mut sealed = dto::SealedArchive::decode(bytes.as_slice()).unwrap();
    sealed.sha256[0] ^= 1;
    assert!(matches!(
        Archive::decode(&sealed.encode_to_vec()),
        Err(Error::Checksum)
    ));
    let mut body = body();
    body.version = 99;
    assert!(matches!(
        Archive::decode(&seal(&body)),
        Err(Error::Version(99))
    ));
    body.version = 1;
    for extra in [[0x48, 1], [0x08, 1]] {
        let mut inner = body.encode_to_vec();
        inner.extend(extra);
        assert!(matches!(
            Archive::decode(&seal_bytes(inner)),
            Err(Error::Encoding)
        ));
    }
    body.event_count = 3;
    assert!(matches!(
        Archive::decode(&seal(&body)),
        Err(Error::Incomplete)
    ));
}

#[test]
fn nested_event_and_deployment_tampering_cannot_hide_under_a_new_outer_checksum() {
    let mut body = body();
    body.events[0].extend([0xf8, 0x7f, 1]);
    assert!(matches!(
        Archive::decode(&seal(&body)),
        Err(Error::Encoding)
    ));
    let mut body = self::body();
    let mut journal = kinetra_protocol::deployment_wire::SealedJournal::decode(
        body.deployment_journal.as_ref().unwrap().as_slice(),
    )
    .unwrap();
    journal.sha256[0] ^= 1;
    body.deployment_journal = Some(journal.encode_to_vec());
    assert!(matches!(
        Archive::decode(&seal(&body)),
        Err(Error::Deployment(_))
    ));
}

#[test]
fn preflight_bounds_repeated_and_oversized_events_before_nested_decoding() {
    let mut body = body();
    body.events = vec![Vec::new(); 9];
    assert!(matches!(Archive::decode(&seal(&body)), Err(Error::Bounds)));
    body.events = vec![vec![0; MAX_EPISODE_EVENT_BYTES + 1]];
    assert!(matches!(Archive::decode(&seal(&body)), Err(Error::Bounds)));
    assert!(EpisodeArchive::<0, 8>::decode(&[]).is_err());
    assert!(EpisodeArchive::<8, 0>::decode(&[]).is_err());
}

#[test]
fn bounded_io_rejects_oversize_and_reports_sink_failure() {
    struct Infinite(usize);
    impl io::Read for Infinite {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            buf.fill(0);
            self.0 += buf.len();
            Ok(buf.len())
        }
    }
    struct Failing;
    impl io::Write for Failing {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("injected sink failure"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let decoded = Archive::read_from(&mut io::Cursor::new(archive().encode().unwrap())).unwrap();
    assert_eq!(decoded.events(), events());
    let mut source = Infinite(0);
    assert!(matches!(
        Archive::read_from(&mut source),
        Err(Error::Bounds)
    ));
    assert_eq!(source.0, MAX_EPISODE_ARCHIVE_BYTES + 1);
    assert!(matches!(
        archive().write_to(&mut Failing),
        Err(Error::Io(_))
    ));
}

#[test]
fn legacy_archive_roundtrip_keeps_its_original_version_and_bytes() {
    let mut legacy = body();
    legacy.version = 1;
    let bytes = seal(&legacy);
    let reopened = Archive::decode(&bytes).expect("legacy archive");
    assert_eq!(reopened.encode().expect("canonical legacy encoding"), bytes);
    assert_eq!(reopened.events(), archive().events());
}

#[cfg(unix)]
#[test]
fn publication_and_interrupted_staging_recovery_preserve_complete_archives() {
    use kinetra_protocol::{ArchivePublicationState, ArchivePublishStage};
    let root = std::env::temp_dir().join(format!(
        "kinetra-archive-publication-{}",
        std::process::id()
    ));
    std::fs::create_dir(&root).expect("private test directory");
    let destination = root.join("episode.pb");
    let staging = root.join("episode.pending");
    let expected = archive().encode().expect("encoding");
    archive()
        .publish_new(&destination, &staging)
        .expect("publish");
    assert_eq!(std::fs::read(&destination).expect("published"), expected);
    assert!(!staging.exists());
    let error = archive()
        .publish_new(&destination, &staging)
        .expect_err("never overwrite");
    assert_eq!(error.stage(), ArchivePublishStage::Destination);
    assert_eq!(error.state(), ArchivePublicationState::NotPublished);
    assert_eq!(
        std::fs::read(&destination).expect("original remains"),
        expected
    );
    assert_eq!(
        std::fs::read(&staging).expect("complete staging retained"),
        expected
    );
    archive()
        .publish_staged(&root.join("recovered.pb"), &staging)
        .expect("recover complete staged bytes");
    assert!(!staging.exists());
    assert_eq!(
        std::fs::read(root.join("recovered.pb")).expect("recovered"),
        expected
    );
    std::fs::write(&staging, &expected[..expected.len() / 2]).expect("interrupted partial write");
    assert!(
        archive()
            .publish_staged(&root.join("partial.pb"), &staging)
            .is_err()
    );
    assert!(!root.join("partial.pb").exists());
    assert_eq!(
        std::fs::read(&staging).expect("partial evidence retained"),
        &expected[..expected.len() / 2]
    );
    std::fs::remove_file(&staging).expect("remove owned partial");
    std::fs::write(&staging, &expected).expect("complete staging");
    std::fs::hard_link(&staging, root.join("linked.pb")).expect("interrupted after atomic link");
    archive()
        .publish_staged(&root.join("linked.pb"), &staging)
        .expect("finish directory sync and cleanup");
    assert!(!staging.exists());
    assert_eq!(
        std::fs::read(root.join("linked.pb")).expect("linked archive"),
        expected
    );
    std::fs::remove_dir_all(root).expect("remove owned test directory");
}

#[cfg(unix)]
#[test]
fn publication_rejects_existing_staging_aliases_and_foreign_parents() {
    use kinetra_protocol::{ArchivePublicationState, ArchivePublishStage};
    let root = std::env::temp_dir().join(format!("kinetra-archive-paths-{}", std::process::id()));
    std::fs::create_dir(&root).expect("test directory");
    let destination = root.join("episode.pb");
    let staging = root.join("stage.pb");
    std::fs::write(&staging, b"preserve me").expect("existing staging");
    let error = archive()
        .publish_new(&destination, &staging)
        .expect_err("existing staging");
    assert_eq!(error.stage(), ArchivePublishStage::Staging);
    assert_eq!(error.state(), ArchivePublicationState::NotPublished);
    assert_eq!(std::fs::read(&staging).expect("unchanged"), b"preserve me");
    assert!(!destination.exists());
    assert!(archive().publish_new(&staging, &staging).is_err());
    assert!(
        archive()
            .publish_new(&destination, &root.join("other/stage.pb"))
            .is_err()
    );
    std::fs::remove_file(&staging).expect("remove owned staging");
    std::fs::write(root.join("real.pb"), archive().encode().expect("bytes")).expect("real file");
    std::os::unix::fs::symlink(root.join("real.pb"), &staging).expect("staging symlink");
    assert!(archive().publish_staged(&destination, &staging).is_err());
    assert!(!destination.exists());
    std::fs::remove_dir_all(root).expect("remove owned test directory");
}

#[cfg(unix)]
#[test]
fn concurrent_publishers_never_replace_the_winning_archive() {
    let root = std::env::temp_dir().join(format!("kinetra-archive-race-{}", std::process::id()));
    std::fs::create_dir(&root).expect("test directory");
    let destination = root.join("episode.pb");
    let first_staging = root.join("first.pending");
    let second_staging = root.join("second.pending");
    let first = archive();
    let second = new(events(), 2).expect("different archive without deployment");
    let barrier = std::sync::Barrier::new(2);
    let (left, right) = std::thread::scope(|scope| {
        let left = scope.spawn(|| {
            barrier.wait();
            first.publish_new(&destination, &first_staging)
        });
        let right = scope.spawn(|| {
            barrier.wait();
            second.publish_new(&destination, &second_staging)
        });
        (
            left.join().expect("first publisher"),
            right.join().expect("second publisher"),
        )
    });
    assert_ne!(left.is_ok(), right.is_ok(), "exactly one new destination");
    let expected = if left.is_ok() { &first } else { &second };
    assert_eq!(
        std::fs::read(&destination).expect("winner"),
        expected.encode().expect("bytes")
    );
    let retained = if left.is_ok() {
        second_staging
    } else {
        first_staging
    };
    assert!(
        Archive::read_from(&mut std::fs::File::open(retained).expect("loser staging retained"))
            .is_ok()
    );
    std::fs::remove_dir_all(root).expect("remove owned test directory");
}

fn world_source_events() -> Vec<ExecutionEvent> {
    let frame_id = FrameId::from_u128(1);
    let record = WorldEntityRecord::new(
        WorldEntityId::from_u128(2),
        WorldEntityClass::Landmark,
        WorldEntityGeometry::point(PlanarPose::new(frame_id, 0.25, 0.0, 0.0).expect("point")),
        WorldEntityConfidence::new(0.9).expect("confidence"),
        StateVersion::new(1),
        StateSourceId::from_u128(3),
        time(1),
        time(100),
    )
    .expect("record");
    let frame = WorldFrameMetadata::new(
        EventId::from_u128(6),
        WorldSceneRevision::new(0),
        WorldSceneRevision::new(1),
        1,
        time(10),
    )
    .expect("frame");
    [
        ExecutionEventPayload::WorldFrameEntity {
            entry: WorldFrameEntity::new(frame, 0, record).expect("entry"),
        },
        ExecutionEventPayload::WorldFrameCommitted { frame },
    ]
    .into_iter()
    .enumerate()
    .map(|(i, payload)| {
        ExecutionEvent::new(
            EventId::from_u128(5 + i as u128),
            EpisodeId::from_u128(4),
            ExecutionId::from_u128(8),
            EventSequence::new(i as u64),
            time(10),
            payload,
        )
        .expect("source event")
    })
    .collect()
}
fn world_source(runtime: u128, generation: u128) -> kinetra_protocol::WorldSourceArchive<8> {
    kinetra_protocol::WorldSourceArchive::new(
        RuntimeId::new(runtime).expect("runtime"),
        RuntimeGenerationId::new(generation).expect("generation"),
        world_source_events(),
        2,
    )
    .expect("source")
}
#[test]
fn world_source_rejects_partial_tail_producer_loss_capacity_and_non_world_payload() {
    use kinetra_protocol::WorldSourceArchive;
    let new = |events, count| {
        WorldSourceArchive::<8>::new(
            RuntimeId::new(1).expect("runtime"),
            RuntimeGenerationId::new(8).expect("generation"),
            events,
            count,
        )
    };
    assert_eq!(world_source(1, 8).events(), world_source_events());
    assert!(matches!(
        new(world_source_events(), 3),
        Err(Error::Incomplete)
    ));
    assert!(matches!(
        new(vec![world_source_events()[0]], 1),
        Err(Error::Incomplete)
    ));
    let mut mixed = world_source_events();
    mixed[0] = event(1, 0, 10);
    assert!(matches!(new(mixed, 2), Err(Error::Encoding)));
    assert!(matches!(
        WorldSourceArchive::<1>::new(
            RuntimeId::new(1).expect("runtime"),
            RuntimeGenerationId::new(8).expect("generation"),
            world_source_events(),
            2
        ),
        Err(Error::Bounds)
    ));
}
#[test]
fn world_bundle_requires_matching_epoch_distinct_episodes_and_world_execution() {
    use kinetra_protocol::WorldEpisodeArchive;
    assert!(matches!(
        WorldEpisodeArchive::<8, 8, 8>::new(archive(), world_source(2, 8)),
        Err(Error::Identity)
    ));
    assert!(matches!(
        WorldEpisodeArchive::<8, 8, 8>::new(archive(), world_source(1, 9)),
        Err(Error::Identity)
    ));
    assert!(matches!(
        WorldEpisodeArchive::<8, 8, 8>::new(archive(), world_source(1, 8)),
        Err(Error::Incomplete)
    ));
}
#[test]
fn world_bundle_rejects_nested_length_before_allocating_nested_members() {
    use kinetra_protocol::WorldEpisodeArchive;
    // Canonical outer seal around a deliberately truncated oversized member header.
    let mut body = vec![8, 1, 18];
    prost::encoding::encode_varint(MAX_EPISODE_ARCHIVE_BYTES as u64 + 1, &mut body);
    assert!(matches!(
        WorldEpisodeArchive::<8, 8, 8>::decode(&seal_bytes(body)),
        Err(Error::Bounds)
    ));
    let bytes = dto::WorldLinkedArchive {
        version: 99,
        execution_archive: vec![],
        source_archive: vec![],
    }
    .encode_to_vec();
    assert!(matches!(
        WorldEpisodeArchive::<8, 8, 8>::decode(&seal_bytes(bytes)),
        Err(Error::Version(99))
    ));
    let mut bytes = dto::WorldLinkedArchive {
        version: 1,
        execution_archive: vec![],
        source_archive: vec![],
    }
    .encode_to_vec();
    bytes.extend_from_slice(&[8, 1]);
    assert!(matches!(
        WorldEpisodeArchive::<8, 8, 8>::decode(&seal_bytes(bytes)),
        Err(Error::Encoding)
    ));
}

#[test]
fn resealed_world_bundle_cannot_hide_wrong_source_count_identity_or_encoding() {
    use kinetra_protocol::WorldEpisodeArchive;
    let source = dto::WorldSourceArchive {
        version: 1,
        runtime_id: 1u128.to_be_bytes().to_vec(),
        runtime_generation: 8u128.to_be_bytes().to_vec(),
        episode_id: 4u128.to_be_bytes().to_vec(),
        execution_id: 8u128.to_be_bytes().to_vec(),
        events: world_source_events()
            .iter()
            .map(|event| {
                kinetra_protocol::encode_execution_event(event)
                    .expect("encode event")
                    .encode_to_vec()
            })
            .collect(),
        event_count: 2,
    };
    let decode = |bytes| {
        WorldEpisodeArchive::<8, 8, 8>::decode(&seal_bytes(
            dto::WorldLinkedArchive {
                version: 1,
                execution_archive: archive().encode().expect("owner"),
                source_archive: bytes,
            }
            .encode_to_vec(),
        ))
    };
    // Correct members reach the explicit missing-World-proposal guard.
    assert!(matches!(
        decode(source.encode_to_vec()),
        Err(Error::Incomplete)
    ));
    let mut changed = source.clone();
    changed.event_count = 3;
    assert!(matches!(
        decode(changed.encode_to_vec()),
        Err(Error::Incomplete)
    ));
    let mut changed = source.clone();
    changed.episode_id = 99u128.to_be_bytes().to_vec();
    assert!(matches!(
        decode(changed.encode_to_vec()),
        Err(Error::Identity)
    ));
    let mut changed = source.clone();
    changed.events = vec![source.events[1].clone(); 2];
    assert!(matches!(
        decode(changed.encode_to_vec()),
        Err(Error::Sequence)
    ));
    let mut changed = source.encode_to_vec();
    changed.extend_from_slice(&[72, 1]);
    assert!(matches!(decode(changed), Err(Error::Encoding)));
    let bytes = seal_bytes(
        dto::WorldLinkedArchive {
            version: 1,
            execution_archive: archive().encode().expect("owner"),
            source_archive: source.encode_to_vec(),
        }
        .encode_to_vec(),
    );
    assert!(EpisodeArchive::<8, 8>::decode(&bytes).is_err());
}

#[test]
fn delayed_device_observation_roundtrips_without_lowering_evidence_high_water() {
    let observation = ExecutionEvent::new(
        EventId::from_u128(2),
        EpisodeId::from_u128(7),
        ExecutionId::from_u128(9),
        EventSequence::new(1),
        time(30),
        ExecutionEventPayload::Observed {
            observation: MotionObservation::new(
                DeviceId::from_u128(3),
                time(10),
                PlanarPose::new(FrameId::from_u128(1), 0.0, 0.0, 0.0).expect("pose"),
                PlanarVelocity::stationary(FrameId::from_u128(1)),
            ),
        },
    )
    .expect("original acquisition precedes recorded arrival");
    let source = vec![event(1, 0, 20), observation, event(3, 2, 40)];
    let archive = new(source.clone(), 3).expect("delayed observation envelope");
    let reopened =
        Archive::read_from(&mut archive.encode().expect("encode").as_slice()).expect("read");
    assert_eq!(reopened.events(), source);
    let sealed =
        dto::SealedArchive::decode(archive.encode().expect("encode").as_slice()).expect("sealed");
    let mut legacy = dto::Archive::decode(sealed.body.as_slice()).expect("body");
    legacy.version = 1;
    assert!(matches!(
        Archive::read_from(&mut seal(&legacy).as_slice()),
        Err(Error::Time)
    ));
    let mut regressed = source.clone();
    regressed[2] = ExecutionEvent::new(
        EventId::from_u128(3),
        EpisodeId::from_u128(7),
        ExecutionId::from_u128(9),
        EventSequence::new(2),
        time(40),
        ExecutionEventPayload::VerificationCompleted {
            conclusion: VerificationConclusion::Verified,
            verified_at: time(15),
        },
    )
    .expect("typed but regressed later evidence");
    assert!(matches!(new(regressed, 3), Err(Error::Time)));
    let ExecutionEventPayload::Observed { observation: old } = observation.payload() else {
        panic!("observation");
    };
    let other_clock = ExecutionEvent::new(
        observation.event_id(),
        observation.episode_id(),
        observation.execution_id(),
        observation.sequence(),
        observation.recorded_at(),
        ExecutionEventPayload::Observed {
            observation: MotionObservation::new(
                old.device_id(),
                Timestamp::from_nanos(ClockDomain::monotonic(99).expect("clock"), 10),
                old.pose(),
                old.velocity(),
            ),
        },
    );
    // Typed events themselves forbid a source/recording clock substitution.
    assert!(other_clock.is_err());
}

#[test]
fn calibration_acceptance_archive_is_lossless_and_never_relabelled_as_legacy() {
    let acceptance = CalibrationAcceptance::new(
        StateSourceId::from_u128(77),
        StateVersion::new(3),
        time(20),
        CalibrationAcceptanceChange::Invalidated(
            CalibrationInvalidationReason::QualificationRejected,
        ),
    )
    .expect("absence");
    let entry = ExecutionEvent::new(
        EventId::from_u128(1),
        EpisodeId::from_u128(7),
        ExecutionId::from_u128(9),
        EventSequence::FIRST,
        time(20),
        ExecutionEventPayload::CalibrationAcceptanceRecorded { acceptance },
    )
    .expect("event");
    let source = vec![entry, event(2, 1, 30)];
    let archive = new(source.clone(), 2).expect("structural envelope only");
    let bytes = archive.encode().expect("encode");
    assert_eq!(Archive::decode(&bytes).expect("reopen").events(), source);
    let sealed = dto::SealedArchive::decode(bytes.as_slice()).expect("sealed");
    let mut body = dto::Archive::decode(sealed.body.as_slice()).expect("body");
    body.version = 1;
    assert!(matches!(
        Archive::decode(&seal(&body)),
        Err(Error::Encoding)
    ));
}

fn calibration_source_events() -> Vec<ExecutionEvent> {
    let owner = StateSourceId::from_u128(77);
    let region = CalibratedImageRegion::new(
        ImagePixel::new(1.0, 1.0).expect("lower"),
        ImagePixel::new(62.0, 62.0).expect("upper"),
    )
    .expect("region");
    [(1, 20, Some((1, 5))), (2, 30, None), (3, 40, Some((2, 35)))]
        .into_iter()
        .enumerate()
        .map(|(index, (revision, at, configuration))| {
            let change = configuration.map_or(
                CalibrationAcceptanceChange::Invalidated(CalibrationInvalidationReason::Withdrawn),
                |(version, observed)| {
                    CalibrationAcceptanceChange::Accepted(
                        PlanarImageCalibration::new(PlanarImageCalibrationSpec {
                            id: PlanarCalibrationId::new(23).expect("id"),
                            source: StateSourceId::from_u128(10),
                            version: StateVersion::new(version),
                            observed_at: time(observed),
                            valid_until: time(100),
                            camera_frame: FrameId::from_u128(8),
                            target_frame: FrameId::from_u128(11),
                            width: 64,
                            height: 64,
                            rectification: ImageRectification::IdealPinhole {
                                configuration: BulkDataDigest::from_bytes([5; 32]),
                            },
                            region,
                            pixel_to_plane: [0.01, 0.0, 0.0, 0.0, 0.01, 0.0, 0.0, 0.0, 1.0],
                        })
                        .expect("calibration"),
                    )
                },
            );
            let acceptance =
                CalibrationAcceptance::new(owner, StateVersion::new(revision), time(at), change)
                    .expect("acceptance");
            ExecutionEvent::new(
                EventId::from_u128(index as u128 + 1),
                EpisodeId::from_u128(7),
                ExecutionId::from_u128(9),
                EventSequence::new(index as u64),
                time(at + 1),
                ExecutionEventPayload::CalibrationAcceptanceRecorded { acceptance },
            )
            .expect("event")
        })
        .collect()
}

#[test]
fn independent_calibration_source_roundtrips_past_absence_and_future_recovery() {
    use kinetra_protocol::CalibrationSourceArchive;
    let events = calibration_source_events();
    let source = CalibrationSourceArchive::<8>::new(
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(8).expect("generation"),
        StateSourceId::from_u128(77),
        events.clone(),
        3,
    )
    .expect("complete source");
    let root = std::env::temp_dir().join(format!(
        "kinetra-calibration-source-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    std::fs::create_dir(&root).expect("exclusive private test directory");
    let path = root.join("source.pb");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .expect("new source file");
    source.write_to(&mut file).expect("write and flush source");
    file.sync_all().expect("explicit file synchronization");
    drop(file);
    let reopened = CalibrationSourceArchive::<8>::read_from(
        &mut std::fs::File::open(&path).expect("independent open"),
        StateSourceId::from_u128(77),
    )
    .expect("reopen against trusted owner");
    std::fs::remove_file(&path).expect("remove own source file");
    std::fs::remove_dir(&root).expect("remove own test directory");
    assert_eq!(reopened.events(), events);
    assert_eq!(reopened.runtime_id(), source.runtime_id());
    assert_eq!(reopened.generation(), source.generation());
    assert_eq!(reopened.episode_id(), source.episode_id());
    assert_eq!(reopened.execution_id(), source.execution_id());
    assert!(reopened.history().at(time(19)).expect("unknown").is_none());
    for at in [20, 29, 30, 39, 40, 99] {
        assert_eq!(
            reopened.history().at(time(at)).expect("retained"),
            source.history().at(time(at)).expect("original")
        );
    }
    assert!(matches!(
        reopened
            .history()
            .at(time(35))
            .expect("absence")
            .expect("recorded withdrawal")
            .change(),
        CalibrationAcceptanceChange::Invalidated(CalibrationInvalidationReason::Withdrawn)
    ));
}

#[test]
fn independent_calibration_source_rejects_loss_wrong_owner_capacity_and_non_source_payload() {
    use kinetra_protocol::CalibrationSourceArchive;
    let events = calibration_source_events();
    let make = |events, count, owner| {
        CalibrationSourceArchive::<8>::new(
            RuntimeId::new(1).expect("runtime"),
            RuntimeGenerationId::new(8).expect("generation"),
            StateSourceId::from_u128(owner),
            events,
            count,
        )
    };
    assert!(matches!(
        make(events.clone(), 4, 77),
        Err(Error::Incomplete)
    ));
    assert!(matches!(
        make(events[..2].to_vec(), 3, 77),
        Err(Error::Incomplete)
    ));
    let wrong = make(events.clone(), 3, 88).expect_err("independent owner differs");
    assert!(matches!(
        wrong,
        Error::Calibration(CalibrationHistoryError::Source)
    ));
    assert!(std::error::Error::source(&wrong).is_some());
    assert!(matches!(
        CalibrationSourceArchive::<2>::new(
            RuntimeId::new(1).expect("runtime"),
            RuntimeGenerationId::new(8).expect("generation"),
            StateSourceId::from_u128(77),
            events.clone(),
            3
        ),
        Err(Error::Bounds)
    ));
    let mut mixed = events;
    mixed[2] = event(3, 2, 41);
    assert!(matches!(make(mixed, 3, 77), Err(Error::Encoding)));
}

#[test]
fn calibration_source_resealed_tampering_still_fails_owner_count_sequence_version_and_identity() {
    use kinetra_protocol::CalibrationSourceArchive;
    let source = CalibrationSourceArchive::<8>::new(
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(8).expect("generation"),
        StateSourceId::from_u128(77),
        calibration_source_events(),
        3,
    )
    .expect("source");
    let bytes = source.encode().expect("encode");
    assert!(CalibrationSourceArchive::<8>::decode(&bytes, StateSourceId::from_u128(88)).is_err());
    let sealed = dto::SealedArchive::decode(bytes.as_slice()).expect("sealed");
    let original = dto::CalibrationSourceArchive::decode(sealed.body.as_slice()).expect("body");
    for mutation in 0..5 {
        let mut body = original.clone();
        match mutation {
            0 => body.event_count = 4,
            1 => {
                body.events.pop();
            }
            2 => body.events.swap(0, 1),
            3 => body.version = 2,
            _ => body.episode_id = 0u128.to_be_bytes().to_vec(),
        }
        let body = body.encode_to_vec();
        let bytes = dto::SealedArchive {
            sha256: Sha256::digest(&body).to_vec(),
            body,
        }
        .encode_to_vec();
        assert!(
            CalibrationSourceArchive::<8>::decode(&bytes, StateSourceId::from_u128(77)).is_err(),
            "mutation {mutation}"
        );
    }
}

#[test]
fn calibration_source_io_is_bounded_and_preserves_read_and_write_failures() {
    use kinetra_protocol::CalibrationSourceArchive;
    struct Failing;
    impl io::Read for Failing {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("source read failed"))
        }
    }
    impl io::Write for Failing {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("source write failed"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("source flush failed"))
        }
    }
    let owner = StateSourceId::from_u128(77);
    assert!(matches!(
        CalibrationSourceArchive::<8>::read_from(&mut io::repeat(0), owner),
        Err(Error::Bounds)
    ));
    assert!(matches!(
        CalibrationSourceArchive::<0>::read_from(&mut Failing, owner),
        Err(Error::Bounds)
    ));
    assert!(matches!(
        CalibrationSourceArchive::<8>::read_from(&mut Failing, owner),
        Err(Error::Io(_))
    ));
    let source = CalibrationSourceArchive::<8>::new(
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(8).expect("generation"),
        owner,
        calibration_source_events(),
        3,
    )
    .expect("source");
    assert!(matches!(source.write_to(&mut Failing), Err(Error::Io(_))));
}

#[test]
fn visual_bundle_bounds_version_canonical_seal_and_capacity_are_checked_before_members() {
    struct FailedRead;
    impl io::Read for FailedRead {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("read failure"))
        }
    }
    use kinetra_protocol::{MAX_WORLD_EPISODE_ARCHIVE_BYTES, VisualEpisodeArchive};
    type Visual = VisualEpisodeArchive<8, 8, 8, 8>;
    let owner = StateSourceId::from_u128(77);
    for (tag, maximum) in [
        (18, MAX_WORLD_EPISODE_ARCHIVE_BYTES),
        (26, MAX_EPISODE_ARCHIVE_BYTES),
    ] {
        let mut body = vec![8, 1, tag];
        prost::encoding::encode_varint(maximum as u64 + 1, &mut body);
        assert!(matches!(
            Visual::decode(&seal_bytes(body), owner),
            Err(Error::Bounds)
        ));
    }
    let body = dto::VisualLinkedArchive {
        version: 99,
        world_archive: vec![],
        calibration_archive: vec![],
    }
    .encode_to_vec();
    assert!(matches!(
        Visual::decode(&seal_bytes(body.clone()), owner),
        Err(Error::Version(99))
    ));
    let mut duplicate = body;
    duplicate.extend_from_slice(&[8, 99]);
    assert!(matches!(
        Visual::decode(&seal_bytes(duplicate), owner),
        Err(Error::Encoding)
    ));
    assert!(matches!(
        Visual::decode(&seal_bytes(vec![8, 1, 16, 1]), owner),
        Err(Error::Encoding)
    ));
    let mut corrupt = seal_bytes(vec![8, 1]);
    let last = corrupt.len() - 1;
    corrupt[last] ^= 1;
    assert!(matches!(
        Visual::decode(&corrupt, owner),
        Err(Error::Checksum)
    ));
    assert!(matches!(
        VisualEpisodeArchive::<8, 8, 0, 8>::read_from(&mut FailedRead, owner),
        Err(Error::Bounds)
    ));
    assert!(matches!(
        Visual::read_from(&mut FailedRead, owner),
        Err(Error::Io(_))
    ));
}

#[test]
fn standalone_world_source_roundtrip_preserves_complete_original_history() {
    let original = world_source(1, 2);
    let mut bytes = Vec::new();
    original.write_to(&mut bytes).expect("sealed source write");
    let reopened = kinetra_protocol::WorldSourceArchive::<8>::read_from(&mut bytes.as_slice())
        .expect("standalone source");
    assert_eq!(reopened.events(), original.events());
    assert_eq!(reopened.runtime_id(), original.runtime_id());
    assert_eq!(reopened.generation(), original.generation());
    assert_eq!(reopened.episode_id(), original.episode_id());
    assert_eq!(reopened.execution_id(), original.execution_id());
    assert_eq!(reopened.encode().expect("canonical"), bytes);
}

#[test]
fn standalone_world_source_rejects_corrupt_noncanonical_truncated_and_wrong_capacity() {
    let original = world_source(1, 2).encode().expect("source");
    let mut corrupt = original.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 1;
    assert!(kinetra_protocol::WorldSourceArchive::<8>::decode(&corrupt).is_err());
    assert!(kinetra_protocol::WorldSourceArchive::<8>::decode(&original[..last]).is_err());
    let mut extra = original.clone();
    extra.extend_from_slice(&[0x18, 0]);
    assert!(matches!(
        kinetra_protocol::WorldSourceArchive::<8>::decode(&extra),
        Err(Error::Encoding)
    ));
    assert!(matches!(
        kinetra_protocol::WorldSourceArchive::<0>::decode(&original),
        Err(Error::Bounds)
    ));
    assert!(matches!(
        kinetra_protocol::WorldSourceArchive::<1>::decode(&original),
        Err(Error::Bounds)
    ));
}

#[test]
fn standalone_world_source_io_is_bounded_and_preserves_original_failures() {
    struct Failing(bool);
    impl io::Read for Failing {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("original World read error"))
        }
    }
    impl io::Write for Failing {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.0 {
                Ok(bytes.len())
            } else {
                Err(io::Error::other("original World write error"))
            }
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("original World flush error"))
        }
    }
    type Source = kinetra_protocol::WorldSourceArchive<8>;
    assert!(matches!(
        Source::read_from(&mut io::repeat(0)),
        Err(Error::Bounds)
    ));
    assert!(matches!(
        kinetra_protocol::WorldSourceArchive::<0>::read_from(&mut Failing(false)),
        Err(Error::Bounds)
    ));
    for (result, expected) in [
        (
            Source::read_from(&mut Failing(false)).map(|_| ()),
            "original World read error",
        ),
        (
            world_source(1, 2).write_to(&mut Failing(false)),
            "original World write error",
        ),
        (
            world_source(1, 2).write_to(&mut Failing(true)),
            "original World flush error",
        ),
    ] {
        let Err(Error::Io(cause)) = result else {
            panic!("original I/O error required")
        };
        assert_eq!(cause.to_string(), expected);
    }
}

fn skill_failure_archive() -> Archive {
    let failed = ExecutionEvent::new(
        EventId::from_u128(1),
        EpisodeId::from_u128(7),
        ExecutionId::from_u128(9),
        EventSequence::new(0),
        time(20),
        ExecutionEventPayload::SkillFailed {
            invocation_id: InvocationId::from_u128(44),
            occurred_at: time(20),
        },
    )
    .expect("synthetic skill failure");
    let terminal = ExecutionEvent::new(
        EventId::from_u128(2),
        EpisodeId::from_u128(7),
        ExecutionId::from_u128(9),
        EventSequence::new(1),
        time(30),
        ExecutionEventPayload::Terminal {
            receipt: ExecutionTerminalReceipt::new(
                ExecutionId::from_u128(9),
                IntentId::from_u128(8),
                ExecutionTermination::Failed {
                    stage: ExecutionStage::Skill,
                    reason: ExecutionFailureReason::SkillFailed,
                    occurred_at: time(20),
                },
                time(30),
            )
            .expect("synthetic terminal"),
        },
    )
    .expect("terminal event");
    Archive::new(
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(8).expect("generation"),
        vec![failed, terminal],
        2,
        None,
    )
    .expect("bounded closed archive, no causal claim")
}

#[test]
fn typed_skill_failure_roundtrips_only_in_explicit_v3_archive() {
    let archive = skill_failure_archive();
    assert_eq!(archive.schema_version(), 3);
    let bytes = archive.encode().expect("skill failure encoding");
    let reopened = Archive::decode(&bytes).expect("skill failure reopening");
    assert_eq!(reopened.events(), archive.events());
    assert_eq!(reopened.encode().expect("canonical bytes"), bytes);
}

#[test]
fn checksum_valid_skill_failure_cannot_be_relabelled_as_v1_or_v2() {
    let bytes = skill_failure_archive().encode().expect("new archive");
    let original = dto::SealedArchive::decode(bytes.as_slice()).expect("envelope");
    for version in [1, 2] {
        let mut body = dto::Archive::decode(original.body.as_slice()).expect("body");
        body.version = version;
        let body = body.encode_to_vec();
        let bytes = dto::SealedArchive {
            sha256: Sha256::digest(&body).to_vec(),
            body,
        }
        .encode_to_vec();
        assert!(matches!(Archive::decode(&bytes), Err(Error::Encoding)));
    }
}

#[test]
fn skill_failure_codec_rejects_zero_invocation_and_missing_occurrence() {
    use kinetra_protocol::{decode_execution_event, encode_execution_event, wire};
    let archive = skill_failure_archive();
    let original = encode_execution_event(&archive.events()[0]).expect("valid failure");
    assert_eq!(
        decode_execution_event(original.clone()).expect("typed roundtrip"),
        archive.events()[0]
    );
    for missing_time in [false, true] {
        let mut changed = original.clone();
        let Some(wire::execution_event::Payload::SkillFailed(ref mut failed)) = changed.payload
        else {
            panic!("known failure payload")
        };
        if missing_time {
            failed.occurred_at = None;
        } else {
            failed.invocation_id = vec![0; 16];
        }
        assert!(decode_execution_event(changed).is_err());
    }
}

// Synthetic bounded envelope behavior only; independent physical replay is tested in Worker.
fn digest_world_bundle() -> kinetra_protocol::WorldEpisodeArchive<8, 8, 8> {
    let capability = CapabilityDescriptor::new(
        CapabilityId::from_u128(15),
        DeviceId::from_u128(10),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        true,
    );
    let availability = capability
        .evaluate(
            CapabilityEvidence::new(
                Health::new(HealthStatus::Healthy, time(10)),
                LifecycleState::Running,
                OperatingMode::Autonomous,
                Some(ConfigurationRevision::new(1)),
                time(40),
            )
            .expect("evidence"),
            time(20),
        )
        .expect("availability");
    let descriptor = SkillDescriptor::new(
        SkillId::from_u128(16),
        SkillRevision::new(1).expect("revision"),
        &[capability.capability_id()],
        SkillRequirementLimit::new(1).expect("requirement"),
        CancellationSupport::Supported,
    )
    .expect("descriptor");
    let context = SkillContext::new(
        InvocationId::from_u128(17),
        ExecutionId::from_u128(9),
        IntentId::from_u128(18),
        descriptor.skill_id(),
        descriptor.revision(),
        PrincipalId::from_u128(3),
        SessionId::from_u128(2),
        capability.capability_id(),
        time(10),
        time(30),
        availability,
    )
    .expect("context");
    let pose = PlanarPose::new(FrameId::from_u128(11), 0.0, 0.0, 0.0).expect("pose");
    let selection = WorldEntitySelection::new(
        WorldEntityRecord::new(
            WorldEntityId::from_u128(4),
            WorldEntityClass::Landmark,
            WorldEntityGeometry::point(pose),
            WorldEntityConfidence::new(1.0).expect("confidence"),
            StateVersion::new(1),
            StateSourceId::from_u128(14),
            time(10),
            time(40),
        )
        .expect("record"),
        WorldSceneRevision::new(1),
    );
    let proposal = context
        .propose(
            &descriptor,
            WorldMotionIntent::new(selection).expect("intent"),
            time(20),
        )
        .expect("proposal");
    let first = ExecutionEvent::new(
        EventId::from_u128(1),
        EpisodeId::from_u128(7),
        ExecutionId::from_u128(9),
        EventSequence::new(0),
        time(20),
        ExecutionEventPayload::WorldIntentProposed { proposal },
    )
    .expect("event");
    kinetra_protocol::WorldEpisodeArchive::new(
        new(vec![first, event(2, 1, 30)], 2).expect("physical envelope"),
        world_source(1, 8),
    )
    .expect("joined envelope")
}
#[test]
fn world_bundle_digest_covers_complete_original_bytes_and_preserves_canonical_members() {
    type World = kinetra_protocol::WorldEpisodeArchive<8, 8, 8>;
    let bytes = digest_world_bundle().encode().expect("canonical bytes");
    let expected: [u8; 32] = Sha256::digest(&bytes).into();
    let (decoded, digest) = World::decode_with_digest(&bytes).expect("complete original bytes");
    assert_eq!(digest, expected);
    assert_eq!(
        World::original_bytes_digest(&mut bytes.as_slice()).expect("raw original-byte inspection"),
        expected
    );
    assert_eq!(decoded.encode().expect("same members"), bytes);
    let (cold, digest) = World::read_from_with_digest(&mut bytes.as_slice()).expect("cold read");
    assert_eq!(digest, expected);
    assert_eq!(cold.encode().expect("same original bytes"), bytes);
    let mut changed = bytes.clone();
    let last = changed.len() - 1;
    changed[last] ^= 1;
    assert_ne!(
        World::original_bytes_digest(&mut changed.as_slice())
            .expect("hash does not assert decoding"),
        expected
    );
    assert!(World::decode_with_digest(&changed).is_err());
    assert!(World::read_from_with_digest(&mut changed.as_slice()).is_err());
    assert!(World::decode_with_digest(&bytes[..bytes.len() - 1]).is_err());
}
#[test]
fn world_bundle_digest_reader_stops_at_sentinel_and_preserves_io_errors() {
    use std::io::Read;
    type World = kinetra_protocol::WorldEpisodeArchive<8, 8, 8>;
    struct Failed;
    impl Read for Failed {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("original source failure"))
        }
    }
    let limit = kinetra_protocol::MAX_WORLD_EPISODE_ARCHIVE_BYTES as u64;
    let mut reader = io::repeat(0).take(limit + 2);
    assert!(matches!(
        World::read_from_with_digest(&mut reader),
        Err(Error::Bounds)
    ));
    assert_eq!(reader.limit(), 1);
    let mut raw = io::repeat(0).take(limit + 2);
    assert!(matches!(
        World::original_bytes_digest(&mut raw),
        Err(Error::Bounds)
    ));
    assert_eq!(raw.limit(), 1);
    assert!(
        matches!(World::original_bytes_digest(&mut Failed), Err(Error::Io(error)) if error.to_string() == "original source failure")
    );
    assert!(
        matches!(World::read_from_with_digest(&mut Failed), Err(Error::Io(error)) if error.to_string() == "original source failure")
    );
}
