//! Controlled archive fixtures; checksums do not authenticate original physical sources.
use kinetra_core::*;
use kinetra_protocol::{MAX_MEMORY_ARCHIVE_BYTES, MemoryArchive, MemoryArchiveError};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{self, Cursor, Read, Write};

fn time(kind: ClockKind, n: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::new(kind, ClockId::new(u128::MAX).expect("full-width epoch")),
        n,
    )
}
fn scope() -> MemoryScope {
    MemoryScope::new(
        PrincipalId::from_u128(u128::MAX),
        RobotId::new(u128::MAX).expect("robot"),
    )
    .expect("scope")
}
fn record(id: u128, kind: MemoryKind) -> MemoryRecord {
    let task = TaskIdentity::new(
        TaskId::from_u128(u128::MAX),
        SessionId::from_u128(u128::MAX),
        scope().principal(),
        time(ClockKind::Simulation, 0),
        time(ClockKind::Simulation, 100),
    )
    .expect("task");
    let source = MemorySourceReference::new(
        scope(),
        task,
        MemorySourceKind::Episode {
            episode: EpisodeId::from_u128(u128::MAX),
            execution: ExecutionId::from_u128(u128::MAX),
        },
        [1; 32],
        StateVersion::new(1),
        time(ClockKind::Simulation, 10),
    )
    .expect("source");
    MemoryRecord::new(
        MemoryId::new(id).expect("id"),
        MemoryRevision::new(3).expect("corrected revision"),
        scope(),
        kind,
        time(ClockKind::Simulation, 20),
        MemoryRetention::new(time(ClockKind::Realtime, 0), time(ClockKind::Realtime, 100))
            .expect("retention"),
        MemoryEvidence::RecordedFact,
        None,
        "old physical fact 中",
        &["cup"],
        &[source],
    )
    .expect("record")
}
fn archive() -> MemoryArchive {
    let r = record(u128::MAX, MemoryKind::Experience);
    let task = r.sources()[0].task();
    let records = [
        record(1, MemoryKind::Task(task)),
        record(2, MemoryKind::Knowledge),
        r,
    ];
    let deleted = MemoryTombstone::new(
        MemoryId::new(3).expect("id"),
        MemoryRevision::new(4).expect("revision"),
        time(ClockKind::Monotonic, 90),
    )
    .expect("tombstone");
    MemoryArchive::new(
        MemorySnapshot::new(
            scope(),
            MemoryRevision::new(9).expect("generation"),
            &records,
            &[deleted],
        )
        .expect("snapshot"),
    )
}
fn edit_payload(bytes: &[u8], edit: impl FnOnce(&mut Value)) -> Vec<u8> {
    let mut envelope: Value = serde_json::from_slice(bytes).expect("fixture envelope");
    let mut payload: Value = serde_json::from_str(envelope["payload"].as_str().expect("payload"))
        .expect("fixture payload");
    edit(&mut payload);
    let payload = serde_json::to_string(&payload).expect("serialize fixture");
    envelope["sha256"] = json!(<[u8; 32]>::from(Sha256::digest(payload.as_bytes())));
    envelope["payload"] = json!(payload);
    serde_json::to_vec(&envelope).expect("fixture bytes")
}

#[test]
fn full_width_ids_all_categories_revisions_original_clocks_and_tombstones_round_trip() {
    let original = archive();
    let bytes = original.encode().expect("encode");
    let decoded = MemoryArchive::decode(&bytes).expect("decode");
    assert_eq!(decoded, original);
    assert_eq!(decoded.snapshot().records()[2].id().get(), u128::MAX);
    assert_eq!(
        decoded.snapshot().records()[2].sources()[0].recorded_at(),
        time(ClockKind::Simulation, 10)
    );
    assert_eq!(decoded.snapshot().records()[0].revision().get(), 3);
    assert_eq!(
        decoded.snapshot().tombstones()[0].removed_at(),
        time(ClockKind::Monotonic, 90)
    );
    assert_eq!(decoded.encode().expect("canonical reopen"), bytes);
}

#[test]
fn versions_digest_unknown_duplicate_fields_and_truncation_are_fatal() {
    let bytes = archive().encode().expect("bytes");
    let mut envelope: Value = serde_json::from_slice(&bytes).expect("envelope");
    envelope["version"] = json!(2);
    assert!(matches!(
        MemoryArchive::decode(&serde_json::to_vec(&envelope).expect("bytes")),
        Err(MemoryArchiveError::Version)
    ));
    envelope["version"] = json!(1);
    envelope["sha256"] = json!(vec![0; 32]);
    assert!(matches!(
        MemoryArchive::decode(&serde_json::to_vec(&envelope).expect("bytes")),
        Err(MemoryArchiveError::Checksum)
    ));
    for field in ["root", "nested"] {
        let bad = edit_payload(&bytes, |p| {
            if field == "root" {
                p["unknown"] = json!(true);
            } else {
                p["records"][0]["sources"][0]["unknown"] = json!(true);
            }
        });
        assert!(MemoryArchive::decode(&bad).is_err());
    }
    let text = String::from_utf8(bytes.clone()).expect("json").replacen(
        "\"version\":1",
        "\"version\":1,\"version\":1",
        1,
    );
    assert!(MemoryArchive::decode(text.as_bytes()).is_err());
    for n in [0, 1, bytes.len() / 2, bytes.len() - 1] {
        assert!(MemoryArchive::decode(&bytes[..n]).is_err());
    }
}

#[test]
fn checksum_valid_domain_corruption_and_capacity_are_still_rejected() {
    let bytes = archive().encode().expect("bytes");
    let mutations: Vec<fn(&mut Value)> = vec![
        |p| p["records"][0]["revision"] = json!(0),
        |p| p["records"][0]["revision"] = json!(10),
        |p| p["generation"] = json!(0),
        |p| p["records"][0]["scope"]["robot"] = json!(vec![0; 16]),
        |p| p["records"][0]["sources"][0]["digest"] = json!(vec![0; 32]),
        |p| p["records"][0]["created_at"]["kind"] = json!(8),
        |p| p["records"][0]["body"] = json!("x".repeat(2049)),
        |p| p["records"][0]["evidence"] = json!(88),
        |p| {
            let duplicate = p["records"][0].clone();
            p["records"]
                .as_array_mut()
                .expect("records")
                .push(duplicate);
        },
        |p| {
            let id = p["records"][0]["id"].clone();
            p["tombstones"][0]["id"] = id;
        },
        |p| {
            let r = p["records"][0].clone();
            p["records"] = json!(vec![r; 257]);
        },
    ];
    for change in mutations {
        let error = MemoryArchive::decode(&edit_payload(&bytes, change))
            .expect_err("domain mutation rejected");
        assert!(
            !matches!(error, MemoryArchiveError::Noncanonical),
            "must reject domain content before canonical ordering"
        );
    }
    assert!(matches!(
        MemoryArchive::decode(&vec![0; MAX_MEMORY_ARCHIVE_BYTES + 1]),
        Err(MemoryArchiveError::Capacity)
    ));
}

#[test]
fn snapshot_bounds_foreign_scope_and_deleted_identity_overlap_are_rejected() {
    let r = record(1, MemoryKind::Knowledge);
    let foreign = MemoryScope::new(scope().principal(), RobotId::new(1).expect("other robot"))
        .expect("scope");
    assert!(
        MemorySnapshot::new(
            foreign,
            MemoryRevision::FIRST,
            std::slice::from_ref(&r),
            &[]
        )
        .is_err()
    );
    assert!(
        MemorySnapshot::new(scope(), MemoryRevision::FIRST, &[r.clone(), r.clone()], &[]).is_err()
    );
    let t = MemoryTombstone::new(
        r.id(),
        MemoryRevision::new(4).expect("revision"),
        time(ClockKind::Realtime, 90),
    )
    .expect("deleted");
    assert!(MemorySnapshot::new(scope(), MemoryRevision::FIRST, &[r], &[t]).is_err());
    assert!(MemorySnapshot::new(scope(), MemoryRevision::FIRST, &[], &[t, t]).is_err());
    assert!(MemoryTombstone::new(t.id(), MemoryRevision::FIRST, t.removed_at()).is_err());
}

#[test]
fn bounded_streams_propagate_io_failures_and_never_return_an_empty_fallback() {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::ErrorKind::PermissionDenied.into())
        }
    }
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::WriteZero.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let original = archive();
    assert!(matches!(
        MemoryArchive::read_from(&mut Broken),
        Err(MemoryArchiveError::Io(_))
    ));
    assert!(matches!(
        original.write_to(&mut Broken),
        Err(MemoryArchiveError::Io(_))
    ));
    let mut over = Cursor::new(vec![0; MAX_MEMORY_ARCHIVE_BYTES + 100]);
    assert!(matches!(
        MemoryArchive::read_from(&mut over),
        Err(MemoryArchiveError::Capacity)
    ));
    assert_eq!(over.position(), (MAX_MEMORY_ARCHIVE_BYTES + 1) as u64);
    let mut saved = Vec::new();
    original.write_to(&mut saved).expect("bounded write");
    assert_eq!(
        MemoryArchive::read_from(&mut Cursor::new(saved)).expect("reopen"),
        original
    );
}

#[test]
fn aggregate_encoding_capacity_is_separate_from_individual_record_limits() {
    let base = record(1, MemoryKind::Experience);
    let source = MemorySourceReference::new(
        scope(),
        base.sources()[0].task(),
        base.sources()[0].kind(),
        [255; 32],
        StateVersion::new(u64::MAX),
        time(ClockKind::Simulation, u64::MAX),
    )
    .expect("historical source assertion");
    let body = "\"".repeat(MAX_MEMORY_BODY_BYTES);
    let tag = "\\".repeat(64);
    let records = (1..=MAX_MEMORY_RECORDS as u128)
        .map(|id| {
            MemoryRecord::new(
                MemoryId::new(id).expect("id"),
                base.revision(),
                scope(),
                MemoryKind::Experience,
                base.created_at(),
                base.retention(),
                MemoryEvidence::UnknownRecording,
                Some(
                    MemoryConditions::new(
                        StateVersion::new(u64::MAX),
                        SkillRevision::new(u64::MAX).expect("skill"),
                    )
                    .expect("conditions"),
                ),
                &body,
                &[tag.as_str(); MAX_MEMORY_TAGS],
                &[source; MAX_MEMORY_SOURCES],
            )
            .expect("individually bounded record")
        })
        .collect::<Vec<_>>();
    let snapshot = MemorySnapshot::new(
        scope(),
        MemoryRevision::new(9).expect("generation"),
        &records,
        &[],
    )
    .expect("bounded identities");
    assert!(matches!(
        MemoryArchive::new(snapshot).encode(),
        Err(MemoryArchiveError::Capacity)
    ));
}
