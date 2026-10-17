//! Trusted wire fixtures plus real saved original Episode; no provider/tool deployment.
use super::*;
use kinetra_protocol::{
    AgentMemoryQueryRequest, AgentMemoryReadHealth, AgentMemoryRejectionCode, AgentMemoryWireError,
    FrameWriter, MemoryQueryArchive, MemoryQueryOutcome, MessageKind, agent_wire,
    encode_agent_memory_query,
};
use std::{
    fs::{self, File, OpenOptions},
    io::Cursor,
    time::{SystemTime, UNIX_EPOCH},
};
fn request(id: u128, at: Timestamp, text: &str) -> AgentMemoryQueryRequest {
    AgentMemoryQueryRequest::new(
        CorrelationId::new(id).expect("cause"),
        declaration(128),
        at,
        text,
    )
    .expect("request")
}
fn admitted(
    query: &AgentMemoryQueries,
    owner: &mut TaskPlanCoordinator<u8>,
    request: AgentMemoryQueryRequest,
    conditions: Option<MemoryConditions>,
    at: Timestamp,
) -> AgentMemoryWireRead {
    match query
        .begin_request(owner, request, conditions, at)
        .expect("original clock")
    {
        AgentMemoryReadAdmission::Admitted(read) => {
            assert_eq!(
                read.wall_deadline().duration_since(read.wall_started_at()),
                read.deadline()
                    .checked_duration_since(read.request().requested_at())
                    .expect("unchanged original wait")
            );
            *read
        }
        AgentMemoryReadAdmission::Rejected(r) => panic!("unexpected refusal: {r:?}"),
    }
}
#[test]
fn saved_episode_wire_query_and_record_preserve_original_cause_and_sources() {
    let source = original();
    let snapshot = snapshot(&source);
    let query = queries();
    let mut owner = owner();
    owner
        .reserve_work(TaskWorkKind::StateQuery, at(1))
        .expect("prior query");
    let request = request(44, at(2), "episode");
    let runtime = RuntimeId::new(30).expect("runtime");
    let generation = RuntimeGenerationId::new(31).expect("generation");
    let mut bytes = Vec::new();
    AgentFrameWriter::new(runtime, generation)
        .write(
            &mut bytes,
            request.query_id(),
            &AgentFrame::MemoryQuery(request.clone()),
        )
        .expect("bounded frame");
    let envelope = AgentFrameReader::new(runtime, generation)
        .read(&mut Cursor::new(bytes))
        .expect("strict frame");
    assert_eq!(envelope.correlation_id(), request.query_id());
    let AgentFrame::MemoryQuery(decoded) = envelope.into_frame() else {
        panic!("wrong query family")
    };
    assert_eq!(decoded, request);
    let read = admitted(&query, &mut owner, decoded, Some(conditions(3)), at(3));
    assert_eq!(read.request(), &request);
    assert_eq!(read.deadline(), at(100_000_002));
    let outcome = query
        .finish_request(read, &owner, view(&snapshot, &source), at(4))
        .expect("causal result");
    let MemoryQueryOutcome::Response(response) = &outcome else {
        panic!("history unavailable")
    };
    assert_eq!(response.health(), AgentMemoryReadHealth::Available);
    assert_eq!((response.ordinal(), response.query_ordinal()), (1, 2));
    assert!(response.wall_elapsed() < Duration::from_millis(100));
    assert_eq!(
        response.hits().expect("loaded").records()[0].sources(),
        [source.source()]
    );
    assert_eq!(response.request(), &request);
    assert_eq!(response.retention_now(), Some(wall(10)));
    let rejection = kinetra_protocol::AgentMemoryQueryRejected::new(
        request.clone(),
        at(5),
        AgentMemoryRejectionCode::Capacity,
        Some((1, 2)),
    )
    .expect("causal rejection fixture");
    let frames = [
        AgentFrame::MemoryQuery(request.clone()),
        AgentFrame::MemoryResponse(response.clone()),
        AgentFrame::MemoryRejected(rejection),
    ];
    let mut stream = Vec::new();
    let mut writer = AgentFrameWriter::new(runtime, generation);
    for frame in &frames {
        writer
            .write(&mut stream, request.query_id(), frame)
            .expect("shared writer");
    }
    let mut reader = AgentFrameReader::new(runtime, generation);
    let mut stream = Cursor::new(stream);
    for (i, frame) in frames.iter().enumerate() {
        let envelope = reader.read(&mut stream).expect("same commissioned reader");
        assert_eq!(envelope.frame(), frame);
        assert_eq!(
            envelope.sequence().get(),
            u64::try_from(i + 1).expect("three bounded frames")
        );
    }
    let record = MemoryQueryArchive::new(outcome);
    let path = std::env::temp_dir().join(format!(
        "kinetra-query-record-{}-{}.mqa",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("test clock")
            .as_nanos()
    ));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&path).expect("test-owned file");
    record.write_to(&mut file).expect("write");
    file.sync_all().expect("sync");
    drop(file);
    assert_eq!(
        MemoryQueryArchive::read_from(&mut File::open(&path).expect("cold open")).expect("reopen"),
        record
    );
    fs::remove_file(path).expect("clean test-owned file");
    assert_eq!(owner.memory_queries_used(), 1);
    assert_eq!(owner.used(TaskWorkKind::StateQuery), 2);
}
#[test]
fn causal_query_id_is_not_readmitted_after_facade_recreation_or_snapshot_changes() {
    let mut owner = owner();
    let query = queries();
    let request = request(44, at(1), "");
    let read = admitted(&query, &mut owner, request.clone(), None, at(2));
    let outcome = query
        .finish_request(
            read,
            &owner,
            AgentMemoryView::Unavailable(AgentMemoryUnavailable::Storage),
            at(3),
        )
        .expect("unavailable");
    let MemoryQueryOutcome::Response(r) = outcome else {
        panic!("unavailable is a charged response")
    };
    assert_eq!(r.health(), AgentMemoryReadHealth::StorageUnavailable);
    assert!(r.hits().is_none());
    let AgentMemoryReadAdmission::Rejected(r) = queries()
        .begin_request(&mut owner, request, None, at(4))
        .expect("same clock")
    else {
        panic!("duplicate admitted")
    };
    assert_eq!(r.code(), AgentMemoryRejectionCode::Binding);
    assert_eq!(r.charge(), None);
    assert_eq!(owner.memory_queries_used(), 1);
    assert_eq!(owner.used(TaskWorkKind::StateQuery), 1);
}
#[test]
fn late_and_stopped_wire_results_preserve_charge_and_never_deliver_history() {
    let source = original();
    let snapshot = snapshot(&source);
    let query = queries();
    let mut owner = owner();
    let read = admitted(
        &query,
        &mut owner,
        request(44, at(1), ""),
        Some(conditions(3)),
        at(2),
    );
    thread::sleep(Duration::from_millis(120));
    let MemoryQueryOutcome::Rejected(r) = query
        .finish_request(read, &owner, view(&snapshot, &source), at(3))
        .expect("refusal")
    else {
        panic!("late history delivered")
    };
    assert!(r.wall_elapsed().expect("actual local timeout recorded") >= Duration::from_millis(100));
    assert_eq!(r.code(), AgentMemoryRejectionCode::Expired);
    assert_eq!(r.charge(), Some((1, 1)));
    assert_eq!(
        r.request().query_id(),
        CorrelationId::new(44).expect("cause")
    );
    let read = admitted(
        &query,
        &mut owner,
        request(45, at(4), ""),
        Some(conditions(3)),
        at(5),
    );
    owner
        .stop(CancellationReason::CallerRequested, at(6))
        .expect("Stop");
    let MemoryQueryOutcome::Rejected(r) = query
        .finish_request(read, &owner, view(&snapshot, &source), at(7))
        .expect("closed refusal")
    else {
        panic!("post Stop history delivered")
    };
    assert_eq!(r.code(), AgentMemoryRejectionCode::Closed);
    assert_eq!(r.charge(), Some((2, 2)));
}
#[test]
fn trusted_admission_time_does_not_renew_request_deadline_or_accept_future_claims() {
    let query = queries();
    let mut owner = owner();
    let AgentMemoryReadAdmission::Rejected(r) = query
        .begin_request(&mut owner, request(44, at(1), ""), None, at(100_000_001))
        .expect("same epoch")
    else {
        panic!("deadline renewed")
    };
    assert_eq!(r.code(), AgentMemoryRejectionCode::Expired);
    assert_eq!(r.charge(), Some((1, 1)));
    assert!(matches!(
        query.begin_request(&mut owner, request(45, at(3), ""), None, at(2)),
        Err(AgentMemoryWireError::Binding)
    ));
    assert_eq!(owner.memory_queries_used(), 1);
}
#[test]
fn frame_correlation_matches_body_and_refusal_does_not_reset_writer_sequence() {
    let request = request(44, at(1), "");
    let runtime = RuntimeId::new(30).expect("runtime");
    let generation = RuntimeGenerationId::new(31).expect("generation");
    let mut writer = AgentFrameWriter::new(runtime, generation);
    let mut bytes = Vec::new();
    assert!(matches!(
        writer.write(
            &mut bytes,
            CorrelationId::new(45).expect("foreign cause"),
            &AgentFrame::MemoryQuery(request.clone())
        ),
        Err(AgentFrameError::Protocol(_))
    ));
    assert!(bytes.is_empty());
    assert_eq!(
        writer
            .write(
                &mut bytes,
                request.query_id(),
                &AgentFrame::MemoryQuery(request.clone())
            )
            .expect("original sequence")
            .sequence(),
        kinetra_protocol::ProtocolSequence::FIRST
    );
    let dto = kinetra_protocol::decode_body::<agent_wire::MemoryQueryRequest>(
        &encode_agent_memory_query(&request).expect("body"),
    )
    .expect("DTO");
    let mut bad = Vec::new();
    FrameWriter::new(runtime, generation)
        .write(
            &mut bad,
            MessageKind::AgentMemoryQuery,
            CorrelationId::new(45).expect("foreign cause"),
            &dto,
        )
        .expect("mismatched fixture");
    assert!(matches!(
        AgentFrameReader::new(runtime, generation).read(&mut Cursor::new(bad)),
        Err(AgentFrameError::Protocol(_))
    ));
}
#[test]
fn changed_body_profile_preserves_wire_cause_and_original_charge() {
    let source = original();
    let snapshot = snapshot(&source);
    let query = queries();
    let mut owner = owner();
    let read = admitted(
        &query,
        &mut owner,
        request(44, at(1), ""),
        Some(conditions(3)),
        at(2),
    );
    let MemoryQueryOutcome::Rejected(r) = query
        .finish_request(
            read,
            &owner,
            AgentMemoryView::Ready {
                snapshot: &snapshot,
                sources: &source,
                conditions: Some(conditions(4)),
                retention_now: Some(wall(10)),
            },
            at(3),
        )
        .expect("changed body refusal")
    else {
        panic!("changed profile accepted")
    };
    assert_eq!(r.code(), AgentMemoryRejectionCode::ConditionsChanged);
    assert_eq!(r.charge(), Some((1, 1)));
}

#[test]
fn valid_eight_hit_payload_that_exceeds_wire_capacity_returns_charged_refusal_without_truncation() {
    // Synthetic already-captured source view: exercises data/serialization capacity, not physical fact verification.
    let clock = ClockDomain::simulation(u128::MAX).expect("old fixture epoch");
    let time = |n| Timestamp::from_nanos(clock, n);
    let sources = (1_u64..=8)
        .map(|n| {
            let task = TaskIdentity::new(
                TaskId::from_u128(u128::MAX - u128::from(n)),
                SessionId::from_u128(u128::MAX),
                scope(1).principal(),
                time(0),
                time(100),
            )
            .expect("old source task");
            MemorySourceReference::new(
                scope(1),
                task,
                MemorySourceKind::Task,
                [255; 32],
                StateVersion::new(n),
                time(50),
            )
            .expect("bounded source assertion")
        })
        .collect::<Vec<_>>();
    let body = "\"".repeat(2048);
    let tags = vec!["\"".repeat(64); 8];
    let tags = tags.iter().map(String::as_str).collect::<Vec<_>>();
    let records = (1..=8)
        .map(|n| {
            MemoryRecord::new(
                MemoryId::new(n).expect("record"),
                MemoryRevision::FIRST,
                scope(1),
                MemoryKind::Knowledge,
                time(50),
                MemoryRetention::new(wall(0), wall(10000)).expect("retention"),
                MemoryEvidence::RecordedFact,
                None,
                &body,
                &tags,
                &sources,
            )
            .expect("bounded record")
        })
        .collect::<Vec<_>>();
    let full = MemorySnapshot::new(scope(1), MemoryRevision::FIRST, &records, &[])
        .expect("eight legal records");
    assert!(
        kinetra_protocol::MemoryArchive::new(full.clone())
            .encode()
            .expect("legal full snapshot")
            .len()
            > kinetra_protocol::MAX_AGENT_MEMORY_QUERY_BYTES
    );
    let snapshot = AgentMemorySnapshot::new(&full);
    let query = queries();
    let mut owner = owner();
    let source = Probe {
        count: Cell::new(0),
        status: MemorySourceStatus::Verified,
    };
    let read = admitted(&query, &mut owner, request(44, at(1), ""), None, at(2));
    let MemoryQueryOutcome::Rejected(r) = query
        .finish_request(
            read,
            &owner,
            AgentMemoryView::Ready {
                snapshot: &snapshot,
                sources: &source,
                conditions: None,
                retention_now: Some(wall(10)),
            },
            at(3),
        )
        .expect("bounded refusal")
    else {
        panic!("oversized result silently delivered")
    };
    assert_eq!(r.code(), AgentMemoryRejectionCode::Capacity);
    assert_eq!(r.charge(), Some((1, 1)));
    assert!(r.wall_elapsed().is_some());
    assert_eq!(owner.memory_queries_used(), 1);
    assert_eq!(source.count.get(), 64);
}
#[test]
fn frame_reader_does_not_discard_unknown_memory_fields_and_previous_protocol_minor_is_refused() {
    let request = request(44, at(1), "");
    let runtime = RuntimeId::new(30).expect("runtime");
    let generation = RuntimeGenerationId::new(31).expect("generation");
    let mut body = encode_agent_memory_query(&request).expect("body");
    body.extend([0xf8, 0x07, 0x01]);
    let header = kinetra_protocol::Header::new(
        MessageKind::AgentMemoryQuery,
        runtime,
        generation,
        request.query_id(),
        kinetra_protocol::ProtocolSequence::FIRST,
        body.len(),
    )
    .expect("bounded header");
    let mut bytes = header.encode().to_vec();
    bytes.extend(body);
    assert!(matches!(
        AgentFrameReader::new(runtime, generation).read(&mut Cursor::new(&bytes)),
        Err(AgentFrameError::Memory(AgentMemoryWireError::Noncanonical))
    ));
    bytes[10..12].copy_from_slice(&(kinetra_protocol::PROTOCOL_MINOR - 1).to_be_bytes());
    assert!(matches!(
        AgentFrameReader::new(runtime, generation).read(&mut Cursor::new(bytes)),
        Err(AgentFrameError::Io(_))
    ));
}
