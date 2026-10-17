//! Original CP59 failed learning cue; task B and civil retention are labelled fixtures.
use kinetra_agent::{AgentMemoryEpisodeReader, MemoryEpisodeBinding};
use kinetra_core::*;
use kinetra_protocol::{EpisodeArchive, MemoryArchive};
use kinetra_runtime::{MemoryIndex, MotionVerificationConfig, MotionVerifier};
const BYTES: &[u8] = include_bytes!("memory_stopped_episode.pb");
const SESSION: u128 = 0x18de_b54e_b237_7ac8_f66a;
const TASK: u128 = 0xb54e_b237_7ac8_f66a;
const DEVICE: u128 = 0x0438_ad25_cf21_320e_86ad_02c0;
const EPISODE: u128 = DEVICE + 101;
const EXECUTION: u128 = DEVICE + 2;
const LAST: u64 = 8_505_413_665;
const DIGEST: [u8; 32] = [
    110, 182, 44, 194, 166, 149, 234, 64, 167, 229, 54, 225, 204, 251, 155, 128, 31, 7, 150, 190,
    250, 113, 112, 76, 121, 200, 80, 211, 84, 116, 89, 19,
];
fn at(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::simulation(SESSION).expect("original clock"),
        nanos,
    )
}
fn wall(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::realtime(1).expect("retention fixture"), nanos)
}
fn scope() -> MemoryScope {
    MemoryScope::new(
        PrincipalId::from_u128(3),
        RobotId::new(77).expect("commissioned logical robot fixture"),
    )
    .expect("scope")
}
fn task() -> TaskIdentity {
    TaskIdentity::new(
        TaskId::from_u128(TASK),
        SessionId::from_u128(SESSION),
        scope().principal(),
        at(0),
        at(180_000_000_000),
    )
    .expect("original task JSON")
}
fn conditions(body: u64) -> MemoryConditions {
    MemoryConditions::new(
        StateVersion::new(body),
        SkillRevision::new(1).expect("original candidate revision"),
    )
    .expect("body")
}
fn source(digest: [u8; 32]) -> MemorySourceReference {
    MemorySourceReference::new(
        scope(),
        task(),
        MemorySourceKind::Episode {
            episode: EpisodeId::from_u128(EPISODE),
            execution: ExecutionId::from_u128(EXECUTION),
        },
        digest,
        StateVersion::new(3),
        at(LAST),
    )
    .expect("independent original association")
}
fn reader(reference: &MemorySourceReference) -> AgentMemoryEpisodeReader {
    AgentMemoryEpisodeReader::new(
        MemoryEpisodeBinding::new(
            *reference,
            RuntimeId::new(TASK).expect("original runtime"),
            RuntimeGenerationId::new(SESSION).expect("original generation"),
            conditions(1),
            DeviceId::from_u128(DEVICE),
            MotionVerifier::new(
                MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01)
                    .expect("independent stop profile"),
            ),
        )
        .expect("binding"),
    )
}
fn projection() -> kinetra_agent::MemoryEpisodeProjection {
    reader(&source(DIGEST))
        .decode_stopped_motion::<4096, 1>(BYTES)
        .expect("actual original stationary failure")
}
fn record() -> MemoryRecord {
    projection()
        .record(
            MemoryId::new(19).expect("id"),
            MemoryRevision::FIRST,
            at(LAST),
            MemoryRetention::new(wall(0), wall(100)).expect("finite retention fixture"),
        )
        .expect("historical record")
}
#[test]
fn original_failed_learning_cue_requires_explicit_stopped_profile_and_preserves_legacy_unknown() {
    let old = reader(&source(DIGEST))
        .decode::<4096, 1>(BYTES)
        .expect("ordinary replay");
    assert_eq!(old.evidence(), MemoryEvidence::UnknownRecording);
    let actual = projection();
    assert_eq!(actual.evidence(), MemoryEvidence::VerifiedFailure);
    assert!(actual.body().contains("DeadlineExceeded"));
    assert!(actual.body().contains("actual stationary device"));
    assert!(
        actual
            .body()
            .contains("not current state or task completion")
    );
    assert_eq!(actual.source().recorded_at(), at(LAST));
    assert_eq!(actual.source().task(), task());
    let record = record();
    assert_eq!(
        record.tags().iter().map(AsRef::as_ref).collect::<Vec<_>>(),
        ["episode", "stopped-motion-v1"]
    );
    assert_eq!(
        actual.inspect(&actual.source(), &record),
        MemorySourceStatus::Verified
    );
    assert_eq!(
        old.inspect(&old.source(), &record),
        MemorySourceStatus::Corrupt
    );
    assert!(actual.world_selection(&actual.source(), &record).is_none());
    println!(
        "stopped_experience_source original_saved_learning_episode=true explicit_profile=true legacy_unknown_unchanged=true actual_stop_recomputed=true failure_not_success=true original_scope_time=true authority=false provider=none"
    );
}
#[test]
fn cold_memory_task_b_retrieves_history_with_original_conditions_and_delete_without_source_rewrite()
{
    let original = record();
    let mut index = MemoryIndex::new(scope());
    index.insert(original.clone()).expect("bounded insertion");
    let bytes = MemoryArchive::new(index.snapshot().expect("complete snapshot"))
        .encode()
        .expect("encode");
    let reopened = MemoryArchive::decode(&bytes).expect("cold decode");
    let mut index = MemoryIndex::from_snapshot(reopened.snapshot());
    let other = TaskIdentity::new(
        TaskId::from_u128(999),
        SessionId::from_u128(888),
        scope().principal(),
        Timestamp::from_nanos(ClockDomain::simulation(888).expect("task B clock"), 0),
        Timestamp::from_nanos(ClockDomain::simulation(888).expect("task B clock"), 100),
    )
    .expect("separate task");
    let query = MemoryQuery::new(
        scope(),
        other,
        "stopped-motion-v1",
        Some(conditions(1)),
        Some(wall(1)),
    )
    .expect("query");
    let fresh = projection();
    let result = index
        .query(&query, &fresh)
        .expect("current captured source");
    assert_eq!(result.hits(), &[&original]);
    assert_eq!(result.hits()[0].sources()[0].task(), task());
    assert_ne!(result.hits()[0].sources()[0].task(), other);
    let incompatible = MemoryQuery::new(
        scope(),
        other,
        "stopped-motion-v1",
        Some(conditions(2)),
        Some(wall(1)),
    )
    .expect("different current body");
    assert!(
        index
            .query(&incompatible, &fresh)
            .expect("not applicable")
            .hits()
            .is_empty()
    );
    assert!(
        index
            .remove(
                original.id(),
                MemoryRevision::new(2).expect("wrong expected"),
                wall(2)
            )
            .is_err()
    );
    index
        .remove(original.id(), MemoryRevision::FIRST, wall(2))
        .expect("explicit delete");
    let deleted = MemoryArchive::new(index.snapshot().expect("deleted snapshot"))
        .encode()
        .expect("deleted bytes");
    index = MemoryIndex::from_snapshot(
        MemoryArchive::decode(&deleted)
            .expect("cold deleted snapshot")
            .snapshot(),
    );
    retain(&bytes, &deleted, fresh.body());
    assert!(
        index
            .query(&query, &fresh)
            .expect("after delete")
            .hits()
            .is_empty()
    );
    assert!(index.insert(original).is_err());
    assert_eq!(
        EpisodeArchive::<4096, 1>::decode_with_digest(BYTES)
            .expect("original retained")
            .1,
        DIGEST
    );
    println!(
        "stopped_experience_query cold_memory=true task_b=true foreign_clock_history_retained=true body_mismatch=excluded delete=true no_resurrection=true original_episode_unchanged=true current_state=false provider=none"
    );
}
fn mutated(mut edit: impl FnMut(&ExecutionEvent) -> ExecutionEvent) -> Vec<u8> {
    let original = EpisodeArchive::<4096, 1>::decode(BYTES).expect("original");
    let events = original.events().iter().map(&mut edit).collect::<Vec<_>>();
    EpisodeArchive::<4096, 1>::new(
        original.runtime_id(),
        original.generation(),
        events.clone(),
        events.len() as u64,
        None,
    )
    .expect("resealed fixture archive")
    .encode()
    .expect("encoded")
}
fn replace(event: &ExecutionEvent, payload: &ExecutionEventPayload) -> ExecutionEvent {
    ExecutionEvent::new(
        event.event_id(),
        event.episode_id(),
        event.execution_id(),
        event.sequence(),
        event.recorded_at(),
        *payload,
    )
    .expect("resealed event")
}
#[test]
fn independently_resealed_moving_or_foreign_observations_cannot_assert_verified_stopping() {
    for foreign in [false, true] {
        let changed = mutated(|event| {
            let ExecutionEventPayload::Observed { observation } = event.payload() else {
                return *event;
            };
            let velocity = if foreign {
                observation.velocity()
            } else {
                PlanarVelocity::new(observation.velocity().frame(), 0.001, 0.0, 0.0)
                    .expect("moving source")
            };
            let device = if foreign {
                DeviceId::from_u128(900)
            } else {
                observation.device_id()
            };
            replace(
                event,
                &ExecutionEventPayload::Observed {
                    observation: MotionObservation::new(
                        device,
                        observation.observed_at(),
                        observation.pose(),
                        velocity,
                    ),
                },
            )
        });
        let digest = EpisodeArchive::<4096, 1>::decode_with_digest(&changed)
            .expect("valid resealed bytes")
            .1;
        assert!(
            reader(&source(digest))
                .decode_stopped_motion::<4096, 1>(&changed)
                .is_err()
        );
    }
    println!(
        "stopped_experience_fault resealed_valid_bytes=true moving_observation=refused foreign_device=refused no_success_synthesis=true provider=none"
    );
}
#[test]
fn resealed_unverified_fallback_and_missing_prefix_are_not_verified_failure_memories() {
    let changed = mutated(|event| {
        if let ExecutionEventPayload::FallbackVerified {
            action_id,
            verified_at,
            ..
        } = event.payload()
        {
            replace(
                event,
                &ExecutionEventPayload::FallbackVerified {
                    action_id,
                    conclusion: VerificationConclusion::OutcomeMismatch,
                    verified_at,
                },
            )
        } else {
            *event
        }
    });
    let digest = EpisodeArchive::<4096, 1>::decode_with_digest(&changed)
        .expect("resealed")
        .1;
    assert!(
        reader(&source(digest))
            .decode_stopped_motion::<4096, 1>(&changed)
            .is_err()
    );
    assert!(
        reader(&source(DIGEST))
            .decode_stopped_motion::<4096, 1>(&BYTES[..BYTES.len() - 1])
            .is_err()
    );
    let archive = EpisodeArchive::<4096, 1>::decode(BYTES).expect("original");
    assert!(
        kinetra_agent::MemoryEpisodeProjection::from_stopped_motion_events(
            MemoryEpisodeBinding::new(
                source(DIGEST),
                archive.runtime_id(),
                archive.generation(),
                conditions(1),
                DeviceId::from_u128(DEVICE),
                MotionVerifier::new(
                    MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01).expect("profile")
                )
            )
            .expect("independent binding"),
            &archive.events()[..archive.events().len() - 1]
        )
        .is_err()
    );
}
#[test]
fn forged_success_summary_or_legacy_tags_cannot_replace_verified_stopped_facts() {
    let expected = record();
    let facts = projection();
    for (evidence, tags) in [
        (
            MemoryEvidence::VerifiedSuccess,
            &["episode", "stopped-motion-v1"][..],
        ),
        (MemoryEvidence::VerifiedFailure, &["episode"][..]),
    ] {
        let forged = MemoryRecord::new(
            expected.id(),
            expected.revision(),
            expected.scope(),
            expected.kind(),
            expected.created_at(),
            expected.retention(),
            evidence,
            expected.conditions(),
            expected.body(),
            tags,
            expected.sources(),
        )
        .expect("bounded but untrusted record");
        assert_eq!(
            facts.inspect(&facts.source(), &forged),
            MemorySourceStatus::Corrupt
        );
    }
}

fn retain(initial: &[u8], deleted: &[u8], body: &str) {
    use std::{
        fs,
        io::Write,
        os::unix::fs::{OpenOptionsExt, PermissionsExt},
        path::PathBuf,
    };
    let Some(directory) = std::env::var_os("KINETRA_STOPPED_EXPERIENCE_EVIDENCE") else {
        return;
    };
    let directory = PathBuf::from(directory);
    fs::create_dir(&directory).expect("new evidence");
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).expect("private directory");
    let metadata = MemoryRecord::new(
        MemoryId::new(20).expect("association id"),
        MemoryRevision::FIRST,
        scope(),
        MemoryKind::Experience,
        at(LAST),
        MemoryRetention::new(wall(0), wall(100)).expect("retention"),
        MemoryEvidence::UnknownRecording,
        Some(conditions(1)),
        "Independent stopped motion source association; no physical facts asserted.",
        &["stopped-source-binding-v1"],
        &[source(DIGEST)],
    )
    .expect("independent association only");
    let binding = MemoryArchive::new(
        MemorySnapshot::new(scope(), MemoryRevision::FIRST, &[metadata], &[])
            .expect("one original binding"),
    )
    .encode()
    .expect("binding bytes");
    for (name, data) in [
        ("original-episode.pb", BYTES),
        ("independent-binding.pb", binding.as_slice()),
        ("initial-memory.pb", initial),
        ("deleted-memory.pb", deleted),
        ("projection.txt", body.as_bytes()),
    ] {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(directory.join(name))
            .expect("exclusive evidence");
        file.write_all(data).expect("complete evidence");
        file.sync_all().expect("durable evidence");
    }
}
