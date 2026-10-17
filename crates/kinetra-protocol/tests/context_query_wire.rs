//! Unauthenticated finite assertions; codec tests do not prove a live owner or current source.
use kinetra_core::{
    ClockDomain, ContextId, ContextMemory, ContextOmissions, ContextPacket, ContextPacketInput,
    ContextTaskPhase, ContextTaskProgress, ContextTaskUsage, FrameId, MemoryScope, PrincipalId,
    RobotId, SessionId, TaskDeclaration, TaskId, TaskIdentity, TaskLimits, Timestamp,
    VisitAndReturnGoal, WorldEntityConfidence, WorldEntityId, WorldSceneRevision,
};
use kinetra_protocol::{
    AgentContextQueryRejected, AgentContextQueryRequest, AgentContextQueryResponse,
    AgentContextRejectionCode as Code, AgentContextWireError, ContextArchive,
    ContextArchiveFreshness, ContextQueryArchive, ContextQueryArchiveError, ContextQueryOutcome,
    MAX_AGENT_CONTEXT_QUERY_BYTES, MAX_CONTEXT_QUERY_ARCHIVE_BYTES, agent_wire as dto,
    decode_agent_context_query, decode_agent_context_rejected, decode_agent_context_response,
    encode_agent_context_query, encode_agent_context_rejected, encode_agent_context_response,
};
use prost::Message;
use sha2::{Digest, Sha256};
use std::{io::Cursor, time::Duration};
fn at(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(1).expect("epoch"), n)
}
fn task() -> TaskDeclaration {
    TaskDeclaration::new(
        TaskIdentity::new(
            TaskId::from_u128(1),
            SessionId::from_u128(2),
            PrincipalId::from_u128(3),
            at(0),
            at(1_000_000_000),
        )
        .expect("identity"),
        VisitAndReturnGoal::new(&[WorldEntityId::from_u128(4)], WorldEntityId::from_u128(5))
            .expect("goal"),
        TaskLimits::SIMULATION,
    )
    .expect("task")
}
fn request(id: u128) -> AgentContextQueryRequest {
    AgentContextQueryRequest::new(ContextId::new(id).expect("cause"), task(), at(1))
        .expect("request")
}
fn packet() -> ContextPacket {
    let task = task();
    ContextPacket::new(ContextPacketInput {
        id: ContextId::new(9).expect("id"),
        original: &task,
        scope: MemoryScope::new(PrincipalId::from_u128(3), RobotId::new(1).expect("robot"))
            .expect("scope"),
        at: at(2),
        conditions: None,
        retention_now: None,
        control_frame: FrameId::from_u128(1),
        minimum_confidence: WorldEntityConfidence::new(0.8).expect("confidence"),
        scene_revision: WorldSceneRevision::new(1),
        progress: ContextTaskProgress::new(
            &task,
            ContextTaskPhase::Ready,
            ContextTaskUsage {
                motions: 0,
                recoveries: 0,
                model_calls: 0,
                queries: 1,
                memory_queries: 0,
                searches: 0,
                candidates: 0,
                trials: 0,
            },
            &[],
            1,
            None,
        )
        .expect("progress"),
        robot: None,
        world: &[],
        capabilities: &[],
        receipts: &[],
        bulk: &[],
        memory: ContextMemory::not_requested(),
        omissions: ContextOmissions::default(),
    })
    .expect("packet")
}
fn response() -> AgentContextQueryResponse {
    AgentContextQueryResponse::new(
        request(9),
        1,
        Duration::from_nanos(3),
        ContextArchive::new(packet()),
    )
    .expect("response")
}
#[test]
fn complete_wire_and_independent_query_record_preserve_cause_charge_nested_digest_and_history() {
    let request = request(9);
    let response = response();
    assert_eq!(
        decode_agent_context_query(&encode_agent_context_query(&request).expect("encode"))
            .expect("decode"),
        request
    );
    assert_eq!(
        decode_agent_context_response(&encode_agent_context_response(&response).expect("encode"))
            .expect("decode"),
        response
    );
    let record =
        ContextQueryArchive::new(ContextQueryOutcome::Response(Box::new(response.clone())));
    let bytes = record.encode().expect("record");
    let (reopened, digest) = ContextQueryArchive::decode_with_digest(&bytes).expect("reopen");
    assert_eq!(record, reopened);
    assert_eq!(digest, <[u8; 32]>::from(Sha256::digest(&bytes)));
    assert_eq!(reopened.outcome().request(), &request);
    assert_eq!(
        response.archive().freshness(),
        ContextArchiveFreshness::Historical
    );
    let nested = response.archive().encode().expect("nested");
    assert_eq!(
        ContextArchive::decode_with_digest(&nested)
            .expect("nested decode")
            .0
            .recorded_packet(),
        &packet()
    );
    assert_eq!(
        ContextQueryArchive::read_from(&mut Cursor::new(bytes)).expect("read"),
        record
    );
}
#[test]
fn request_unknown_duplicate_noncanonical_version_and_zero_cause_are_refused() {
    let bytes = encode_agent_context_query(&request(9)).expect("request");
    for suffix in [&[0xf8, 0x07, 1][..], &[0x08, 1][..]] {
        let mut changed = bytes.clone();
        changed.extend_from_slice(suffix);
        assert!(decode_agent_context_query(&changed).is_err());
    }
    let mut dto = dto::ContextQueryRequest::decode(bytes.as_slice()).expect("dto");
    dto.version = 2;
    assert!(matches!(
        decode_agent_context_query(&dto.encode_to_vec()),
        Err(AgentContextWireError::Version)
    ));
    dto.version = 1;
    dto.context_id = vec![0; 16];
    assert!(decode_agent_context_query(&dto.encode_to_vec()).is_err());
    let mut nonminimal = bytes;
    nonminimal.splice(1..2, [0x81, 0]);
    assert!(decode_agent_context_query(&nonminimal).is_err());
}
#[test]
fn forged_full_task_cause_charge_time_or_unknown_nested_fields_cannot_decode_success() {
    let bytes = encode_agent_context_response(&response()).expect("response");
    for mutation in 0..7 {
        let mut dto = dto::ContextQueryResponse::decode(bytes.as_slice()).expect("dto");
        match mutation {
            0 => dto.query_ordinal = 0,
            1 => dto.query_ordinal = 2,
            2 => dto.wall_elapsed_nanos = 100_000_000,
            3 => dto.request.as_mut().expect("request").context_id = vec![7; 16],
            4 => dto
                .request
                .as_mut()
                .expect("request")
                .original_task_declaration
                .extend_from_slice(&[0xf8, 7, 1]),
            5 => dto.context_archive[48] ^= 1,
            _ => dto.version = 2,
        }
        assert!(decode_agent_context_response(&dto.encode_to_vec()).is_err());
    }
    let mut unknown = bytes.clone();
    unknown.extend_from_slice(&[0xf8, 7, 1]);
    assert!(decode_agent_context_response(&unknown).is_err());
    let mut duplicate = bytes;
    duplicate.extend_from_slice(&[0x18, 1]);
    assert!(decode_agent_context_response(&duplicate).is_err());
    assert!(
        AgentContextQueryResponse::new(
            request(8),
            1,
            Duration::ZERO,
            ContextArchive::new(packet())
        )
        .is_err()
    );
}
#[test]
fn all_refusals_preserve_optional_charge_wait_and_original_expired_request() {
    for code in [
        Code::Binding,
        Code::Expired,
        Code::Closed,
        Code::Exhausted,
        Code::ProfileChanged,
        Code::Capacity,
        Code::Invalid,
    ] {
        for charge in [None, Some(1)] {
            let r = AgentContextQueryRejected::new(
                request(9),
                at(2_000_000_000),
                code,
                charge,
                charge.map(|_| Duration::from_secs(2)),
            )
            .expect("past deadline refusal");
            let bytes = encode_agent_context_rejected(&r).expect("encode");
            assert_eq!(decode_agent_context_rejected(&bytes).expect("decode"), r);
            let archive = ContextQueryArchive::new(ContextQueryOutcome::Rejected(Box::new(r)));
            assert_eq!(
                ContextQueryArchive::decode_with_digest(&archive.encode().expect("archive"))
                    .expect("reopen")
                    .0,
                archive
            );
        }
    }
    assert!(
        AgentContextQueryRejected::new(
            request(9),
            at(2),
            Code::Expired,
            None,
            Some(Duration::ZERO)
        )
        .is_err()
    );
    assert!(AgentContextQueryRejected::new(request(9), at(0), Code::Binding, None, None).is_err());
    assert!(
        AgentContextQueryRejected::new(request(9), at(2), Code::Invalid, Some(0), None).is_err()
    );
    let r = AgentContextQueryRejected::new(request(9), at(2), Code::Invalid, None, None)
        .expect("refusal");
    let mut dto = dto::ContextQueryRejected::decode(
        encode_agent_context_rejected(&r).expect("bytes").as_slice(),
    )
    .expect("dto");
    dto.code = 999;
    assert!(decode_agent_context_rejected(&dto.encode_to_vec()).is_err());
}
#[test]
fn original_request_clock_window_and_response_wait_are_not_renewed_by_decode() {
    assert!(
        AgentContextQueryRequest::new(ContextId::new(9).expect("id"), task(), at(1_000_000_000))
            .is_err()
    );
    assert!(
        AgentContextQueryRequest::new(
            ContextId::new(9).expect("id"),
            task(),
            Timestamp::from_nanos(ClockDomain::simulation(2).expect("foreign"), 1)
        )
        .is_err()
    );
    let later = AgentContextQueryRequest::new(ContextId::new(9).expect("id"), task(), at(3))
        .expect("future claim");
    assert!(
        AgentContextQueryResponse::new(later, 1, Duration::ZERO, ContextArchive::new(packet()))
            .is_err()
    );
    assert!(
        AgentContextQueryResponse::new(
            request(9),
            1,
            Duration::from_millis(100),
            ContextArchive::new(packet())
        )
        .is_err()
    );
}
#[test]
fn query_record_rejects_version_kind_checksum_truncation_trailing_and_complete_capacity() {
    let record = ContextQueryArchive::new(ContextQueryOutcome::Response(Box::new(response())));
    let bytes = record.encode().expect("archive");
    for index in [0, 8, 12, 13, 17, 49] {
        let mut changed = bytes.clone();
        changed[index] ^= 1;
        assert!(ContextQueryArchive::decode_with_digest(&changed).is_err());
    }
    let mut extra = bytes.clone();
    extra.push(0);
    assert!(ContextQueryArchive::decode_with_digest(&extra).is_err());
    for length in [0, 48, bytes.len() - 1] {
        assert!(ContextQueryArchive::decode_with_digest(&bytes[..length]).is_err());
    }
    let oversized = vec![0; MAX_CONTEXT_QUERY_ARCHIVE_BYTES + 1];
    assert!(matches!(
        ContextQueryArchive::read_from(&mut Cursor::new(oversized)),
        Err(ContextQueryArchiveError::Capacity)
    ));
    let oversized = vec![0; MAX_AGENT_CONTEXT_QUERY_BYTES + 1];
    assert!(matches!(
        decode_agent_context_response(&oversized),
        Err(AgentContextWireError::Capacity)
    ));
}

#[test]
fn query_record_read_write_and_flush_faults_never_become_success_or_healthy_empty() {
    use std::io::{self, Read, Write};
    struct Failing {
        flush_only: bool,
    }
    impl Read for Failing {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("controlled read failure"))
        }
    }
    impl Write for Failing {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.flush_only {
                Ok(bytes.len())
            } else {
                Err(io::Error::other("controlled write failure"))
            }
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("controlled flush failure"))
        }
    }
    let record = ContextQueryArchive::new(ContextQueryOutcome::Response(Box::new(response())));
    assert!(matches!(
        ContextQueryArchive::read_from(&mut Failing { flush_only: false }),
        Err(ContextQueryArchiveError::Io(_))
    ));
    for flush_only in [false, true] {
        assert!(matches!(
            record.write_to(&mut Failing { flush_only }),
            Err(ContextQueryArchiveError::Io(_))
        ));
    }
    let mut bytes = Vec::new();
    record.write_to(&mut bytes).expect("full write and flush");
    assert_eq!(record.encode().expect("encode"), bytes);
}
