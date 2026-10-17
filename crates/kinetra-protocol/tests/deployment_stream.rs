//! Incremental recording, torn-tail recovery, and fail-closed source validation.

use kinetra_core::*;
use kinetra_protocol::{
    DeploymentJournalError as E, DeploymentStreamError, DeploymentStreamRecovery,
    DeploymentStreamStatus as Status, DeploymentStreamWriter, MAX_DEPLOYMENT_STREAM_RECORD_BYTES,
    ModelDeploymentJournal, deployment_wire as dto,
};
use prost::Message;
use sha2::{Digest, Sha256};
use std::{
    cell::{Cell, RefCell},
    io::{self, Read, Write},
    rc::Rc,
};

fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::monotonic(1).unwrap(), n)
}
fn resource() -> ModelResourceRequirement {
    ModelResourceRequirement::new(
        ResourceId::from_u128(1),
        ResourceGeneration::new(1).unwrap(),
        ResourceCapacity::new(1).unwrap(),
    )
}
fn receipt(index: u64) -> ModelDeploymentReceipt {
    ModelDeploymentReceipt::new(
        CorrelationId::new(u128::from(index)).unwrap(),
        ExecutionId::from_u128(u128::from(index)),
        ModelId::from_u128(2),
        ModelDeploymentAction::InitialLoad {
            target: ModelRevision::new(1).unwrap(),
        },
        ModelDeploymentSnapshot::default(),
        ModelDeploymentSnapshot::default(),
        time(index * 10),
        time(index * 10 + 1),
        None,
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::ResourceUnavailable),
    )
    .unwrap()
}
fn writer<W: Write, const C: usize>(sink: W) -> DeploymentStreamWriter<W, C> {
    DeploymentStreamWriter::new(
        sink,
        EpisodeId::from_u128(3),
        RuntimeGenerationId::new(4).unwrap(),
        ModelId::from_u128(2),
        resource(),
    )
    .unwrap()
}
fn complete() -> Vec<u8> {
    let mut writer = writer::<_, 8>(Vec::new());
    writer.append(&receipt(1), 1).unwrap();
    writer.append(&receipt(2), 2).unwrap();
    writer.finish(2).unwrap()
}
fn boundaries(bytes: &[u8]) -> Vec<usize> {
    let mut ends = vec![0];
    let mut position = 0;
    while position < bytes.len() {
        let size = prost::decode_length_delimiter(&bytes[position..]).unwrap();
        position += prost::length_delimiter_len(size) + size;
        ends.push(position);
    }
    ends
}
fn records(bytes: &[u8]) -> Vec<dto::Journal> {
    boundaries(bytes)
        .windows(2)
        .map(|pair| {
            let sealed =
                dto::SealedJournal::decode_length_delimited(&bytes[pair[0]..pair[1]]).unwrap();
            dto::Journal::decode(sealed.body.as_slice()).unwrap()
        })
        .collect()
}
fn reseal(records: &[dto::Journal]) -> Vec<u8> {
    let mut previous = [0; 32];
    let mut bytes = Vec::new();
    for record in records {
        let body = record.encode_to_vec();
        previous = Sha256::new()
            .chain_update(previous)
            .chain_update(&body)
            .finalize()
            .into();
        dto::SealedJournal {
            body,
            sha256: previous.to_vec(),
        }
        .encode_length_delimited(&mut bytes)
        .unwrap();
    }
    bytes
}

#[test]
fn complete_stream_converts_to_existing_sealed_journal() {
    let bytes = complete();
    let recovered = DeploymentStreamRecovery::<8>::read_from(&mut bytes.as_slice()).unwrap();
    assert_eq!(recovered.status(), Status::Complete);
    assert_eq!(recovered.valid_bytes(), bytes.len() as u64);
    assert_eq!(recovered.episode_id(), EpisodeId::from_u128(3));
    assert_eq!(recovered.generation(), RuntimeGenerationId::new(4).unwrap());
    assert_eq!(recovered.history().receipts(), &[receipt(1), receipt(2)]);
    let encoded = recovered.into_journal().unwrap().encode().unwrap();
    assert_eq!(
        ModelDeploymentJournal::<8>::decode(&encoded)
            .unwrap()
            .history()
            .receipts(),
        &[receipt(1), receipt(2)]
    );
    assert!(ModelDeploymentJournal::<8>::decode(&bytes).is_err());
}

#[test]
fn streamed_operation_overrun_recovers_real_completion_and_unchanged_selection() {
    let requirement = resource();
    let owner = ExecutionId::from_u128(1);
    let lease = ResourceLease::from_request(
        ResourceRequest::new(
            requirement.resource_id(),
            requirement.generation(),
            owner,
            requirement.units(),
            4,
            time(10),
            time(12),
        )
        .unwrap(),
        time(10),
    );
    let evidence =
        ModelDeploymentLeaseEvidence::new_attempt(requirement, owner, time(10), time(20), lease)
            .unwrap();
    let late = ModelDeploymentReceipt::new(
        CorrelationId::new(1).unwrap(),
        owner,
        ModelId::from_u128(2),
        ModelDeploymentAction::InitialLoad {
            target: ModelRevision::new(1).unwrap(),
        },
        ModelDeploymentSnapshot::default(),
        ModelDeploymentSnapshot::default(),
        time(10),
        time(20),
        Some(evidence),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::OperationDeadlineExceeded),
    )
    .unwrap();
    let mut recorder = writer::<_, 8>(Vec::new());
    recorder.append(&late, 1).unwrap();
    let bytes = recorder.finish(1).unwrap();
    let recovered = DeploymentStreamRecovery::<8>::read_from(&mut bytes.as_slice()).unwrap();
    assert_eq!(recovered.status(), Status::Complete);
    assert_eq!(recovered.history().receipts(), &[late]);
    assert_eq!(
        recovered.history().snapshot(),
        ModelDeploymentSnapshot::default()
    );
    let encoded = recovered.into_journal().unwrap().encode().unwrap();
    assert_eq!(
        ModelDeploymentJournal::<8>::decode(&encoded)
            .unwrap()
            .history()
            .receipts(),
        &[late]
    );
}

#[test]
fn every_truncated_prefix_recovers_only_whole_records_and_never_seals() {
    let bytes = complete();
    let ends = boundaries(&bytes);
    for end in 0..bytes.len() {
        let recovered = DeploymentStreamRecovery::<8>::read_from(&mut &bytes[..end]);
        if end < ends[1] {
            assert!(recovered.is_err(), "header prefix {end}");
            continue;
        }
        let recovered = recovered.unwrap();
        let last = ends
            .iter()
            .copied()
            .filter(|offset| *offset <= end)
            .max()
            .unwrap();
        assert_eq!(recovered.valid_bytes(), last as u64);
        assert_eq!(
            recovered.history().receipts().len(),
            ends[2..4].iter().filter(|offset| **offset <= end).count()
        );
        assert_eq!(
            recovered.status(),
            if ends.contains(&end) {
                Status::Unfinished
            } else {
                Status::TornTail
            }
        );
        assert!(matches!(recovered.into_journal(), Err(E::Incomplete)));
    }
}

#[test]
fn complete_corruption_deletion_reordering_and_trailing_data_are_not_crash_prefixes() {
    let bytes = complete();
    let ends = boundaries(&bytes);
    let mut corrupt = bytes.clone();
    corrupt[ends[2] - 1] ^= 1;
    assert!(matches!(
        DeploymentStreamRecovery::<8>::read_from(&mut corrupt.as_slice()),
        Err(E::Checksum)
    ));
    for order in [[0, 2, 3], [0, 2, 1], [0, 1, 1]] {
        let altered: Vec<u8> = order
            .iter()
            .flat_map(|n| &bytes[ends[*n]..ends[*n + 1]])
            .copied()
            .collect();
        assert!(DeploymentStreamRecovery::<8>::read_from(&mut altered.as_slice()).is_err());
    }
    let mut trailing = bytes.clone();
    trailing.push(0x80);
    assert!(matches!(
        DeploymentStreamRecovery::<8>::read_from(&mut trailing.as_slice()),
        Err(E::Encoding)
    ));
    trailing = [bytes.clone(), bytes].concat();
    assert!(DeploymentStreamRecovery::<8>::read_from(&mut trailing.as_slice()).is_err());
}

#[test]
fn repaired_checksums_do_not_hide_version_identity_count_or_domain_contradictions() {
    let original = records(&complete());
    let mut changed = original.clone();
    changed[0].version = 99;
    assert!(matches!(
        DeploymentStreamRecovery::<8>::read_from(&mut reseal(&changed).as_slice()),
        Err(E::Version(99))
    ));
    let mut changed = original.clone();
    changed[1].episode_id = 9_u128.to_be_bytes().to_vec();
    assert!(matches!(
        DeploymentStreamRecovery::<8>::read_from(&mut reseal(&changed).as_slice()),
        Err(E::Encoding)
    ));
    let mut changed = original.clone();
    changed[1].receipt_count = 2;
    assert!(matches!(
        DeploymentStreamRecovery::<8>::read_from(&mut reseal(&changed).as_slice()),
        Err(E::Incomplete)
    ));
    let mut changed = original.clone();
    changed[3].receipt_count = 3;
    assert!(matches!(
        DeploymentStreamRecovery::<8>::read_from(&mut reseal(&changed).as_slice()),
        Err(E::Incomplete)
    ));
    let mut changed = original.clone();
    changed[2].receipts = changed[1].receipts.clone();
    assert!(matches!(
        DeploymentStreamRecovery::<8>::read_from(&mut reseal(&changed).as_slice()),
        Err(E::History(_))
    ));
    let mut changed = original;
    let extra = changed[2].receipts[0].clone();
    changed[1].receipts.push(extra);
    assert!(matches!(
        DeploymentStreamRecovery::<8>::read_from(&mut reseal(&changed).as_slice()),
        Err(E::Bounds)
    ));
}

#[test]
fn bounds_and_noncanonical_delimiters_reject_before_reading_large_bodies() {
    let mut oversized = Vec::new();
    prost::encode_length_delimiter(MAX_DEPLOYMENT_STREAM_RECORD_BYTES + 1, &mut oversized).unwrap();
    let prefix = oversized.len();
    oversized.extend(vec![0; MAX_DEPLOYMENT_STREAM_RECORD_BYTES * 2]);
    let mut reader = io::Cursor::new(oversized);
    assert!(matches!(
        DeploymentStreamRecovery::<8>::read_from(&mut reader),
        Err(E::Bounds)
    ));
    assert_eq!(reader.position(), prefix as u64);
    assert!(matches!(
        DeploymentStreamRecovery::<8>::read_from(&mut &[0x80, 0][..]),
        Err(E::Encoding)
    ));
    assert!(matches!(
        DeploymentStreamRecovery::<8>::read_from(&mut &[0xff; 10][..]),
        Err(E::Encoding)
    ));
    assert!(matches!(
        DeploymentStreamRecovery::<0>::read_from(&mut complete().as_slice()),
        Err(E::Bounds)
    ));
    assert!(matches!(
        DeploymentStreamRecovery::<4097>::read_from(&mut complete().as_slice()),
        Err(E::Bounds)
    ));
    assert!(matches!(
        DeploymentStreamRecovery::<1>::read_from(&mut complete().as_slice()),
        Err(E::History(_))
    ));
}

#[test]
fn source_count_and_domain_failures_do_not_mutate_a_usable_writer() {
    let mut writer = writer::<_, 1>(Vec::new());
    assert!(writer.append(&receipt(1), 2).is_err());
    writer.append(&receipt(1), 1).unwrap();
    assert!(writer.append(&receipt(2), 2).is_err());
    let bytes = writer.finish(1).unwrap();
    assert_eq!(
        DeploymentStreamRecovery::<1>::read_from(&mut bytes.as_slice())
            .unwrap()
            .history()
            .receipts(),
        &[receipt(1)]
    );
    let mut bytes = Vec::new();
    let mut writer = self::writer::<_, 8>(&mut bytes);
    writer.append(&receipt(1), 1).unwrap();
    assert!(writer.append(&receipt(1), 2).is_err());
    writer.append(&receipt(2), 2).unwrap();
    assert!(writer.finish(3).is_err());
    assert_eq!(
        DeploymentStreamRecovery::<8>::read_from(&mut bytes.as_slice())
            .unwrap()
            .status(),
        Status::Unfinished
    );
}

struct FaultSink {
    bytes: Rc<RefCell<Vec<u8>>>,
    mode: Rc<Cell<u8>>,
}
impl Write for FaultSink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match self.mode.get() {
            1 => {
                self.bytes.borrow_mut().extend_from_slice(&bytes[..3]);
                self.mode.set(2);
                Ok(3)
            }
            2 => Err(io::Error::other("write failure")),
            _ => {
                self.bytes.borrow_mut().extend_from_slice(bytes);
                Ok(bytes.len())
            }
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        if self.mode.get() == 3 {
            Err(io::Error::other("flush failure"))
        } else {
            Ok(())
        }
    }
}

#[test]
fn partial_write_and_flush_failure_poison_future_appends_and_finish() {
    for failure in [1, 3] {
        let bytes = Rc::new(RefCell::new(Vec::new()));
        let mode = Rc::new(Cell::new(0));
        let mut writer = writer::<_, 8>(FaultSink {
            bytes: Rc::clone(&bytes),
            mode: Rc::clone(&mode),
        });
        mode.set(failure);
        assert!(writer.append(&receipt(1), 1).is_err());
        let before = bytes.borrow().len();
        mode.set(0);
        assert!(matches!(
            writer.append(&receipt(2), 2),
            Err(DeploymentStreamError::Poisoned)
        ));
        assert!(matches!(
            writer.finish(1),
            Err(DeploymentStreamError::Poisoned)
        ));
        assert_eq!(bytes.borrow().len(), before);
        let recovered =
            DeploymentStreamRecovery::<8>::read_from(&mut bytes.borrow().as_slice()).unwrap();
        assert_eq!(
            recovered.status(),
            if failure == 1 {
                Status::TornTail
            } else {
                Status::Unfinished
            }
        );
        assert!(recovered.into_journal().is_err());
    }
}

#[test]
fn read_failures_do_not_turn_into_eof_recovery() {
    struct BrokenSource {
        header: io::Cursor<Vec<u8>>,
    }
    impl Read for BrokenSource {
        fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
            if self.header.position() == self.header.get_ref().len() as u64 {
                Err(io::Error::other("read failure after header"))
            } else {
                self.header.read(bytes)
            }
        }
    }
    let bytes = complete();
    let header = bytes[..boundaries(&bytes)[1]].to_vec();
    assert!(matches!(
        DeploymentStreamRecovery::<8>::read_from(&mut BrokenSource {
            header: io::Cursor::new(header)
        }),
        Err(E::Io(_))
    ));
}

#[test]
fn unknown_fields_in_envelope_or_checksum_valid_body_are_fatal() {
    let bytes = complete();
    let header_end = boundaries(&bytes)[1];
    let sealed = dto::SealedJournal::decode_length_delimited(&bytes[..header_end]).unwrap();
    let mut envelope = sealed.encode_to_vec();
    envelope.extend([0x18, 1]);
    let mut unknown = Vec::new();
    prost::encode_length_delimiter(envelope.len(), &mut unknown).unwrap();
    unknown.extend(envelope);
    assert!(matches!(
        DeploymentStreamRecovery::<8>::read_from(&mut unknown.as_slice()),
        Err(E::Encoding)
    ));
    let mut body = sealed.body;
    body.extend([0x40, 1]);
    let digest = Sha256::new()
        .chain_update([0; 32])
        .chain_update(&body)
        .finalize()
        .to_vec();
    let unknown = dto::SealedJournal {
        body,
        sha256: digest,
    }
    .encode_length_delimited_to_vec();
    assert!(matches!(
        DeploymentStreamRecovery::<8>::read_from(&mut unknown.as_slice()),
        Err(E::Encoding)
    ));
}

#[test]
fn empty_stream_cannot_be_finished_and_header_failures_return_no_writer() {
    let mut bytes = Vec::new();
    assert!(writer::<_, 8>(&mut bytes).finish(0).is_err());
    let recovered = DeploymentStreamRecovery::<8>::read_from(&mut bytes.as_slice()).unwrap();
    assert!(recovered.history().receipts().is_empty());
    assert_eq!(recovered.status(), Status::Unfinished);
    let bytes = Rc::new(RefCell::new(Vec::new()));
    assert!(
        DeploymentStreamWriter::<_, 8>::new(
            FaultSink {
                bytes,
                mode: Rc::new(Cell::new(2))
            },
            EpisodeId::from_u128(3),
            RuntimeGenerationId::new(4).unwrap(),
            ModelId::from_u128(2),
            resource(),
        )
        .is_err()
    );
}
