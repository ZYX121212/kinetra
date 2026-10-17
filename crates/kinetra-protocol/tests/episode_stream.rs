//! Structural stream tests; synthetic terminal events are not physical replay proof.
use kinetra_core::*;
use kinetra_protocol::{
    EPISODE_STREAM_VERSION, EpisodeStreamError, EpisodeStreamRecovery,
    EpisodeStreamStatus as Status, EpisodeStreamWriter, episode_wire as dto,
};
use prost::Message;
use sha2::{Digest, Sha256};
use std::{
    cell::{Cell, RefCell},
    io::{self, Write},
    rc::Rc,
};
fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::monotonic(1).expect("clock"), n)
}
fn event(index: u64) -> ExecutionEvent {
    ExecutionEvent::new(
        EventId::from_u128(u128::from(index) + 1),
        EpisodeId::from_u128(3),
        ExecutionId::from_u128(4),
        EventSequence::new(index),
        time(index + 1),
        if index == 0 {
            ExecutionEventPayload::WatchdogArmed {
                session_id: SessionId::from_u128(1),
                heartbeat_at: time(1),
                valid_until: time(9),
                armed_at: time(1),
            }
        } else {
            ExecutionEventPayload::VerificationCompleted {
                conclusion: VerificationConclusion::Verified,
                verified_at: time(index + 1),
            }
        },
    )
    .expect("event")
}
fn writer<W: Write>(sink: W) -> EpisodeStreamWriter<W, 8> {
    EpisodeStreamWriter::new(
        sink,
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(2).expect("generation"),
        EpisodeId::from_u128(3),
        ExecutionId::from_u128(4),
    )
    .expect("header")
}
fn complete() -> Vec<u8> {
    let mut writer = writer(Vec::new());
    writer.append(&event(0), 1).expect("first event");
    writer.append(&event(1), 2).expect("terminal");
    writer.finish(2).expect("footer")
}
fn boundaries(bytes: &[u8]) -> Vec<usize> {
    let mut ends = vec![0];
    let mut offset = 0;
    while offset < bytes.len() {
        let len = prost::decode_length_delimiter(&bytes[offset..]).expect("delimiter");
        offset += prost::length_delimiter_len(len) + len;
        ends.push(offset);
    }
    ends
}
#[test]
fn every_truncation_is_explicit_and_never_promoted_to_a_complete_archive() {
    let bytes = complete();
    let ends = boundaries(&bytes);
    for cut in 0..bytes.len() {
        let recovered = EpisodeStreamRecovery::<8>::read_from(&mut &bytes[..cut]);
        if cut < ends[1] {
            assert!(recovered.is_err());
            continue;
        }
        let recovered = recovered.expect("validated prefix");
        assert_eq!(
            recovered.status(),
            if ends.contains(&cut) {
                Status::Unfinished
            } else {
                Status::TornTail
            }
        );
        let expected = *ends
            .iter()
            .filter(|end| **end <= cut)
            .max()
            .expect("header");
        assert_eq!(recovered.valid_bytes(), expected as u64);
        assert_eq!(
            recovered.events().len(),
            ends[2..4].iter().filter(|end| **end <= cut).count()
        );
        assert!(
            recovered.into_archive().is_err(),
            "a terminal event alone is not a stream seal"
        );
    }
    let recovered = EpisodeStreamRecovery::<8>::read_from(&mut bytes.as_slice()).expect("complete");
    assert_eq!(recovered.status(), Status::Complete);
    assert_eq!(recovered.events(), &[event(0), event(1)]);
    assert_eq!(
        recovered.into_archive().expect("archive").events(),
        &[event(0), event(1)]
    );
}
#[test]
fn count_and_capacity_rejections_do_not_write_a_false_footer() {
    let mut bytes = Vec::new();
    {
        let mut writer = writer(&mut bytes);
        assert!(writer.append(&event(0), 2).is_err());
        writer.append(&event(0), 1).expect("correct retry");
        assert!(writer.append(&event(0), 2).is_err());
        assert!(writer.finish(1).is_err(), "nonterminal source cannot seal");
    }
    let recovered = EpisodeStreamRecovery::<8>::read_from(&mut bytes.as_slice()).expect("prefix");
    assert_eq!(recovered.status(), Status::Unfinished);
    assert_eq!(recovered.events(), &[event(0)]);
    assert!(EpisodeStreamRecovery::<0>::read_from(&mut complete().as_slice()).is_err());
    assert!(EpisodeStreamRecovery::<1>::read_from(&mut complete().as_slice()).is_err());
}
#[test]
fn complete_corruption_or_trailing_data_is_not_treated_as_a_torn_tail() {
    let mut bytes = complete();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    assert!(EpisodeStreamRecovery::<8>::read_from(&mut bytes.as_slice()).is_err());
    let mut bytes = complete();
    bytes.push(0);
    assert!(EpisodeStreamRecovery::<8>::read_from(&mut bytes.as_slice()).is_err());
    for suffix in [vec![0xff; 10], vec![0x80, 0], vec![0xff, 0xff, 0xff, 0x7f]] {
        let bytes = complete();
        let mut prefix = bytes[..boundaries(&bytes)[1]].to_vec();
        prefix.extend(suffix);
        assert!(EpisodeStreamRecovery::<8>::read_from(&mut prefix.as_slice()).is_err());
    }
}
fn records(bytes: &[u8]) -> Vec<dto::Archive> {
    boundaries(bytes)
        .windows(2)
        .map(|range| {
            let sealed = dto::SealedArchive::decode_length_delimited(&bytes[range[0]..range[1]])
                .expect("frame");
            dto::Archive::decode(sealed.body.as_slice()).expect("record")
        })
        .collect()
}
fn seal(records: &[dto::Archive]) -> Vec<u8> {
    let mut previous = [0_u8; 32];
    let mut bytes = Vec::new();
    for record in records {
        let body = record.encode_to_vec();
        previous = Sha256::new()
            .chain_update(previous)
            .chain_update(&body)
            .finalize()
            .into();
        dto::SealedArchive {
            body,
            sha256: previous.to_vec(),
        }
        .encode_length_delimited(&mut bytes)
        .expect("encoding");
    }
    bytes
}
#[test]
fn valid_checksums_cannot_hide_identity_count_version_or_record_shape_changes() {
    let original = records(&complete());
    assert_eq!(original[0].version, EPISODE_STREAM_VERSION);
    for mutation in 0..5 {
        let mut changed = original.clone();
        match mutation {
            0 => changed[1].runtime_id = vec![7; 16],
            1 => changed[1].event_count = 2,
            2 => changed[0].version = 99,
            3 => {
                let event = changed[1].events[0].clone();
                changed[1].events.push(event);
            }
            _ => changed[1].deployment_journal = Some(vec![1]),
        }
        assert!(EpisodeStreamRecovery::<8>::read_from(&mut seal(&changed).as_slice()).is_err());
    }
}
struct FailingSink {
    bytes: Rc<RefCell<Vec<u8>>>,
    remaining: Rc<Cell<usize>>,
    flush_failure: Rc<Cell<bool>>,
}
impl Write for FailingSink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let count = bytes.len().min(self.remaining.get());
        if count == 0 {
            return Err(io::Error::other("injected write failure"));
        }
        self.bytes.borrow_mut().extend_from_slice(&bytes[..count]);
        self.remaining.set(self.remaining.get() - count);
        Ok(count)
    }
    fn flush(&mut self) -> io::Result<()> {
        if self.flush_failure.get() {
            Err(io::Error::other("injected flush failure"))
        } else {
            Ok(())
        }
    }
}
#[test]
fn partial_write_and_flush_failure_poison_all_later_appends_and_sealing() {
    for flush in [false, true] {
        let bytes = Rc::new(RefCell::new(Vec::new()));
        let remaining = Rc::new(Cell::new(usize::MAX));
        let flush_failure = Rc::new(Cell::new(false));
        let mut writer = writer(FailingSink {
            bytes: Rc::clone(&bytes),
            remaining: Rc::clone(&remaining),
            flush_failure: Rc::clone(&flush_failure),
        });
        if flush {
            flush_failure.set(true);
        } else {
            remaining.set(5);
        }
        assert!(writer.append(&event(0), 1).is_err());
        remaining.set(usize::MAX);
        flush_failure.set(false);
        assert!(matches!(
            writer.append(&event(0), 1),
            Err(EpisodeStreamError::Poisoned)
        ));
        assert!(matches!(
            writer.finish(1),
            Err(EpisodeStreamError::Poisoned)
        ));
        let recovered = EpisodeStreamRecovery::<8>::read_from(&mut bytes.borrow().as_slice())
            .expect("diagnostic prefix");
        assert_eq!(
            recovered.status(),
            if flush {
                Status::Unfinished
            } else {
                Status::TornTail
            }
        );
        assert!(recovered.into_archive().is_err());
    }
}

#[test]
fn read_failure_is_not_misreported_as_recoverable_eof() {
    struct BrokenRead {
        bytes: Vec<u8>,
        offset: usize,
        fail_at: usize,
    }
    impl io::Read for BrokenRead {
        fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
            if self.offset >= self.fail_at {
                return Err(io::Error::other("injected read failure"));
            }
            let count = output.len().min(self.fail_at - self.offset);
            output[..count].copy_from_slice(&self.bytes[self.offset..self.offset + count]);
            self.offset += count;
            Ok(count)
        }
    }
    let bytes = complete();
    let fail_at = boundaries(&bytes)[1] + 3;
    let mut source = BrokenRead {
        bytes,
        offset: 0,
        fail_at,
    };
    assert!(matches!(
        EpisodeStreamRecovery::<8>::read_from(&mut source),
        Err(kinetra_protocol::EpisodeArchiveError::Io(_))
    ));
}

#[test]
fn legacy_version_three_is_read_only_and_never_an_automatic_current_fallback() {
    use kinetra_protocol::{EpisodeArchiveError, LegacyEpisodeStreamRecovery};
    let current = complete();
    let mut old_records = records(&current);
    for record in &mut old_records {
        record.version = 3;
    }
    let old = seal(&old_records);
    assert!(matches!(
        EpisodeStreamRecovery::<8>::read_from(&mut old.as_slice()),
        Err(EpisodeArchiveError::Version(3))
    ));
    let legacy = LegacyEpisodeStreamRecovery::<8>::read_from(&mut old.as_slice())
        .expect("explicit legacy read");
    assert_eq!(legacy.status(), Status::Complete);
    assert_eq!(legacy.events(), &[event(0), event(1)]);
    assert_eq!(legacy.valid_bytes(), old.len() as u64);
    assert_eq!(legacy.execution_id(), ExecutionId::from_u128(4));
    assert!(LegacyEpisodeStreamRecovery::<8>::read_from(&mut current.as_slice()).is_err());
    old_records[1].version = EPISODE_STREAM_VERSION;
    assert!(
        LegacyEpisodeStreamRecovery::<8>::read_from(&mut seal(&old_records).as_slice()).is_err()
    );
    let prefix = &old[..boundaries(&old)[2]];
    let legacy = LegacyEpisodeStreamRecovery::<8>::read_from(&mut &prefix[..]).expect("old prefix");
    assert_eq!(legacy.status(), Status::Unfinished);
    assert_eq!(legacy.events(), &[event(0)]);
}

#[test]
#[allow(clippy::too_many_lines)] // Eight fixed DTO fixtures exercise one version gate.
fn legacy_reader_rejects_world_evidence_under_a_forged_old_version() {
    use kinetra_protocol::LegacyEpisodeStreamRecovery;
    let pose = PlanarPose::new(FrameId::from_u128(1), 1.0, 2.0, 0.0).expect("pose");
    let record = WorldEntityRecord::new(
        WorldEntityId::from_u128(1),
        WorldEntityClass::Landmark,
        WorldEntityGeometry::point(pose),
        WorldEntityConfidence::new(0.9).expect("confidence"),
        StateVersion::new(1),
        StateSourceId::from_u128(2),
        time(0),
        time(10),
    )
    .expect("record");
    let intent = WorldMotionIntent::new(WorldEntitySelection::new(
        record,
        WorldSceneRevision::new(1),
    ))
    .expect("intent");
    let check = WorldMotionCheck::evaluate(
        intent,
        WorldMotionCheckStage::Admission,
        pose.frame(),
        WorldEntityConfidence::new(0.8).expect("confidence"),
        WorldSceneRevision::new(1),
        Some(record),
        time(1),
    );
    let event = ExecutionEvent::new(
        EventId::from_u128(1),
        EpisodeId::from_u128(3),
        ExecutionId::from_u128(4),
        EventSequence::FIRST,
        time(1),
        ExecutionEventPayload::WorldMotionChecked {
            intent_id: IntentId::from_u128(1),
            check,
        },
    )
    .expect("event");
    let command = ExecutionEvent::new(
        EventId::from_u128(2),
        EpisodeId::from_u128(3),
        ExecutionId::from_u128(4),
        EventSequence::FIRST,
        time(1),
        ExecutionEventPayload::WorldCommandPrepared {
            intent_id: IntentId::from_u128(1),
            action_id: kinetra_core::ActionId::from_u128(2),
            target: pose,
            action: kinetra_core::MotionAction::Stop,
            prepared_at: time(1),
        },
    )
    .expect("World Stop witness");
    let fallback = ExecutionEvent::new(
        EventId::from_u128(3),
        EpisodeId::from_u128(3),
        ExecutionId::from_u128(4),
        EventSequence::FIRST,
        time(1),
        ExecutionEventPayload::FallbackStarted {
            action_id: kinetra_core::ActionId::from_u128(2),
            trigger: kinetra_core::FallbackTrigger::WorldPrecondition,
            orphan_behavior: kinetra_core::OrphanBehavior::ControlledStop,
            started_at: time(1),
        },
    )
    .expect("World fallback");
    let terminal = ExecutionEvent::new(
        EventId::from_u128(4),
        EpisodeId::from_u128(3),
        ExecutionId::from_u128(4),
        EventSequence::FIRST,
        time(1),
        ExecutionEventPayload::Terminal {
            receipt: kinetra_core::ExecutionTerminalReceipt::new(
                ExecutionId::from_u128(4),
                IntentId::from_u128(1),
                kinetra_core::ExecutionTermination::Failed {
                    stage: kinetra_core::ExecutionStage::IntentSafety,
                    reason: kinetra_core::ExecutionFailureReason::WorldPreconditionFailed,
                    occurred_at: time(1),
                },
                time(1),
            )
            .expect("receipt"),
        },
    )
    .expect("World failure");
    let binding = StateViewBinding::new(StateViewLineage::new(
        time(0),
        [StateFieldLineage::new(
            StateFieldId::from_u128(1),
            StateSourceId::from_u128(2),
            StateVersion::new(1),
            time(0),
            time(10),
        )],
    ))
    .expect("lineage");
    let input = ModelStateInput::new(
        ModelId::from_u128(5),
        ModelRevision::new(1).expect("revision"),
        InferenceId::from_u128(6),
        ExecutionId::from_u128(7),
        time(0),
        time(5),
        binding,
    )
    .expect("input");
    let publication = WorldModelPublication::new(
        intent.selection(),
        ModelStateTransportInput::from_input(input).expect("metadata"),
        time(1),
        time(1),
        None,
    )
    .expect("publication");
    let publication = ExecutionEvent::new(
        EventId::from_u128(5),
        EpisodeId::from_u128(3),
        ExecutionId::from_u128(4),
        EventSequence::FIRST,
        time(1),
        ExecutionEventPayload::WorldModelPublicationBound { publication },
    )
    .expect("origin witness");
    let frame = WorldFrameMetadata::new(
        EventId::from_u128(7),
        WorldSceneRevision::FIRST,
        WorldSceneRevision::new(1),
        1,
        time(1),
    )
    .expect("frame");
    let entity = ExecutionEvent::new(
        EventId::from_u128(6),
        EpisodeId::from_u128(3),
        ExecutionId::from_u128(4),
        EventSequence::FIRST,
        time(1),
        ExecutionEventPayload::WorldFrameEntity {
            entry: WorldFrameEntity::new(frame, 0, record).expect("entry"),
        },
    )
    .expect("entity");
    let commit = ExecutionEvent::new(
        frame.commit_id(),
        EpisodeId::from_u128(3),
        ExecutionId::from_u128(4),
        EventSequence::FIRST,
        time(1),
        ExecutionEventPayload::WorldFrameCommitted { frame },
    )
    .expect("commit");
    let acceptance = CalibrationAcceptance::new(
        StateSourceId::from_u128(77),
        StateVersion::new(1),
        time(1),
        CalibrationAcceptanceChange::Invalidated(CalibrationInvalidationReason::Withdrawn),
    )
    .expect("acceptance");
    let calibration = ExecutionEvent::new(
        EventId::from_u128(8),
        EpisodeId::from_u128(3),
        ExecutionId::from_u128(4),
        EventSequence::FIRST,
        time(1),
        ExecutionEventPayload::CalibrationAcceptanceRecorded { acceptance },
    )
    .expect("event");
    for event in vec![
        event,
        command,
        fallback,
        terminal,
        publication,
        entity,
        commit,
        calibration,
    ]
    .into_boxed_slice()
    {
        let mut bytes = Vec::new();
        {
            let mut writer = writer(&mut bytes);
            writer.append(&event, 1).expect("World prefix");
        }
        assert_eq!(
            EpisodeStreamRecovery::<8>::read_from(&mut bytes.as_slice())
                .expect("current prefix")
                .events(),
            &[event]
        );
        let mut forged = records(&bytes);
        for record in &mut forged {
            record.version = 3;
        }
        assert!(
            LegacyEpisodeStreamRecovery::<8>::read_from(&mut seal(&forged).as_slice()).is_err()
        );
    }
}

#[test]
fn delayed_observation_stream_preserves_acquisition_and_rejects_later_time_regression() {
    let make = |sequence, recorded, payload| {
        ExecutionEvent::new(
            EventId::from_u128(u128::from(sequence) + 1),
            EpisodeId::from_u128(3),
            ExecutionId::from_u128(4),
            EventSequence::new(sequence),
            time(recorded),
            payload,
        )
        .expect("typed evidence")
    };
    let first = make(
        0,
        20,
        ExecutionEventPayload::WatchdogArmed {
            session_id: SessionId::from_u128(1),
            heartbeat_at: time(20),
            valid_until: time(90),
            armed_at: time(20),
        },
    );
    let observed = make(
        1,
        30,
        ExecutionEventPayload::Observed {
            observation: MotionObservation::new(
                DeviceId::from_u128(3),
                time(10),
                PlanarPose::new(FrameId::from_u128(1), 0.0, 0.0, 0.0).expect("pose"),
                PlanarVelocity::stationary(FrameId::from_u128(1)),
            ),
        },
    );
    let terminal = make(
        2,
        40,
        ExecutionEventPayload::VerificationCompleted {
            conclusion: VerificationConclusion::Verified,
            verified_at: time(40),
        },
    );
    let mut stream = writer(Vec::new());
    stream.append(&first, 1).expect("first");
    stream.append(&observed, 2).expect("delayed observation");
    let regressed = make(
        2,
        40,
        ExecutionEventPayload::VerificationCompleted {
            conclusion: VerificationConclusion::Verified,
            verified_at: time(15),
        },
    );
    assert!(stream.append(&regressed, 3).is_err());
    // A fresh writer verifies roundtrip independently of a rejected append.
    let mut stream = writer(Vec::new());
    for (index, event) in [first, observed, terminal].iter().enumerate() {
        stream
            .append(event, index as u64 + 1)
            .expect("valid bounded prefix");
    }
    let bytes = stream.finish(3).expect("complete stream");
    let recovered = EpisodeStreamRecovery::<8>::read_from(&mut bytes.as_slice()).expect("reopen");
    assert_eq!(recovered.status(), Status::Complete);
    assert_eq!(recovered.events(), &[first, observed, terminal]);
}
