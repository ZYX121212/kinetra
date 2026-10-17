//! Closed wire/archive fixtures. Source assertions are deliberately not source authentication.
use kinetra_core::*;
use kinetra_protocol::*;
use prost::Message;
use sha2::{Digest, Sha256};
use std::{
    io::{self, Cursor, Read},
    time::Duration,
};
fn at(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(7).expect("task epoch"), n)
}
fn realtime(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::realtime(1).expect("retention epoch"), n)
}
fn scope() -> MemoryScope {
    MemoryScope::new(PrincipalId::from_u128(3), RobotId::new(9).expect("robot")).expect("scope")
}
fn declaration() -> TaskDeclaration {
    TaskDeclaration::new(
        TaskIdentity::new(
            TaskId::from_u128(20),
            SessionId::from_u128(21),
            scope().principal(),
            at(0),
            at(1_000_000_000),
        )
        .expect("identity"),
        VisitAndReturnGoal::new(&[WorldEntityId::from_u128(4)], WorldEntityId::from_u128(5))
            .expect("goal"),
        TaskLimits::new(2, 0, 1, 128).expect("original budget"),
    )
    .expect("declaration")
}
fn request() -> AgentMemoryQueryRequest {
    AgentMemoryQueryRequest::new(
        CorrelationId::new(44).expect("cause"),
        declaration(),
        at(1_000_000),
        "knowledge",
    )
    .expect("finite request")
}
fn record(n: u128) -> MemoryRecord {
    let clock = ClockDomain::simulation(3).expect("old source epoch");
    let time = |n| Timestamp::from_nanos(clock, n);
    let old = TaskIdentity::new(
        TaskId::from_u128(1),
        SessionId::from_u128(2),
        scope().principal(),
        time(0),
        time(100),
    )
    .expect("old source identity");
    let source = MemorySourceReference::new(
        scope(),
        old,
        MemorySourceKind::Task,
        [1; 32],
        StateVersion::new(1),
        time(50),
    )
    .expect("source assertion");
    MemoryRecord::new(
        MemoryId::new(n).expect("record"),
        MemoryRevision::FIRST,
        scope(),
        MemoryKind::Knowledge,
        time(50),
        MemoryRetention::new(realtime(0), realtime(1000)).expect("retention"),
        MemoryEvidence::RecordedFact,
        Some(
            MemoryConditions::new(StateVersion::new(1), SkillRevision::new(3).expect("skill"))
                .expect("conditions"),
        ),
        "knowledge",
        &[],
        &[source],
    )
    .expect("historical assertion")
}
fn completion(records: &[MemoryRecord]) -> AgentMemoryReadCompletion {
    AgentMemoryReadCompletion {
        ordinal: 1,
        query_ordinal: 2,
        completed_at: at(2_000_000),
        wall_elapsed: Duration::from_millis(1),
        conditions: Some(
            MemoryConditions::new(StateVersion::new(1), SkillRevision::new(3).expect("skill"))
                .expect("conditions"),
        ),
        retention_now: Some(realtime(10)),
        health: AgentMemoryReadHealth::Available,
        hits: Some(
            MemorySnapshot::new(scope(), MemoryRevision::FIRST, records, &[]).expect("snapshot"),
        ),
        omitted: 0,
        exclusions: MemoryExclusions::default(),
    }
}
fn response() -> AgentMemoryQueryResponse {
    AgentMemoryQueryResponse::new(request(), scope(), completion(&[record(1)]))
        .expect("bound result")
}
#[test]
fn canonical_query_and_historical_response_preserve_full_original_bindings_without_source_authentication()
 {
    let request = request();
    assert_eq!(
        decode_agent_memory_query(&encode_agent_memory_query(&request).expect("encode"))
            .expect("decode"),
        request
    );
    let response = response();
    let bytes = encode_agent_memory_response(&response).expect("encode result");
    let reopened = decode_agent_memory_response(&bytes).expect("historical decode");
    assert_eq!(reopened, response);
    let hit = &reopened.hits().expect("loaded generation").records()[0];
    assert_ne!(
        hit.sources()[0].task(),
        reopened.request().declaration().identity()
    );
    assert_eq!(hit.sources(), record(1).sources());
    assert_eq!(hit.created_at(), record(1).created_at());
    assert_eq!(reopened.wall_elapsed(), Duration::from_millis(1));
    // The fixture never supplies physical source bytes. Valid codec does not authenticate recorded facts.
}
#[test]
fn exact_versions_unknown_duplicate_fields_and_keywords_fail_closed() {
    let bytes = encode_agent_memory_query(&request()).expect("request");
    let mut dto = agent_wire::MemoryQueryRequest::decode(bytes.as_slice()).expect("dto");
    for version in [0, 2, u32::MAX] {
        dto.version = version;
        assert!(matches!(
            decode_agent_memory_query(&dto.encode_to_vec()),
            Err(AgentMemoryWireError::Version)
        ));
    }
    dto.version = AGENT_MEMORY_QUERY_VERSION;
    for terms in ["x".repeat(257), "bad\nquery".into(), "中".repeat(86)] {
        dto.terms = terms;
        assert!(decode_agent_memory_query(&dto.encode_to_vec()).is_err());
    }
    let mut unknown = bytes.clone();
    unknown.extend([0xf8, 0x07, 0x01]);
    assert!(matches!(
        decode_agent_memory_query(&unknown),
        Err(AgentMemoryWireError::Noncanonical)
    ));
    let mut duplicate = bytes;
    duplicate.extend([0x08, 0x01]);
    assert!(matches!(
        decode_agent_memory_query(&duplicate),
        Err(AgentMemoryWireError::Noncanonical)
    ));
    assert!(matches!(
        decode_agent_memory_query(&vec![0; MAX_AGENT_MEMORY_QUERY_BYTES + 1]),
        Err(AgentMemoryWireError::Capacity)
    ));
}
#[test]
fn response_deadlines_epochs_ordinals_scope_profile_retention_and_counts_cannot_be_extended() {
    let good = encode_agent_memory_response(&response()).expect("response");
    let dto = agent_wire::MemoryQueryResponse::decode(good.as_slice()).expect("dto");
    let mutations: [fn(&mut agent_wire::MemoryQueryResponse); 12] = [
        |r| r.conditions = None,
        |r| r.ordinal = 49,
        |r| r.query_ordinal = 0,
        |r| r.query_ordinal = 129,
        |r| r.wall_elapsed_nanos = 100_000_000,
        |r| r.completed_at.as_mut().expect("time").nanos = 101_000_000,
        |r| r.completed_at.as_mut().expect("time").clock_id = vec![8; 16],
        |r| r.robot_id = 10_u128.to_be_bytes().to_vec(),
        |r| r.principal_id = 4_u128.to_be_bytes().to_vec(),
        |r| r.retention_now = None,
        |r| r.exclusions.as_mut().expect("counts").keywords = 256,
        |r| r.health = 999,
    ];
    for mutate in mutations {
        let mut r = dto.clone();
        mutate(&mut r);
        assert!(decode_agent_memory_response(&r.encode_to_vec()).is_err());
    }
    let mut value = completion(&[record(1)]);
    value.wall_elapsed = Duration::from_millis(100);
    assert!(AgentMemoryQueryResponse::new(request(), scope(), value).is_err());
    let mut value = completion(&[record(1)]);
    value.exclusions.source_corrupt = usize::MAX;
    assert!(AgentMemoryQueryResponse::new(request(), scope(), value).is_err());
}
#[test]
fn degraded_and_typed_unavailable_are_distinct_from_healthy_empty_and_false_generations() {
    let mut value = completion(&[]);
    value.health = AgentMemoryReadHealth::Degraded;
    value.exclusions.source_missing = 1;
    let response =
        AgentMemoryQueryResponse::new(request(), scope(), value).expect("explicit degraded");
    assert_eq!(
        decode_agent_memory_response(&encode_agent_memory_response(&response).expect("encode"))
            .expect("decode")
            .health(),
        AgentMemoryReadHealth::Degraded
    );
    for health in [
        AgentMemoryReadHealth::StorageUnavailable,
        AgentMemoryReadHealth::SourceUnavailable,
        AgentMemoryReadHealth::CapacityUnavailable,
    ] {
        let mut value = completion(&[]);
        value.health = health;
        assert!(AgentMemoryQueryResponse::new(request(), scope(), value).is_err());
        let mut value = completion(&[]);
        value.health = health;
        value.hits = None;
        value.retention_now = None;
        let unavailable =
            AgentMemoryQueryResponse::new(request(), scope(), value).expect("no fake generation");
        let reopened = decode_agent_memory_response(
            &encode_agent_memory_response(&unavailable).expect("encode"),
        )
        .expect("decode");
        assert!(reopened.hits().is_none());
        assert_eq!(reopened.health(), health);
    }
    let mut value = completion(&[]);
    value.health = AgentMemoryReadHealth::Available;
    value.exclusions.clock_uncertain = 1;
    assert!(AgentMemoryQueryResponse::new(request(), scope(), value).is_err());
}
#[test]
fn nested_ninth_hit_tombstone_and_noncanonical_archive_are_rejected_without_truncation() {
    let good = encode_agent_memory_response(&response()).expect("response");
    let dto = agent_wire::MemoryQueryResponse::decode(good.as_slice()).expect("dto");
    let many = (1..=9).map(record).collect::<Vec<_>>();
    let archive = MemoryArchive::new(
        MemorySnapshot::new(scope(), MemoryRevision::FIRST, &many, &[])
            .expect("valid full snapshot"),
    );
    let mut bad = dto.clone();
    bad.historical_hits_archive = Some(archive.encode().expect("full archive"));
    assert!(decode_agent_memory_response(&bad.encode_to_vec()).is_err());
    let tombstone = MemoryTombstone::new(
        MemoryId::new(2).expect("id"),
        MemoryRevision::new(2).expect("advanced deletion"),
        realtime(5),
    )
    .expect("tombstone");
    bad.historical_hits_archive = Some(
        MemoryArchive::new(
            MemorySnapshot::new(
                scope(),
                MemoryRevision::new(2).expect("generation"),
                &[record(1)],
                &[tombstone],
            )
            .expect("full snapshot"),
        )
        .encode()
        .expect("archive"),
    );
    assert!(decode_agent_memory_response(&bad.encode_to_vec()).is_err());
    let mut bad = dto;
    bad.historical_hits_archive
        .as_mut()
        .expect("archive")
        .insert(0, b' ');
    assert!(matches!(
        decode_agent_memory_response(&bad.encode_to_vec()),
        Err(AgentMemoryWireError::Noncanonical)
    ));
}
#[test]
fn rejection_preserves_burned_charge_after_expiry_but_rejects_forged_ordinals_and_reasons() {
    for code in [
        AgentMemoryRejectionCode::Binding,
        AgentMemoryRejectionCode::Expired,
        AgentMemoryRejectionCode::Closed,
        AgentMemoryRejectionCode::Exhausted,
        AgentMemoryRejectionCode::ConditionsChanged,
        AgentMemoryRejectionCode::Capacity,
        AgentMemoryRejectionCode::Invalid,
    ] {
        let rejection =
            AgentMemoryQueryRejected::new(request(), at(2_000_000_000), code, Some((1, 2)))
                .expect("after original expiry")
                .with_wall_elapsed(Duration::from_millis(125))
                .expect("measured original wait");
        assert_eq!(
            decode_agent_memory_rejected(
                &encode_agent_memory_rejected(&rejection).expect("encode")
            )
            .expect("decode"),
            rejection
        );
    }
    assert!(
        AgentMemoryQueryRejected::new(request(), at(0), AgentMemoryRejectionCode::Expired, None)
            .is_err()
    );
    assert!(
        AgentMemoryQueryRejected::new(
            request(),
            at(2_000_000),
            AgentMemoryRejectionCode::Invalid,
            Some((2, 1))
        )
        .is_err()
    );
    let r = AgentMemoryQueryRejected::new(
        request(),
        at(2_000_000),
        AgentMemoryRejectionCode::Binding,
        None,
    )
    .expect("refusal");
    let mut dto = agent_wire::MemoryQueryRejected::decode(
        encode_agent_memory_rejected(&r).expect("encode").as_slice(),
    )
    .expect("dto");
    dto.wall_elapsed_nanos = Some(1);
    assert!(decode_agent_memory_rejected(&dto.encode_to_vec()).is_err());
    dto.wall_elapsed_nanos = None;
    dto.code = 0;
    assert!(decode_agent_memory_rejected(&dto.encode_to_vec()).is_err());
}
#[test]
fn independent_query_archive_checks_kind_version_length_full_checksum_and_original_receipt() {
    let record = MemoryQueryArchive::new(MemoryQueryOutcome::Response(Box::new(response())));
    let bytes = record.encode().expect("archive");
    let (reopened, digest) = MemoryQueryArchive::decode_with_digest(&bytes).expect("reopen");
    assert_eq!(reopened, record);
    assert_eq!(digest, <[u8; 32]>::from(Sha256::digest(&bytes)));
    assert_eq!(
        MemoryQueryArchive::read_from(&mut Cursor::new(&bytes)).expect("stream"),
        record
    );
    let mut target = Vec::new();
    record.write_to(&mut target).expect("write and flush");
    assert_eq!(target, bytes);
    for offset in [12, 17, 48, 49, bytes.len() - 1] {
        let mut changed = bytes.clone();
        changed[offset] ^= 1;
        assert!(MemoryQueryArchive::decode_with_digest(&changed).is_err());
    }
    let mut changed = bytes.clone();
    changed[8..12].copy_from_slice(&2_u32.to_le_bytes());
    assert!(matches!(
        MemoryQueryArchive::decode_with_digest(&changed),
        Err(MemoryQueryArchiveError::Version)
    ));
    for n in [0, 8, 17, 48, bytes.len() - 1] {
        assert!(MemoryQueryArchive::decode_with_digest(&bytes[..n]).is_err());
    }
    let mut trailing = bytes;
    trailing.push(0);
    assert!(MemoryQueryArchive::decode_with_digest(&trailing).is_err());
    let rejected = MemoryQueryArchive::new(MemoryQueryOutcome::Rejected(Box::new(
        AgentMemoryQueryRejected::new(
            request(),
            at(2_000_000_000),
            AgentMemoryRejectionCode::Expired,
            Some((1, 2)),
        )
        .expect("rejection"),
    )));
    assert_eq!(
        MemoryQueryArchive::decode_with_digest(&rejected.encode().expect("encode"))
            .expect("reopen")
            .0,
        rejected
    );
}
#[test]
fn archive_stream_cap_and_io_error_never_become_empty_success() {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("read failed"))
        }
    }
    struct Counted {
        read: usize,
    }
    impl Read for Counted {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            b.fill(0);
            self.read += b.len();
            Ok(b.len())
        }
    }
    let mut source = Counted { read: 0 };
    assert!(matches!(
        MemoryQueryArchive::read_from(&mut source),
        Err(MemoryQueryArchiveError::Capacity)
    ));
    assert_eq!(source.read, MAX_MEMORY_QUERY_ARCHIVE_BYTES + 1);
    assert!(matches!(
        MemoryQueryArchive::read_from(&mut Broken),
        Err(MemoryQueryArchiveError::Io(_))
    ));
}
