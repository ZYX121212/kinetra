//! Synthetic envelope acceptance parity; none of these events prove physical outcomes.
use kinetra_core::*;
use kinetra_protocol::{EpisodeArchive, EpisodeArchiveError, EpisodeStreamWriter};

fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::monotonic(1).expect("clock"), n)
}
fn event(index: u64, id: u128, payload: &ExecutionEventPayload) -> ExecutionEvent {
    ExecutionEvent::new(
        EventId::from_u128(id),
        EpisodeId::from_u128(7),
        ExecutionId::from_u128(22),
        EventSequence::new(index),
        time(1_000 + index),
        *payload,
    )
    .expect("typed historical event")
}
fn verified(at: u64) -> ExecutionEventPayload {
    ExecutionEventPayload::VerificationCompleted {
        conclusion: VerificationConclusion::Verified,
        verified_at: time(at),
    }
}
fn observed(at: u64) -> ExecutionEventPayload {
    let frame = FrameId::from_u128(1);
    ExecutionEventPayload::Observed {
        observation: MotionObservation::new(
            DeviceId::from_u128(3),
            time(at),
            PlanarPose::new(frame, 0.0, 0.0, 0.0).expect("pose"),
            PlanarVelocity::stationary(frame),
        ),
    }
}
fn archive_accepts(events: &[ExecutionEvent]) -> bool {
    EpisodeArchive::<8, 1>::new(
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(2).expect("generation"),
        events.to_vec(),
        events.len() as u64,
        None,
    )
    .is_ok()
}
// The incremental writer retains the original prefix-scanning time validator.
// It provides a separate public acceptance path for the offline archive changes.
fn stream_accepts(events: &[ExecutionEvent]) -> bool {
    let mut writer = EpisodeStreamWriter::<_, 8>::new(
        Vec::new(),
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(2).expect("generation"),
        EpisodeId::from_u128(7),
        ExecutionId::from_u128(22),
    )
    .expect("bounded stream header");
    for (index, event) in events.iter().enumerate() {
        if writer.append(event, index as u64 + 1).is_err() {
            return false;
        }
    }
    writer.finish(events.len() as u64).is_ok()
}
#[test]
fn archive_time_acceptance_matches_incremental_stream_for_512_deferred_sequences() {
    let mut accepted = 0;
    let mut rejected = 0;
    for kinds in 0..8 {
        for times in 0..64_u64 {
            let mut source = Vec::new();
            for index in 0..3 {
                let at = ((times >> (index * 2)) & 3) * 10;
                let payload = if kinds & (1 << index) == 0 {
                    verified(at)
                } else {
                    observed(at)
                };
                source.push(event(index, u128::from(index) + 1, &payload));
            }
            source.push(event(3, 4, &verified(40)));
            let expected = stream_accepts(&source);
            assert_eq!(
                archive_accepts(&source),
                expected,
                "kinds={kinds} times={times}"
            );
            if expected {
                accepted += 1;
            } else {
                rejected += 1;
            }
        }
    }
    assert!(accepted > 0 && rejected > 0);
    assert_eq!(accepted + rejected, 512);
    println!(
        "archive_prefix_time parity_cases=512 original_stream_validator=true accepted={accepted} rejected={rejected} physical_success=false"
    );
}
fn joint_proposal() -> ExecutionEventPayload {
    let capability = CapabilityId::from_u128(1);
    let skill = SkillId::from_u128(2);
    let revision = SkillRevision::new(1).expect("revision");
    let descriptor = SkillDescriptor::new(
        skill,
        revision,
        &[capability],
        SkillRequirementLimit::new(1).expect("limit"),
        CancellationSupport::Supported,
    )
    .expect("skill");
    let availability = CapabilityDescriptor::new(
        capability,
        DeviceId::from_u128(3),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        true,
    )
    .evaluate(
        CapabilityEvidence::new(
            Health::new(HealthStatus::Healthy, time(10)),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            Some(ConfigurationRevision::new(1)),
            time(100),
        )
        .expect("capability evidence"),
        time(20),
    )
    .expect("availability");
    let context = SkillContext::new(
        InvocationId::from_u128(4),
        ExecutionId::from_u128(22),
        IntentId::from_u128(5),
        skill,
        revision,
        PrincipalId::from_u128(6),
        SessionId::from_u128(7),
        capability,
        time(10),
        time(90),
        availability,
    )
    .expect("original context");
    ExecutionEventPayload::JointIntentProposed {
        proposal: context
            .propose(
                &descriptor,
                JointIntent::MoveTo(JointAngle::new(0.0).expect("synthetic target")),
                time(20),
            )
            .expect("typed original proposal"),
    }
}
#[test]
fn joint_prefix_transition_keeps_original_deferred_and_last_event_rules() {
    let mut source = vec![
        event(0, 1, &verified(20)),
        event(1, 2, &observed(10)),
        event(2, 3, &joint_proposal()),
        event(3, 4, &verified(15)),
        event(
            4,
            5,
            &ExecutionEventPayload::SkillFailed {
                invocation_id: InvocationId::from_u128(4),
                occurred_at: time(16),
            },
        ),
        event(5, 6, &verified(17)),
    ];
    assert!(stream_accepts(&source));
    assert!(archive_accepts(&source));
    source[2] = event(2, 3, &verified(20));
    assert!(!stream_accepts(&source));
    assert!(!archive_accepts(&source));
    // A future joint proposal cannot retroactively permit an earlier regression.
    source[1] = event(1, 2, &verified(10));
    source[2] = event(2, 3, &joint_proposal());
    assert!(!stream_accepts(&source));
    assert!(!archive_accepts(&source));
}
#[test]
fn full_capacity_archive_roundtrip_refuses_distant_duplicate_event_identity() {
    const COUNT: usize = kinetra_protocol::MAX_EPISODE_ARCHIVE_EVENTS;
    let source: Vec<_> = (0..COUNT)
        .map(|index| event(index as u64, index as u128 + 1, &verified(index as u64)))
        .collect();
    let make = |events| {
        EpisodeArchive::<COUNT, 1>::new(
            RuntimeId::new(1).expect("runtime"),
            RuntimeGenerationId::new(2).expect("generation"),
            events,
            COUNT as u64,
            None,
        )
    };
    let archive = make(source.clone()).expect("full original event extent");
    let bytes = archive.encode().expect("complete encoding");
    let reopened = EpisodeArchive::<COUNT, 1>::decode(&bytes).expect("full strict reopening");
    assert_eq!(reopened.events(), source);
    assert_eq!(reopened.encode().expect("canonical bytes"), bytes);
    let mut duplicate = source;
    duplicate[COUNT - 1] = event((COUNT - 1) as u64, 123, &verified((COUNT - 1) as u64));
    assert!(matches!(
        make(duplicate),
        Err(EpisodeArchiveError::Sequence)
    ));
    println!(
        "archive_prefix_identity full_capacity={COUNT} canonical_roundtrip=true distant_duplicate=refused physical_success=false"
    );
}
