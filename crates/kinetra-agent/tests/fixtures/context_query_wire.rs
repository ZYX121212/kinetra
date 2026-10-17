//! Trusted finite original-owner fixtures, no provider or transport authentication.
use super::*;
use kinetra_agent::{
    AgentContextReadAdmission, AgentContextWireRead, AgentFrame, AgentFrameReader, AgentFrameWriter,
};
use kinetra_core::{CorrelationId, RuntimeGenerationId, RuntimeId};
use kinetra_protocol::{
    AgentContextQueryRequest, AgentContextRejectionCode as Code, AgentContextWireError,
    ContextQueryArchive, ContextQueryOutcome, FrameWriter, MessageKind, agent_wire,
    encode_agent_context_query,
};
use std::io::Cursor;
fn request(id: u128, time: Timestamp) -> AgentContextQueryRequest {
    AgentContextQueryRequest::new(ContextId::new(id).expect("cause"), declaration(128), time)
        .expect("request")
}
fn admitted(
    q: &AgentContextQueries,
    owner: &mut TaskPlanCoordinator<WorldMotionIntent>,
    request: AgentContextQueryRequest,
    at: Timestamp,
) -> AgentContextWireRead {
    match q
        .begin_request(owner, request, profile(), at)
        .expect("comparable reception")
    {
        AgentContextReadAdmission::Admitted(read) => *read,
        AgentContextReadAdmission::Rejected(r) => panic!("unexpected refusal: {r:?}"),
    }
}
fn identities() -> (RuntimeId, RuntimeGenerationId) {
    (
        RuntimeId::new(40).expect("runtime"),
        RuntimeGenerationId::new(41).expect("generation"),
    )
}
#[test]
fn three_frame_kinds_preserve_body_cause_sequence_complete_context_and_query_record() {
    let q = queries(128, 1);
    let mut owner = TaskPlanCoordinator::new(declaration(128));
    let request = request(9, at(1));
    let read = admitted(&q, &mut owner, request.clone(), at(2));
    assert_eq!(read.request(), &request);
    assert_eq!(read.deadline(), at(100_000_001));
    let outcome = q
        .finish_request(read, &owner, views(9, profile()), at(3))
        .expect("finish");
    let ContextQueryOutcome::Response(response) = &outcome else {
        panic!("response")
    };
    assert_eq!(response.ordinal(), 1);
    assert_eq!(response.archive().recorded_packet().assembled_at(), at(3));
    assert!(response.wall_elapsed() < Duration::from_millis(100));
    let rejection = kinetra_protocol::AgentContextQueryRejected::new(
        request.clone(),
        at(4),
        Code::Capacity,
        Some(1),
        Some(Duration::from_nanos(3)),
    )
    .expect("rejection");
    let frames = [
        AgentFrame::ContextQuery(request.clone()),
        AgentFrame::ContextResponse(response.clone()),
        AgentFrame::ContextRejected(rejection),
    ];
    let (runtime, generation) = identities();
    let mut stream = Vec::new();
    let mut writer = AgentFrameWriter::new(runtime, generation);
    for frame in &frames {
        writer
            .write(&mut stream, request.correlation_id(), frame)
            .expect("write");
    }
    let mut reader = AgentFrameReader::new(runtime, generation);
    let mut stream = Cursor::new(stream);
    for (n, frame) in frames.iter().enumerate() {
        let read = reader.read(&mut stream).expect("strict read");
        assert_eq!(read.frame(), frame);
        assert_eq!(read.correlation_id(), request.correlation_id());
        assert_eq!(
            read.sequence().get(),
            u64::try_from(n + 1).expect("bounded")
        );
    }
    let record = ContextQueryArchive::new(outcome);
    let bytes = record.encode().expect("archive");
    assert_eq!(
        ContextQueryArchive::read_from(&mut Cursor::new(bytes)).expect("reopen"),
        record
    );
    assert_eq!(owner.used(TaskWorkKind::StateQuery), 1);
}
#[test]
fn substituted_full_original_task_and_reused_context_id_refuse_without_extra_charge() {
    let q = queries(128, 1);
    let mut owner = TaskPlanCoordinator::new(declaration(128));
    let changed =
        AgentContextQueryRequest::new(ContextId::new(9).expect("cause"), declaration(127), at(1))
            .expect("substitution");
    let AgentContextReadAdmission::Rejected(r) = q
        .begin_request(&mut owner, changed.clone(), profile(), at(2))
        .expect("refusal")
    else {
        panic!("admitted foreign task")
    };
    assert_eq!(r.request(), &changed);
    assert_eq!(r.code(), Code::Binding);
    assert_eq!(r.ordinal(), None);
    assert_eq!(owner.used(TaskWorkKind::StateQuery), 0);
    drop(admitted(&q, &mut owner, request(9, at(1)), at(2)));
    let AgentContextReadAdmission::Rejected(r) = queries(128, 1)
        .begin_request(&mut owner, request(9, at(3)), profile(), at(3))
        .expect("causal refusal")
    else {
        panic!("duplicate admitted")
    };
    assert_eq!(r.code(), Code::Binding);
    assert_eq!(r.ordinal(), None);
    assert_eq!(owner.used(TaskWorkKind::StateQuery), 1);
}
#[test]
fn late_reception_burns_original_charge_without_renewing_request_window() {
    let q = queries(128, 1);
    let mut owner = TaskPlanCoordinator::new(declaration(128));
    let AgentContextReadAdmission::Rejected(r) = q
        .begin_request(&mut owner, request(9, at(1)), profile(), at(100_000_001))
        .expect("refusal")
    else {
        panic!("late admitted")
    };
    assert_eq!(r.code(), Code::Expired);
    assert_eq!(r.ordinal(), Some(1));
    assert!(r.wall_elapsed().is_some());
    assert_eq!(r.request().requested_at(), at(1));
    assert_eq!(owner.used(TaskWorkKind::StateQuery), 1);
    assert!(matches!(
        q.begin_request(&mut owner, request(10, at(3)), profile(), at(2)),
        Err(AgentContextWireError::Binding)
    ));
    assert_eq!(owner.used(TaskWorkKind::StateQuery), 1);
}
#[test]
fn stopped_profile_changed_and_wall_late_results_return_charged_original_cause_refusal() {
    for scenario in 0..3 {
        let q = queries(128, 1);
        let mut owner = TaskPlanCoordinator::new(declaration(128));
        let req = request(9, at(1));
        let read = admitted(&q, &mut owner, req.clone(), at(2));
        let mut captured = views(9, profile());
        let expected = match scenario {
            0 => {
                owner
                    .stop(CancellationReason::CallerRequested, at(2))
                    .expect("stop");
                Code::Closed
            }
            1 => {
                captured.scene_revision = WorldSceneRevision::new(2);
                Code::ProfileChanged
            }
            _ => {
                std::thread::sleep(Duration::from_millis(110));
                Code::Expired
            }
        };
        let ContextQueryOutcome::Rejected(r) = q
            .finish_request(read, &owner, captured, at(3))
            .expect("refusal")
        else {
            panic!("late or changed response")
        };
        assert_eq!(r.request(), &req);
        assert_eq!(r.code(), expected);
        assert_eq!(r.ordinal(), Some(1));
        assert!(r.wall_elapsed().is_some());
        assert_eq!(owner.used(TaskWorkKind::StateQuery), 1);
    }
}
#[test]
fn mismatched_frame_correlation_does_not_reset_writer_or_deliver_body() {
    let (runtime, generation) = identities();
    let req = request(9, at(1));
    let frame = AgentFrame::ContextQuery(req.clone());
    let mut bytes = Vec::new();
    let mut writer = AgentFrameWriter::new(runtime, generation);
    assert!(
        writer
            .write(&mut bytes, CorrelationId::new(10).expect("foreign"), &frame)
            .is_err()
    );
    assert!(bytes.is_empty());
    assert_eq!(
        writer
            .write(&mut bytes, req.correlation_id(), &frame)
            .expect("valid")
            .sequence()
            .get(),
        1
    );
    let mut raw = Vec::new();
    FrameWriter::new(runtime, generation)
        .write(
            &mut raw,
            MessageKind::AgentContextQuery,
            CorrelationId::new(10).expect("foreign"),
            &kinetra_protocol::decode_body::<agent_wire::ContextQueryRequest>(
                encode_agent_context_query(&req).expect("body").as_slice(),
            )
            .expect("dto"),
        )
        .expect("foreign header fixture");
    assert!(
        AgentFrameReader::new(runtime, generation)
            .read(&mut Cursor::new(raw))
            .is_err()
    );
}
#[test]
fn unknown_fields_and_previous_minor_are_rejected_before_context_admission() {
    let (runtime, generation) = identities();
    let req = request(9, at(1));
    let mut body = encode_agent_context_query(&req).expect("body");
    body.extend_from_slice(&[0xf8, 7, 1]);
    // Raw frame fixture keeps exact unknown bytes instead of normalizing through prost.
    let header = kinetra_protocol::Header::new(
        MessageKind::AgentContextQuery,
        runtime,
        generation,
        req.correlation_id(),
        kinetra_protocol::ProtocolSequence::FIRST,
        body.len(),
    )
    .expect("header");
    let mut bytes = header.encode().to_vec();
    bytes.extend_from_slice(&body);
    assert!(matches!(
        AgentFrameReader::new(runtime, generation).read(&mut Cursor::new(bytes)),
        Err(kinetra_agent::AgentFrameError::Context(
            AgentContextWireError::Noncanonical
        ))
    ));
    let mut bytes = Vec::new();
    AgentFrameWriter::new(runtime, generation)
        .write(
            &mut bytes,
            req.correlation_id(),
            &AgentFrame::ContextQuery(req),
        )
        .expect("frame");
    bytes[10..12].copy_from_slice(&(kinetra_protocol::PROTOCOL_MINOR - 1).to_le_bytes());
    assert!(
        AgentFrameReader::new(runtime, generation)
            .read(&mut Cursor::new(bytes))
            .is_err()
    );
}

#[test]
fn lawful_large_captured_history_returns_capacity_refusal_and_keeps_original_query_charge() {
    use kinetra_core::{
        ContextMemoryCharge, ContextRecordReference, MemoryQuery, MemoryRevision, MemorySnapshot,
    };
    use kinetra_runtime::{ContextMemoryReadView, MemoryIndex};
    let q = queries(128, 1);
    let mut owner = TaskPlanCoordinator::new(declaration(128));
    drop(
        owner
            .reserve_memory_read(at(1))
            .expect("original historical read charged"),
    );
    let read = admitted(&q, &mut owner, request(9, at(2)), at(2));
    let records = large_records();
    let snapshot = MemorySnapshot::new(scope(1), MemoryRevision::FIRST, &records, &[])
        .expect("bounded captured store");
    let current = MemoryIndex::from_snapshot(&snapshot);
    let query = MemoryQuery::new(
        scope(1),
        declaration(128).identity(),
        "cup",
        profile().conditions,
        Some(wall_time(50)),
    )
    .expect("historical query");
    let mut captured = views(9, profile());
    captured.retention_now = Some(wall_time(50));
    captured.memory = AgentContextMemoryInput::Read(ContextMemoryReadView {
        charge: ContextMemoryCharge::new(1, 1).expect("original charge"),
        query: &query,
        reference: ContextRecordReference::new(
            CorrelationId::new(50).expect("read cause"),
            1,
            [3; 32],
        )
        .expect("fixture historical reference"),
        queried_at: at(1),
        loaded_generation: MemoryRevision::FIRST,
        hits: &records,
        omitted: 0,
        exclusions: kinetra_core::MemoryExclusions::default(),
        current: &current,
        sources: &CheckedSources,
    });
    let ContextQueryOutcome::Rejected(r) = q
        .finish_request(read, &owner, captured, at(3))
        .expect("explicit refusal")
    else {
        panic!("large context must not silently truncate")
    };
    assert_eq!(r.code(), Code::Capacity);
    assert_eq!(r.ordinal(), Some(2));
    assert_eq!(r.request().context_id(), ContextId::new(9).expect("cause"));
    assert_eq!(owner.used(TaskWorkKind::StateQuery), 2);
    assert_eq!(owner.memory_queries_used(), 1);
    assert_eq!(records.len(), 8);
    owner
        .stop(CancellationReason::CallerRequested, at(3))
        .expect("stop independent of encoded history");
}
fn wall_time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::realtime(99).expect("retention epoch"), n)
}
struct CheckedSources;
impl kinetra_core::MemorySource for CheckedSources {
    fn inspect(
        &self,
        _: &kinetra_core::MemorySourceReference,
        _: &kinetra_core::MemoryRecord,
    ) -> MemorySourceStatus {
        MemorySourceStatus::Verified
    }
}
fn large_records() -> Vec<kinetra_core::MemoryRecord> {
    use kinetra_core::{
        EpisodeId, ExecutionId, MemoryEvidence, MemoryId, MemoryKind, MemoryRecord,
        MemoryRetention, MemoryRevision, MemorySourceKind, MemorySourceReference,
    };
    let origin = TaskIdentity::new(
        TaskId::from_u128(u128::MAX),
        SessionId::from_u128(u128::MAX),
        scope(1).principal(),
        at(0),
        at(1_000_000_000),
    )
    .expect("controlled A");
    let sources = (0..8)
        .map(|n| {
            MemorySourceReference::new(
                scope(1),
                origin,
                MemorySourceKind::Episode {
                    episode: EpisodeId::from_u128(u128::MAX - n),
                    execution: ExecutionId::from_u128(u128::MAX),
                },
                [255; 32],
                StateVersion::new(u64::MAX),
                at(1),
            )
            .expect("controlled source assertion")
        })
        .collect::<Vec<_>>();
    let body = format!(
        "cup{}",
        "\n".repeat(kinetra_core::MAX_MEMORY_BODY_BYTES - 3)
    );
    let tag = "t".repeat(64);
    let tags = vec![tag.as_str(); 8];
    (1..=8)
        .map(|id| {
            MemoryRecord::new(
                MemoryId::new(id).expect("id"),
                MemoryRevision::FIRST,
                scope(1),
                MemoryKind::Knowledge,
                at(1),
                MemoryRetention::new(wall_time(0), wall_time(100)).expect("retention"),
                MemoryEvidence::RecordedFact,
                None,
                &body,
                &tags,
                &sources,
            )
            .expect("lawful bounded metadata fixture")
        })
        .collect()
}
