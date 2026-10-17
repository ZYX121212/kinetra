//! Software composition on kernel streams and PTYs; no physical drive is opened.
#![cfg(unix)]
use kinetra_core::*;
use kinetra_hardware::*;
use kinetra_runtime::*;
use std::{
    cell::Cell,
    io::{Read, Write},
    os::unix::net::UnixStream,
    rc::Rc,
    time::Duration,
};

const DEVICE: DeviceId = DeviceId::from_u128(2);
const SOURCE: StateSourceId = StateSourceId::from_u128(5);
const SESSION: SessionId = SessionId::from_u128(44);
const EXECUTION: ExecutionId = ExecutionId::from_u128(6);
const ACK: [u8; 11] = [255, 255, 253, 0, 1, 4, 0, 85, 0, 161, 12];
fn time(ms: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::monotonic(1).unwrap(), ms * 1_000_000)
}
fn limits() -> JointLimits {
    JointLimits::new(
        JointAngle::new(-1.0).unwrap(),
        JointAngle::new(1.0).unwrap(),
        JointVelocity::new(1.0).unwrap(),
        JointCurrent::new(1.0).unwrap(),
    )
    .unwrap()
}
fn verifier() -> JointVerifier {
    JointVerifier::new(
        DEVICE,
        limits(),
        JointAngle::new(0.002).unwrap(),
        JointVelocity::new(0.01).unwrap(),
    )
    .unwrap()
}
fn target() -> JointAngle {
    JointAngle::new(16.0 * std::f64::consts::TAU / 4096.0).unwrap()
}
fn crc(bytes: &[u8]) -> u16 {
    let mut value = 0u16;
    for byte in bytes {
        value ^= u16::from(*byte) << 8;
        for _ in 0..8 {
            value = if value & 0x8000 == 0 {
                value << 1
            } else {
                (value << 1) ^ 0x8005
            };
        }
    }
    value
}
fn frame(position: i32, velocity: i32) -> Vec<u8> {
    let mut v = vec![255, 255, 253, 0, 1, 14, 0, 85, 0];
    v.extend(0i16.to_le_bytes());
    v.extend(velocity.to_le_bytes());
    v.extend(position.to_le_bytes());
    v.extend(crc(&v).to_le_bytes());
    v
}
fn packet(peer: &mut impl Read, length: usize, opcode: u8) -> Vec<u8> {
    let mut out = vec![0; length];
    assert_eq!(peer.read(&mut out).unwrap(), length);
    assert_eq!(out[7], opcode);
    assert_eq!(
        u16::from_le_bytes([out[length - 2], out[length - 1]]),
        crc(&out[..length - 2])
    );
    out
}
fn poll<T: Read + Write>(owner: &mut Xl330OwnerIo<T>, at: u64) -> Xl330OwnerProgress {
    owner.poll(|| Ok(time(at))).unwrap()
}
fn read_state<T: Read + Write>(
    owner: &mut Xl330OwnerIo<T>,
    peer: &mut (impl Read + Write),
    base: u64,
    event: u128,
    version: u64,
    position: i32,
    velocity: i32,
) -> JointState {
    owner
        .begin_feedback(EventId::from_u128(event), Duration::from_millis(10), || {
            Ok(time(base))
        })
        .unwrap();
    poll(owner, base + 1); // quiet boundary, exactly one native operation
    poll(owner, base + 2);
    let request = packet(peer, 14, 2);
    assert_eq!(&request[8..12], &[126, 0, 10, 0]);
    // This fixture defines acquisition at sample generation. It makes no claim
    // about timing of registers on a physical XL330 or USB serial transport.
    let acquired = time(base + 2);
    peer.write_all(&frame(position, velocity)).unwrap();
    let Xl330OwnerProgress::FeedbackPending(raw) = poll(owner, base + 3) else {
        panic!("raw")
    };
    assert_eq!(raw.event_id(), EventId::from_u128(event));
    assert_eq!(raw.first_offer_at(), time(base + 2));
    assert_eq!(raw.received_at(), time(base + 3));
    let state = JointState::new(
        raw.feedback().observation(DEVICE, acquired).unwrap(),
        SOURCE,
        StateVersion::new(version),
        time(200),
    )
    .unwrap();
    assert_eq!(
        owner
            .publish_feedback(state, Health::new(HealthStatus::Healthy, acquired), || Ok(
                time(base + 4)
            ))
            .unwrap(),
        raw
    );
    state
}
fn prepare(state: JointState) -> PreparedJointExecution {
    let capability = CapabilityId::from_u128(4);
    let principal = PrincipalId::from_u128(3);
    let descriptor = CapabilityDescriptor::new(
        capability,
        DEVICE,
        LifecycleState::Running,
        OperatingMode::Autonomous,
        true,
    );
    let availability = descriptor
        .evaluate(
            CapabilityEvidence::new(
                Health::new(HealthStatus::Healthy, time(4)),
                LifecycleState::Running,
                OperatingMode::Autonomous,
                Some(ConfigurationRevision::new(1)),
                time(500),
            )
            .unwrap(),
            time(4),
        )
        .unwrap();
    let mut registry = CapabilityRegistry::new(RegistryCapacity::new(1).unwrap());
    registry.register(descriptor).unwrap();
    let skill_id = SkillId::from_u128(10);
    let revision = SkillRevision::new(1).unwrap();
    let skill = JointSkill::new(
        SkillDescriptor::new(
            skill_id,
            revision,
            &[capability],
            SkillRequirementLimit::new(1).unwrap(),
            CancellationSupport::Supported,
        )
        .unwrap(),
    );
    let context = SkillContext::new(
        InvocationId::from_u128(9),
        EXECUTION,
        IntentId::from_u128(7),
        skill_id,
        revision,
        principal,
        SESSION,
        capability,
        time(4),
        time(200),
        availability,
    )
    .unwrap();
    let proposal = skill.propose(&target(), context).unwrap();
    let request = JointSkillRequest::from_proposal(
        proposal,
        &registry,
        SessionLease::new(SESSION, time(4), time(300)).unwrap(),
        time(4),
    )
    .unwrap();
    let authority = AuthorityDecision::Allow {
        evaluation: AuthorityEvaluation::new(
            AuthorityId::from_u128(2),
            principal,
            capability,
            DEVICE,
            time(4),
            time(500),
        )
        .unwrap(),
    }
    .into_grant()
    .unwrap();
    let config = JointPreparationConfig::new(
        JointSafetyRuntime::new(
            DEVICE,
            limits(),
            Duration::from_millis(100),
            SafetyRuleId::from_u128(8),
        )
        .unwrap(),
        verifier(),
        ActionId::from_u128(10),
        ActionId::from_u128(11),
        Duration::from_millis(20),
    )
    .unwrap();
    PreparedJointExecution::prepare(request, &registry, authority, state, time(5), config).unwrap()
}
fn command_ack<T: Read + Write>(
    owner: &mut Xl330OwnerIo<T>,
    peer: &mut (impl Read + Write),
    base: u64,
    stop: bool,
) -> JointDeviceCompletion {
    assert!(matches!(
        poll(owner, base),
        Xl330OwnerProgress::Executing {
            bytes_written: 0,
            ..
        }
    ));
    poll(owner, base + 1);
    let write = packet(peer, 16, 3);
    assert_eq!(&write[8..10], &[104, 0]);
    let velocity = i32::from_le_bytes(write[10..14].try_into().unwrap());
    if stop {
        assert_eq!(velocity, 0);
    } else {
        assert!(velocity > 0 && velocity <= 41);
    }
    peer.write_all(&ACK).unwrap();
    let Xl330OwnerProgress::CompletionPending(ack) = poll(owner, base + 2) else {
        panic!("ack")
    };
    assert_eq!(
        poll(owner, base + 3),
        Xl330OwnerProgress::CompletionPublished(ack)
    );
    ack
}
struct Bench<T: Read + Write, P: Read + Write, C: Fn() -> Result<Timestamp, TimeError>> {
    owner: Xl330OwnerIo<T>,
    peer: P,
    device: JointHardware<JointExchangeDevice<C>>,
    now: Rc<Cell<u64>>,
    initial: JointState,
}
fn bench() -> Bench<UnixStream, UnixStream, impl Fn() -> Result<Timestamp, TimeError>> {
    let (port, mut peer) = UnixStream::pair().unwrap();
    port.set_nonblocking(true).unwrap();
    peer.set_nonblocking(true).unwrap();
    let (control, io) =
        joint_owner_exchange(DEVICE, SESSION, time(0), Duration::from_secs(1)).unwrap();
    let now = Rc::new(Cell::new(0u64));
    let clock = now.clone();
    let endpoint = JointExchangeDevice::new(
        control,
        SOURCE,
        Duration::from_millis(100),
        Duration::from_millis(100),
        move || Ok(time(clock.get())),
    )
    .unwrap();
    let profile =
        Xl330Profile::new(51, 57_600, 500, 41, Duration::from_millis(100), limits()).unwrap();
    let mut owner = Xl330OwnerIo::new(
        port,
        io,
        DEVICE,
        DynamixelId::new(1).unwrap(),
        profile,
        Duration::from_millis(10),
    )
    .unwrap();
    let device = JointHardware::new(
        endpoint,
        DEVICE,
        SOURCE,
        JointHardwareLimits::new(
            limits(),
            Duration::from_millis(100),
            Duration::from_millis(100),
        )
        .unwrap(),
        time(0),
    )
    .unwrap();
    let initial = read_state(&mut owner, &mut peer, 0, 101, 1, 0, 0);
    now.set(5);
    Bench {
        owner,
        peer,
        device,
        now,
        initial,
    }
}
fn run(cancel: bool) {
    run_bench(bench(), cancel, |peer| {
        assert_eq!(peer.read(&mut [0]).unwrap(), 0);
    });
}
fn run_bench<T: Read + Write, P: Read + Write, C: Fn() -> Result<Timestamp, TimeError>>(
    bench: Bench<T, P, C>,
    cancel: bool,
    check_closed: impl FnOnce(&mut P),
) {
    let Bench {
        mut owner,
        mut peer,
        mut device,
        now,
        initial,
    } = bench;
    let prepared = prepare(initial);
    let mut execution = JointExecution::start_recorded(
        prepared,
        &mut device,
        EpisodeId::from_u128(88),
        EventBufferCapacity::new(64).unwrap(),
        PolicyId::from_u128(12),
    )
    .unwrap();
    assert!(execution.successful_receipt(time(5)).is_err());
    let primary_ack = command_ack(&mut owner, &mut peer, 6, false);
    now.set(10);
    execution.route_one(&mut device).unwrap();
    assert_eq!(execution.primary().completion(), Some(primary_ack));
    assert!(
        execution.successful_receipt(time(10)).is_err(),
        "ACK proves no measured arrival"
    );
    let moving = read_state(&mut owner, &mut peer, 11, 102, 2, 16, 20);
    now.set(16);
    let proof = execution.observe(&device, moving).unwrap();
    assert_eq!(proof.conclusion(), VerificationConclusion::OutcomeMismatch);
    assert_eq!(proof.mismatch(), Some(JointVerificationMismatch::Moving));
    assert!(execution.successful_receipt(time(16)).is_err());
    let status = if cancel {
        execution
            .cancel(&mut device, SESSION, CancellationReason::CallerRequested)
            .unwrap()
    } else {
        execution.supervise(&mut device).unwrap()
    };
    assert!(matches!(status, JointWatchdogStatus::Stopping(_)));
    let stop_ack = command_ack(&mut owner, &mut peer, 17, true);
    now.set(21);
    execution.route_one(&mut device).unwrap();
    assert_eq!(execution.stop().unwrap().completion(), Some(stop_ack));
    assert!(
        execution.successful_receipt(time(21)).is_err(),
        "Stop ACK is not physical verification"
    );
    let stopped = read_state(&mut owner, &mut peer, 22, 103, 3, 16, 0);
    now.set(27);
    assert_eq!(
        execution.observe(&device, stopped).unwrap().conclusion(),
        VerificationConclusion::Verified
    );
    let settled = execution.supervise(&mut device).unwrap();
    if cancel {
        assert_eq!(settled, JointWatchdogStatus::Stopped);
        assert!(execution.successful_receipt(time(27)).is_err());
        assert!(execution.stop().unwrap().receipt(time(27)).is_ok());
    } else {
        assert_eq!(settled, JointWatchdogStatus::Completed);
        let receipt = execution.successful_receipt(time(27)).unwrap();
        assert_eq!(receipt.verification().state(), stopped);
    }
    let journal = execution.recording().unwrap();
    assert_eq!(journal.failure(), None);
    let replay = CausalReplay::replay_joint_with_timing(
        EXECUTION,
        journal.events(),
        None,
        JointReplayConfig::new(
            verifier(),
            Duration::from_millis(100),
            Duration::from_millis(20),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        replay.phase(),
        if cancel {
            ReplayPhase::Terminal
        } else {
            ReplayPhase::Completed
        }
    );
    assert_eq!(owner.fault(), None);
    assert_eq!(owner.read_fault(), None);
    drop(owner);
    check_closed(&mut peer);
}
#[test]
fn native_owner_skill_spine_requires_measured_stationary_feedback_and_replays_success() {
    run(false);
}
#[test]
fn native_owner_cancelled_spine_verifies_stop_without_promoting_it_to_task_success() {
    run(true);
}
fn failed_response(disconnect: bool) {
    failed_response_bench(bench(), disconnect, |peer| {
        if disconnect {
            peer.shutdown(std::net::Shutdown::Write).unwrap();
        } else {
            let mut bad = ACK;
            bad[10] ^= 1;
            peer.write_all(&bad).unwrap();
        }
    });
}
fn failed_response_bench<
    T: Read + Write,
    P: Read + Write,
    C: Fn() -> Result<Timestamp, TimeError>,
>(
    bench: Bench<T, P, C>,
    disconnect: bool,
    fail_response: impl FnOnce(&mut P),
) {
    let Bench {
        mut owner,
        mut peer,
        mut device,
        now,
        initial,
    } = bench;
    let mut execution = JointExecution::start_recorded(
        prepare(initial),
        &mut device,
        EpisodeId::from_u128(89),
        EventBufferCapacity::new(64).unwrap(),
        PolicyId::from_u128(12),
    )
    .unwrap();
    poll(&mut owner, 6);
    poll(&mut owner, 7);
    packet(&mut peer, 16, 3); // positive native write is an actual effect, not an ACK
    fail_response(&mut peer);
    assert!(matches!(
        owner.poll(|| Ok(time(8))),
        Err(Xl330OwnerError::Native(_))
    ));
    let first = owner.fault().unwrap();
    assert_eq!(first.command.permit().action_id(), ActionId::from_u128(10));
    assert_eq!(first.bytes_written, 16);
    assert_eq!(first.handoff_at, Some(time(7)));
    assert_eq!(first.last_verified_at, time(8));
    if disconnect {
        assert_eq!(
            first.cause,
            Xl330IoFault::Transport(std::io::ErrorKind::UnexpectedEof)
        );
    } else {
        assert_eq!(
            first.cause,
            Xl330IoFault::Transaction(Xl330WriteError::Protocol(DynamixelError::Crc))
        );
    }
    let failed = JointDeviceCompletion::Failed {
        action_id: ActionId::from_u128(10),
        detected_at: time(9),
        reason: JointDeviceFailure::Transport,
    };
    assert_eq!(
        poll(&mut owner, 9),
        Xl330OwnerProgress::CompletionPending(failed)
    );
    assert_eq!(
        poll(&mut owner, 10),
        Xl330OwnerProgress::CompletionPublished(failed)
    );
    now.set(11);
    execution.route_one(&mut device).unwrap();
    assert_eq!(execution.primary().completion(), Some(failed));
    assert_eq!(execution.primary().phase(), JointFlightPhase::Failed);
    assert!(execution.successful_receipt(time(11)).is_err());
    now.set(12);
    assert!(
        execution.supervise(&mut device).is_err(),
        "isolated bus cannot accept a new Stop"
    );
    assert!(execution.stop().is_none());
    assert!(execution.successful_receipt(time(12)).is_err());
    let journal = execution.recording().unwrap();
    assert_eq!(journal.failure(), None);
    let snapshot = journal.fault_snapshot().unwrap();
    assert_eq!(snapshot.primary().completion(), Some(failed));
    assert_eq!(
        snapshot.stop_admission_failure().unwrap().action_id(),
        ActionId::from_u128(11)
    );
    assert!(snapshot.stop().is_none());
    assert!(
        journal
            .events()
            .all(|e| e.kind() != ExecutionEventKind::FallbackVerified)
    );
    assert_failure_replay(journal);
    assert_eq!(poll(&mut owner, 13), Xl330OwnerProgress::Closed);
    assert_eq!(owner.fault(), Some(first));
    let mut byte = [0];
    assert_eq!(
        peer.read(&mut byte).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock,
        "no implicit Stop, retry or new READ may follow bus isolation"
    );
}
fn assert_failure_replay(journal: &JointRecording) {
    let replay = CausalReplay::replay_joint_with_timing(
        EXECUTION,
        journal.events(),
        None,
        JointReplayConfig::new(
            verifier(),
            Duration::from_millis(100),
            Duration::from_millis(20),
        )
        .unwrap(),
    )
    .unwrap();
    assert_ne!(replay.phase(), ReplayPhase::Completed);
    assert_eq!(replay.conclusion(), None);
}
#[test]
fn native_response_disconnect_preserves_written_effect_and_unverified_stop_in_replay() {
    failed_response(true);
}
#[test]
fn native_corrupt_ack_cannot_become_success_or_trigger_implicit_resend() {
    failed_response(false);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[path = "fixtures/joint_native_serial.rs"]
mod serial;
