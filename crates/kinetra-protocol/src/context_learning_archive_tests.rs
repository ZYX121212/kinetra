use super::*;
use kinetra_core::{
    ClockDomain, ContextId, ContextRecordReference, ContextTaskUsage, ContextTemporalStatus,
    CorrelationId, DanceTaskDeclaration, DeviceId, FrameId, LearningContextInput,
    LearningContextMemory, LearningContextPhase, LearningContextSource, LearningContextSourceKind,
    MAX_LEARNING_CONTEXT_SOURCES, MotionObservation, PlanarPose, PlanarVelocity, PrincipalId,
    SessionId, SkillRevision, StateSnapshot, StateSourceId, StateVersion, TaskId, TaskIdentity,
    TaskLimits,
};
use serde_json::Value;
use std::{io, time::Duration};
fn at(nanos: u64) -> kinetra_core::Timestamp {
    kinetra_core::Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), nanos)
}
fn fixture() -> LearningContextArchive {
    use LearningContextSourceKind as K;
    let task = TaskIdentity::new(
        TaskId::from_u128(1),
        SessionId::from_u128(2),
        PrincipalId::from_u128(3),
        at(0),
        at(180_000_000_000),
    )
    .expect("task");
    let original = DanceTaskDeclaration::new(
        task,
        TaskLimits::new(32, 2, 24, 48)
            .expect("limits")
            .with_learning(3, 4, 3)
            .expect("learning"),
        Duration::from_secs(8),
        3,
    )
    .expect("original");
    let kinds = [
        (K::TaskOrigin, None),
        (K::Reference, None),
        (K::Candidate, Some(1)),
        (K::TrialPassed, Some(1)),
        (K::MemoryReply, None),
    ];
    let sources = kinds
        .into_iter()
        .enumerate()
        .map(|(i, (kind, rev))| {
            LearningContextSource::new(
                kind,
                task,
                ContextRecordReference::new(
                    CorrelationId::new(100 + u128::try_from(i).expect("bounded")).expect("cause"),
                    1,
                    [1; 32],
                )
                .expect("record"),
                at(0),
                100,
                rev.map(|r| SkillRevision::new(r).expect("revision")),
            )
            .expect("source")
        })
        .collect::<Vec<_>>();
    let map = FrameId::from_u128(4);
    let body = FrameId::from_u128(5);
    let device = DeviceId::from_u128(6);
    let observed = MotionObservation::new(
        device,
        at(100),
        PlanarPose::new(map, 0.1, 0.2, 0.3).expect("pose"),
        PlanarVelocity::stationary(body),
    );
    LearningContextArchive::new(
        LearningContextPacket::new(LearningContextInput {
            id: ContextId::new(1).expect("context"),
            original,
            phase: LearningContextPhase::Execute,
            usage: ContextTaskUsage {
                motions: 3,
                recoveries: 0,
                model_calls: 5,
                queries: 2,
                memory_queries: 1,
                searches: 1,
                candidates: 1,
                trials: 1,
            },
            device,
            map_frame: map,
            body_frame: body,
            observation: StateSnapshot::with_ttl(
                observed,
                StateVersion::new(1),
                StateSourceId::from_u128(7),
                at(100),
                Duration::from_nanos(100),
            )
            .expect("snapshot"),
            assembled_at: at(150),
            current_candidate: SkillRevision::new(1).ok(),
            memory: LearningContextMemory::PreparedHistory,
            sources: &sources,
        })
        .expect("packet"),
    )
}
fn rewritten(bytes: &[u8], change: impl FnOnce(&mut Value)) -> Vec<u8> {
    let mut value: Value = serde_json::from_slice(&bytes[48..]).expect("body");
    change(&mut value);
    value.sort_all_objects();
    rebody(bytes, &serde_json::to_vec(&value).expect("canonical"))
}
fn rebody(bytes: &[u8], body: &[u8]) -> Vec<u8> {
    let mut out = bytes[..16].to_vec();
    out[12..16].copy_from_slice(&u32::try_from(body.len()).expect("bounded").to_le_bytes());
    let mut hash = Sha256::new();
    hash.update(&out);
    hash.update(body);
    out.extend_from_slice(&hash.finalize());
    out.extend_from_slice(body);
    out
}
#[test]
fn learning_context_archive_roundtrip_preserves_original_goal_lineage_budget_and_source_roles() {
    let record = fixture();
    let bytes = record.encode().expect("encode");
    let (decoded, digest) =
        LearningContextArchive::decode_with_digest(&bytes).expect("historical reopen");
    assert_eq!(record, decoded);
    assert_eq!(digest, <Sha256 as Digest>::digest(&bytes).as_slice());
    assert_eq!(
        decoded.packet().original().duration(),
        Duration::from_secs(8)
    );
    assert_eq!(decoded.packet().usage().model_calls, 5);
    assert_eq!(decoded.packet().temporal(), ContextTemporalStatus::Current);
    assert_eq!(decoded.freshness(), ContextArchiveFreshness::Historical);
    assert_eq!(decoded.packet().observation().valid_until(), at(200));
    assert_eq!(decoded.packet().sources().len(), 5);
    assert_eq!(decoded.encode().expect("canonical roundtrip"), bytes);
    if let Some(path) = std::env::var_os("KINETRA_LEARNING_CONTEXT_ARCHIVE_EVIDENCE") {
        #[cfg(unix)]
        use std::os::unix::fs::PermissionsExt;
        let path = std::path::PathBuf::from(path);
        std::fs::create_dir(&path).expect("new fixture evidence");
        #[cfg(unix)]
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).expect("private");
        std::fs::write(path.join("context.pb"), &bytes).expect("exact original bytes");
        let descriptor = serde_json::json!({"task":format!("{:032x}",1),"session":format!("{:032x}",2),"clock_kind":"simulation","clock":format!("{:032x}",1),"sha256":digest,"sources_are_synthetic_assertions":true,"actual_worker_capture":false,"real_provider":false,"physical_execution":false});
        std::fs::write(
            path.join("descriptor.json"),
            serde_json::to_vec(&descriptor).expect("descriptor"),
        )
        .expect("fixture binding");
        #[cfg(unix)]
        for file in ["context.pb", "descriptor.json"] {
            std::fs::set_permissions(path.join(file), std::fs::Permissions::from_mode(0o600))
                .expect("private file");
        }
    }
    assert!(crate::ContextArchive::decode_with_digest(&bytes).is_err());
    let mut written = Vec::new();
    record.write_to(&mut written).expect("stream");
    assert_eq!(
        LearningContextArchive::read_from(&mut written.as_slice()).expect("bounded read"),
        record
    );
    println!(
        "learning_context_archive original_dance=true no_fake_navigation=true original_limits_lineage_sources=true canonical_roundtrip=true always_historical=true no_execution=true provider=none"
    );
}
#[test]
fn learning_context_archive_rejects_checksum_version_truncation_and_overflow() {
    let bytes = fixture().encode().expect("archive");
    let mut wrong = bytes.clone();
    wrong[8..12].copy_from_slice(&2_u32.to_le_bytes());
    assert!(matches!(
        LearningContextArchive::decode_with_digest(&wrong),
        Err(Error::Version)
    ));
    let mut wrong = bytes.clone();
    wrong[16] ^= 1;
    assert!(matches!(
        LearningContextArchive::decode_with_digest(&wrong),
        Err(Error::Checksum)
    ));
    for length in [0, 7, 47, bytes.len() - 1] {
        assert!(LearningContextArchive::decode_with_digest(&bytes[..length]).is_err());
    }
    assert!(matches!(
        LearningContextArchive::decode_with_digest(&vec![0; MAX_CONTEXT_ARCHIVE_BYTES + 1]),
        Err(Error::Capacity)
    ));
    assert!(matches!(
        LearningContextArchive::read_from(&mut io::repeat(1)),
        Err(Error::Capacity)
    ));
}
#[test]
fn learning_context_archive_resealed_false_scope_budget_phase_and_assessments_are_refused() {
    let bytes = fixture().encode().expect("archive");
    let faults: [fn(&mut Value); 8] = [
        |v| v["usage"][3] = Value::from(49),
        |v| v["original"]["identity"]["id"][15] = Value::from(99),
        |v| v["sources"][3]["kind"] = Value::from(4),
        |v| v["sources"][3]["revision"] = Value::from(2),
        |v| v["phase"] = Value::from(5),
        |v| v["temporal"] = Value::from(1),
        |v| v["sources"][0]["bytes"] = Value::from(0),
        |v| v["device"][15] = Value::from(99),
    ];
    for fault in faults {
        assert!(LearningContextArchive::decode_with_digest(&rewritten(&bytes, fault)).is_err());
    }
    println!(
        "learning_context_archive_fault resealed_metadata=8 scope_budget_revision_phase_checked=true no_failure_promotion=true no_restored_freshness=true provider=none"
    );
}
#[test]
fn learning_context_archive_denies_unknown_duplicate_noncanonical_and_excess_arrays() {
    let bytes = fixture().encode().expect("archive");
    assert!(
        LearningContextArchive::decode_with_digest(&rewritten(
            &bytes,
            |v| v["execution_authority"] = Value::Bool(true)
        ))
        .is_err()
    );
    let duplicate = String::from_utf8(bytes[48..].to_vec())
        .expect("JSON")
        .replacen('{', "{\"phase\":3,", 1);
    assert!(
        LearningContextArchive::decode_with_digest(&rebody(&bytes, duplicate.as_bytes())).is_err()
    );
    let mut noncanonical = bytes[48..].to_vec();
    noncanonical.push(b' ');
    assert!(matches!(
        LearningContextArchive::decode_with_digest(&rebody(&bytes, &noncanonical)),
        Err(Error::Noncanonical)
    ));
    assert!(
        LearningContextArchive::decode_with_digest(&rewritten(&bytes, |v| v["sources"] =
            Value::Array(vec![
                v["sources"][0].clone();
                MAX_LEARNING_CONTEXT_SOURCES + 1
            ])))
        .is_err()
    );
    assert!(
        LearningContextArchive::decode_with_digest(&rewritten(
            &bytes,
            |v| v["observation"]["value"] = Value::Array(vec![Value::from(0); 513])
        ))
        .is_err()
    );
}
struct Broken;
impl Write for Broken {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("injected write failure"))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
#[test]
fn learning_context_archive_io_failure_never_constructs_a_successful_record() {
    assert!(matches!(fixture().write_to(&mut Broken), Err(Error::Io(_))));
}

#[test]
fn historical_body_reopen_requires_whole_original_digest_and_preserves_bytes() {
    let record = fixture();
    let bytes = record.encode().expect("encode");
    let (_, digest) = LearningContextArchive::decode_with_digest(&bytes).expect("original");
    let reopened =
        LearningContextArchive::decode_body_with_digest(&bytes[48..], digest).expect("exact body");
    assert_eq!(reopened, record);
    assert_eq!(reopened.encode().expect("encode"), bytes);
    assert_eq!(reopened.freshness(), ContextArchiveFreshness::Historical);
    assert!(matches!(
        LearningContextArchive::decode_body_with_digest(&bytes[48..], [0; 32]),
        Err(Error::Checksum)
    ));
    let changed = rewritten(&bytes, |v| v["usage"][5] = serde_json::json!(2));
    assert!(matches!(
        LearningContextArchive::decode_body_with_digest(&changed[48..], digest),
        Err(Error::Checksum)
    ));
}
#[test]
fn historical_body_reopen_rejects_noncanonical_and_oversized_material() {
    let bytes = fixture().encode().expect("encode");
    let mut body = bytes[48..].to_vec();
    body.push(b' ');
    let changed = rebody(&bytes, &body);
    let digest = Sha256::digest(&changed).into();
    assert!(LearningContextArchive::decode_body_with_digest(&body, digest).is_err());
    let invalid = rewritten(&bytes, |v| v["usage"][5] = serde_json::json!(4));
    assert!(
        LearningContextArchive::decode_body_with_digest(
            &invalid[48..],
            Sha256::digest(&invalid).into()
        )
        .is_err()
    );
    let oversized = vec![0; MAX_CONTEXT_ARCHIVE_BYTES - 47];
    assert!(matches!(
        LearningContextArchive::decode_body_with_digest(&oversized, [0; 32]),
        Err(Error::Capacity)
    ));
}
