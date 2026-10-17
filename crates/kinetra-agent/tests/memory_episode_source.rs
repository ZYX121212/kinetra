//! Original saved learning Episode plus labelled synthetic rejection/failure fixtures.
use kinetra_agent::{AgentMemoryEpisodeError, AgentMemoryEpisodeReader, MemoryEpisodeBinding};
use kinetra_core::*;
use kinetra_protocol::EpisodeArchive;
use kinetra_runtime::{MemoryEpisodeError, MemoryIndex, MotionVerificationConfig, MotionVerifier};

const BYTES: &[u8] = include_bytes!("memory_episode_source.pb");
const SESSION: u128 = 0x18db_af1c_0d00_daa8_68cc;
const TASK: u128 = 0xaf1c_0d00_daa8_68cc;
const EPISODE: u128 = 0x0413_bc01_1d84_4d66_50e2_5da6;
const EXECUTION: u128 = 0x0413_bc01_1d84_4d66_50e2_5d43;
const LAST: u64 = 29_636_720_289;
const DIGEST: [u8; 32] = [
    0x3f, 0x09, 0x13, 0x08, 0x4a, 0xa9, 0xe2, 0xa2, 0xcc, 0x60, 0x68, 0xb3, 0x73, 0x7f, 0x95, 0xe6,
    0x5c, 0x67, 0xe5, 0x77, 0x67, 0xec, 0x86, 0x5f, 0x73, 0x06, 0xec, 0xdd, 0x5f, 0x0e, 0x29, 0x8a,
];
fn at(n: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::simulation(SESSION)
            .expect("original clock equals independently recorded session nonce"),
        n,
    )
}
fn wall(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::realtime(1).expect("retention fixture"), n)
}
fn scope() -> MemoryScope {
    MemoryScope::new(
        PrincipalId::from_u128(3),
        RobotId::new(1).expect("operator logical robot"),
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
    .expect("independent original-task.json and owner clock contract")
}
fn conditions(revision: u64) -> MemoryConditions {
    MemoryConditions::new(
        StateVersion::new(1),
        SkillRevision::new(revision).expect("candidate revision"),
    )
    .expect("reviewed original simulation body")
}
fn source(digest: [u8; 32], time: Timestamp) -> MemorySourceReference {
    MemorySourceReference::new(
        scope(),
        task(),
        MemorySourceKind::Episode {
            episode: EpisodeId::from_u128(EPISODE),
            execution: ExecutionId::from_u128(EXECUTION),
        },
        digest,
        StateVersion::new(2),
        time,
    )
    .expect("original recorded reference")
}
fn binding(source: &MemorySourceReference) -> MemoryEpisodeBinding {
    MemoryEpisodeBinding::new(
        *source,
        RuntimeId::new(TASK).expect("original runtime mapping"),
        RuntimeGenerationId::new(SESSION).expect("original generation mapping"),
        conditions(3),
        DeviceId::from_u128(SESSION),
        verifier(),
    )
    .expect("independent association")
}
fn projection() -> kinetra_agent::MemoryEpisodeProjection {
    AgentMemoryEpisodeReader::new(binding(&source(DIGEST, at(LAST))))
        .decode::<4096, 1>(BYTES)
        .expect("actual saved original Episode causal replay")
}
fn record() -> MemoryRecord {
    projection()
        .record(
            MemoryId::new(1).expect("id"),
            MemoryRevision::FIRST,
            at(LAST),
            MemoryRetention::new(wall(0), wall(100)).expect("retention"),
        )
        .expect("canonical record")
}

#[test]
fn original_saved_episode_projects_verified_historical_facts_and_task_b_can_retrieve_them() {
    let projection = projection();
    let original_archive = EpisodeArchive::<4096, 1>::decode(BYTES).expect("original V2 archive");
    assert_eq!(original_archive.schema_version(), 2);
    assert_eq!(
        original_archive
            .encode()
            .expect("preserve original V2 bytes"),
        BYTES
    );
    assert_eq!(projection.evidence(), MemoryEvidence::VerifiedSuccess);
    assert_eq!(projection.source().digest(), DIGEST);
    assert_eq!(projection.source().recorded_at(), at(LAST));
    assert_eq!(projection.source().task(), task());
    let record = record();
    assert_eq!(
        projection.inspect(&projection.source(), &record),
        MemorySourceStatus::Verified
    );
    assert!(
        projection
            .world_selection(&projection.source(), &record)
            .is_none()
    );
    let mut index = MemoryIndex::new(scope());
    index.insert(record).expect("bounded insertion");
    let current_task = TaskIdentity::new(
        TaskId::from_u128(999),
        SessionId::from_u128(888),
        scope().principal(),
        at(LAST + 1),
        at(LAST + 100),
    )
    .expect("different task/session");
    let query = MemoryQuery::new(
        scope(),
        current_task,
        "episode",
        Some(conditions(3)),
        Some(wall(1)),
    )
    .expect("query");
    let result = index
        .query(&query, &projection)
        .expect("actual source adapter query");
    assert_eq!(result.hits().len(), 1);
    assert_eq!(result.hits()[0].sources()[0].task(), task());
    assert!(
        result.hits()[0]
            .body()
            .contains("not current state or task completion")
    );
}

#[test]
fn arbitrary_body_tags_conditions_or_result_are_rejected_despite_matching_source_bytes() {
    let projection = projection();
    let original = record();
    for (body, tags, conditions, evidence) in [
        (
            "The cup is currently at the desk.",
            &["episode"][..],
            conditions(3),
            MemoryEvidence::VerifiedSuccess,
        ),
        (
            original.body(),
            &["cup"][..],
            conditions(3),
            MemoryEvidence::VerifiedSuccess,
        ),
        (
            original.body(),
            &["episode"][..],
            conditions(2),
            MemoryEvidence::VerifiedSuccess,
        ),
        (
            original.body(),
            &["episode"][..],
            conditions(3),
            MemoryEvidence::VerifiedFailure,
        ),
    ] {
        let forged = MemoryRecord::new(
            original.id(),
            original.revision(),
            scope(),
            MemoryKind::Experience,
            original.created_at(),
            original.retention(),
            evidence,
            Some(conditions),
            body,
            tags,
            original.sources(),
        )
        .expect("shape valid but false projection");
        assert_eq!(
            projection.inspect(&projection.source(), &forged),
            MemorySourceStatus::Corrupt
        );
    }
}

#[test]
fn original_digest_runtime_generation_version_timestamp_and_skill_cannot_be_substituted() {
    let original = source(DIGEST, at(LAST));
    let wrong_version = MemorySourceReference::new(
        scope(),
        task(),
        original.kind(),
        DIGEST,
        StateVersion::new(1),
        at(LAST),
    )
    .expect("other schema assertion");
    for changed in [
        source([1; 32], at(LAST)),
        source(DIGEST, at(LAST + 1)),
        wrong_version,
    ] {
        assert!(
            AgentMemoryEpisodeReader::new(binding(&changed))
                .decode::<4096, 1>(BYTES)
                .is_err()
        );
    }
    for changed in [
        MemoryEpisodeBinding::new(
            original,
            RuntimeId::new(TASK).expect("runtime"),
            RuntimeGenerationId::new(SESSION).expect("generation"),
            conditions(3),
            DeviceId::from_u128(99),
            verifier(),
        ),
        MemoryEpisodeBinding::new(
            original,
            RuntimeId::new(99).expect("runtime"),
            RuntimeGenerationId::new(SESSION).expect("generation"),
            conditions(3),
            DeviceId::from_u128(SESSION),
            verifier(),
        ),
        MemoryEpisodeBinding::new(
            original,
            RuntimeId::new(TASK).expect("runtime"),
            RuntimeGenerationId::new(99).expect("generation"),
            conditions(3),
            DeviceId::from_u128(SESSION),
            verifier(),
        ),
        MemoryEpisodeBinding::new(
            original,
            RuntimeId::new(TASK).expect("runtime"),
            RuntimeGenerationId::new(SESSION).expect("generation"),
            conditions(2),
            DeviceId::from_u128(SESSION),
            verifier(),
        ),
    ] {
        assert!(
            AgentMemoryEpisodeReader::new(changed.expect("shape valid independent binding"))
                .decode::<4096, 1>(BYTES)
                .is_err()
        );
    }
}

#[test]
fn principal_or_session_relabeling_fails_before_any_fact_is_projected() {
    for (principal, session) in [(30, SESSION), (3, 999)] {
        let scope = MemoryScope::new(
            PrincipalId::from_u128(principal),
            RobotId::new(1).expect("robot"),
        )
        .expect("scope");
        let task = TaskIdentity::new(
            TaskId::from_u128(TASK),
            SessionId::from_u128(session),
            scope.principal(),
            at(0),
            at(180_000_000_000),
        )
        .expect("foreign task");
        let source = MemorySourceReference::new(
            scope,
            task,
            source(DIGEST, at(LAST)).kind(),
            DIGEST,
            StateVersion::new(2),
            at(LAST),
        )
        .expect("foreign assertion");
        let reader = AgentMemoryEpisodeReader::new(binding(&source));
        assert!(matches!(
            reader.decode::<4096, 1>(BYTES),
            Err(AgentMemoryEpisodeError::Projection(
                MemoryEpisodeError::Binding
            ))
        ));
    }
}

#[test]
fn corruption_truncation_and_checksum_valid_missing_causal_event_are_refused() {
    let reader = AgentMemoryEpisodeReader::new(binding(&source(DIGEST, at(LAST))));
    let mut corrupt = BYTES.to_vec();
    corrupt[0] ^= 0xff;
    assert!(reader.decode::<4096, 1>(&corrupt).is_err());
    assert!(reader.decode::<4096, 1>(&BYTES[..BYTES.len() - 1]).is_err());
    let original = EpisodeArchive::<4096, 1>::decode(BYTES).expect("original");
    let events = original
        .events()
        .iter()
        .filter(|e| e.kind() != ExecutionEventKind::CapabilityEvaluated)
        .enumerate()
        .map(|(i, e)| {
            ExecutionEvent::new(
                e.event_id(),
                e.episode_id(),
                e.execution_id(),
                EventSequence::new(i as u64),
                e.recorded_at(),
                e.payload(),
            )
            .expect("renumbered shape")
        })
        .collect::<Vec<_>>();
    let altered = EpisodeArchive::<4096, 1>::new(
        original.runtime_id(),
        original.generation(),
        events.clone(),
        events.len() as u64,
        None,
    )
    .expect("closed envelope is not causal proof")
    .encode()
    .expect("checksum valid archive");
    let (_, digest) =
        EpisodeArchive::<4096, 1>::decode_with_digest(&altered).expect("valid checksum");
    assert!(matches!(
        AgentMemoryEpisodeReader::new(binding(&synthetic_source(digest, at(LAST))))
            .decode::<4096, 1>(&altered),
        Err(AgentMemoryEpisodeError::Projection(
            MemoryEpisodeError::Replay(_)
        ))
    ));
}

#[test]
fn synthetic_recorded_verification_failure_remains_unknown_physical_outcome() {
    let original = EpisodeArchive::<4096, 1>::decode(BYTES).expect("original");
    let mut events = original.events()[..original.events().len() - 1].to_vec();
    let ExecutionEventPayload::SkillInvoked { intent_id, .. } = events[0].payload() else {
        panic!("known original semantic event");
    };
    let time = at(LAST + 1);
    let payload = ExecutionEventPayload::Terminal {
        receipt: ExecutionTerminalReceipt::new(
            original.execution_id(),
            intent_id,
            ExecutionTermination::Failed {
                stage: ExecutionStage::Verification,
                reason: ExecutionFailureReason::VerificationInvalid,
                occurred_at: time,
            },
            time,
        )
        .expect("synthetic verification failure"),
    };
    events.push(
        ExecutionEvent::new(
            EventId::from_u128(10000),
            original.episode_id(),
            original.execution_id(),
            EventSequence::new(events.len() as u64),
            time,
            payload,
        )
        .expect("synthetic event"),
    );
    let bytes = EpisodeArchive::<4096, 1>::new(
        original.runtime_id(),
        original.generation(),
        events.clone(),
        events.len() as u64,
        None,
    )
    .expect("synthetic terminal archive")
    .encode()
    .expect("bytes");
    let (_, digest) = EpisodeArchive::<4096, 1>::decode_with_digest(&bytes).expect("digest");
    let projection = AgentMemoryEpisodeReader::new(binding(&synthetic_source(digest, time)))
        .decode::<4096, 1>(&bytes)
        .expect("recorded failure replays");
    assert_eq!(projection.evidence(), MemoryEvidence::UnknownRecording);
    assert!(
        projection
            .body()
            .contains("recorded failure; physical outcome not asserted")
    );
}

#[test]
fn relabeled_original_task_reference_is_corrupt_even_when_bytes_and_session_match() {
    let projection = projection();
    let original = record();
    let changed_task = TaskIdentity::new(
        TaskId::from_u128(999),
        task().session(),
        task().principal(),
        task().declared_at(),
        task().deadline(),
    )
    .expect("different task ID with same session");
    let changed = MemorySourceReference::new(
        scope(),
        changed_task,
        projection.source().kind(),
        DIGEST,
        StateVersion::new(2),
        at(LAST),
    )
    .expect("shape valid reference");
    let forged = MemoryRecord::new(
        original.id(),
        original.revision(),
        scope(),
        MemoryKind::Experience,
        original.created_at(),
        original.retention(),
        original.evidence(),
        original.conditions(),
        original.body(),
        &["episode"],
        &[changed],
    )
    .expect("same facts but relabeled source");
    assert_eq!(
        projection.inspect(&changed, &forged),
        MemorySourceStatus::Corrupt
    );
}

fn synthetic_source(digest: [u8; 32], time: Timestamp) -> MemorySourceReference {
    MemorySourceReference::new(
        scope(),
        task(),
        source(DIGEST, at(LAST)).kind(),
        digest,
        StateVersion::new(u64::from(kinetra_protocol::EPISODE_ARCHIVE_VERSION)),
        time,
    )
    .expect("explicit new synthetic archive version")
}

#[test]
fn synthetic_skill_failure_survives_new_encoding_and_remains_unknown_physical_outcome() {
    let original = EpisodeArchive::<4096, 1>::decode(BYTES).expect("original");
    let mut events = original.events()[..2].to_vec();
    let ExecutionEventPayload::SkillInvoked {
        invocation_id,
        intent_id,
        ..
    } = events[0].payload()
    else {
        panic!("original semantic event");
    };
    let time = at(events[0].recorded_at().as_nanos() + 1);
    let payloads = [
        ExecutionEventPayload::SkillFailed {
            invocation_id,
            occurred_at: time,
        },
        ExecutionEventPayload::Terminal {
            receipt: ExecutionTerminalReceipt::new(
                original.execution_id(),
                intent_id,
                ExecutionTermination::Failed {
                    stage: ExecutionStage::Skill,
                    reason: ExecutionFailureReason::SkillFailed,
                    occurred_at: time,
                },
                time,
            )
            .expect("synthetic skill failure"),
        },
    ];
    for payload in payloads {
        events.push(
            ExecutionEvent::new(
                EventId::from_u128(10_000 + events.len() as u128),
                original.episode_id(),
                original.execution_id(),
                EventSequence::new(events.len() as u64),
                time,
                payload,
            )
            .expect("synthetic event"),
        );
    }
    let bytes = EpisodeArchive::<4096, 1>::new(
        original.runtime_id(),
        original.generation(),
        events.clone(),
        events.len() as u64,
        None,
    )
    .expect("new V3 archive")
    .encode()
    .expect("typed skill failure now persists");
    let (reopened, digest) =
        EpisodeArchive::<4096, 1>::decode_with_digest(&bytes).expect("reopened new source");
    assert_eq!(reopened.schema_version(), 3);
    assert!(
        reopened
            .events()
            .iter()
            .any(|event| event.kind() == ExecutionEventKind::SkillFailed)
    );
    let projection = AgentMemoryEpisodeReader::new(binding(&synthetic_source(digest, time)))
        .decode::<4096, 1>(&bytes)
        .expect("skill failure causal replay");
    assert_eq!(projection.evidence(), MemoryEvidence::UnknownRecording);
    assert!(
        projection
            .body()
            .contains("recorded failure; physical outcome not asserted")
    );
}

fn verifier() -> MotionVerifier {
    MotionVerifier::new(
        MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01)
            .expect("independent original worker setup profile"),
    )
}

#[test]
fn independent_outcome_checks_reject_false_success_and_failure_and_accept_real_mismatch() {
    let original = EpisodeArchive::<4096, 1>::decode(BYTES).expect("original");
    let last_observed = original
        .events()
        .iter()
        .rev()
        .find(|event| event.kind() == ExecutionEventKind::Observed)
        .expect("original feedback")
        .event_id();
    for (displaced, conclusion, accepted) in [
        (false, VerificationConclusion::OutcomeMismatch, false),
        (true, VerificationConclusion::Verified, false),
        (true, VerificationConclusion::OutcomeMismatch, true),
    ] {
        let events: Vec<_> = original
            .events()
            .iter()
            .map(|event| {
                let payload = match event.payload() {
                    ExecutionEventPayload::VerificationCompleted { verified_at, .. } => {
                        ExecutionEventPayload::VerificationCompleted {
                            conclusion,
                            verified_at,
                        }
                    }
                    ExecutionEventPayload::Observed { observation }
                        if displaced && event.event_id() == last_observed =>
                    {
                        let pose = observation.pose();
                        ExecutionEventPayload::Observed {
                            observation: MotionObservation::new(
                                observation.device_id(),
                                observation.observed_at(),
                                PlanarPose::new(
                                    pose.frame(),
                                    pose.x_meters() + 1.0,
                                    pose.y_meters(),
                                    pose.heading_radians(),
                                )
                                .expect("synthetic metre displacement"),
                                observation.velocity(),
                            ),
                        }
                    }
                    other => other,
                };
                ExecutionEvent::new(
                    event.event_id(),
                    event.episode_id(),
                    event.execution_id(),
                    event.sequence(),
                    event.recorded_at(),
                    payload,
                )
                .expect("synthetic source")
            })
            .collect();
        // Generic replay accepts chronology; source projection must recompute outcome.
        kinetra_runtime::CausalReplay::replay(original.execution_id(), events.iter(), None)
            .expect("recorded conclusion is causally coherent");
        let bytes = EpisodeArchive::<4096, 1>::new(
            original.runtime_id(),
            original.generation(),
            events.clone(),
            events.len() as u64,
            None,
        )
        .expect("synthetic")
        .encode()
        .expect("encode");
        let (_, digest) =
            EpisodeArchive::<4096, 1>::decode_with_digest(&bytes).expect("checksum valid");
        let result = AgentMemoryEpisodeReader::new(binding(&synthetic_source(digest, at(LAST))))
            .decode::<4096, 1>(&bytes);
        if accepted {
            assert_eq!(
                result.expect("independently measured mismatch").evidence(),
                MemoryEvidence::VerifiedFailure
            );
        } else {
            assert!(matches!(
                result,
                Err(AgentMemoryEpisodeError::Projection(
                    MemoryEpisodeError::Outcome
                ))
            ));
        }
    }
}
