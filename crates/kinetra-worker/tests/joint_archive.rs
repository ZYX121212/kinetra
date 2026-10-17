//! Real recorded joint executions through the offline archive boundary.
#![cfg(unix)]
use kinetra_core::*;
use kinetra_protocol::EpisodeArchive;
use kinetra_runtime::*;
use kinetra_sim::SimJoint;
use std::{cell::Cell, time::Duration};
const DEVICE: DeviceId = DeviceId::from_u128(1);
type Archive = EpisodeArchive<64, 1>;
struct Fixture {
    request: JointSkillRequest,
    registry: CapabilityRegistry,
    authority: AuthorityGrant,
    state: JointState,
    config: JointPreparationConfig,
}
fn fixture(target: f64) -> Fixture {
    let capability = CapabilityId::from_u128(4);
    let mut registry = CapabilityRegistry::new(RegistryCapacity::new(1).expect("capacity"));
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
                Health::new(HealthStatus::Healthy, time(0)),
                LifecycleState::Running,
                OperatingMode::Autonomous,
                Some(ConfigurationRevision::new(1)),
                time(500),
            )
            .expect("evidence"),
            time(0),
        )
        .expect("availability");
    registry.register(descriptor).expect("registration");
    let revision = SkillRevision::new(1).expect("revision");
    let skill_id = SkillId::from_u128(10);
    let skill = JointSkill::new(
        SkillDescriptor::new(
            skill_id,
            revision,
            &[capability],
            SkillRequirementLimit::new(1).expect("limit"),
            CancellationSupport::Supported,
        )
        .expect("skill"),
    );
    let session = SessionId::from_u128(44);
    let context = SkillContext::new(
        InvocationId::from_u128(9),
        ExecutionId::from_u128(6),
        IntentId::from_u128(7),
        skill_id,
        revision,
        PrincipalId::from_u128(3),
        session,
        capability,
        time(0),
        time(200),
        availability,
    )
    .expect("context");
    let proposal = skill
        .propose(&JointAngle::new(target).expect("target"), context)
        .expect("proposal");
    let request = JointSkillRequest::from_proposal(
        proposal,
        &registry,
        SessionLease::new(session, time(0), time(300)).expect("lease"),
        time(0),
    )
    .expect("request");
    let authority = grant(PrincipalId::from_u128(3), time(500));
    let state = JointState::new(
        sim().observe().expect("feedback"),
        StateSourceId::from_u128(5),
        StateVersion::new(1),
        time(500),
    )
    .expect("state");
    let config = JointPreparationConfig::new(
        JointSafetyRuntime::new(
            DEVICE,
            flight_verifier().limits(),
            Duration::from_millis(100),
            SafetyRuleId::from_u128(8),
        )
        .expect("safety"),
        flight_verifier(),
        ActionId::from_u128(10),
        ActionId::from_u128(11),
        Duration::from_millis(20),
    )
    .expect("configuration");
    Fixture {
        request,
        registry,
        authority,
        state,
        config,
    }
}
fn grant(principal: PrincipalId, until: Timestamp) -> AuthorityGrant {
    AuthorityDecision::Allow {
        evaluation: AuthorityEvaluation::new(
            AuthorityId::from_u128(2),
            principal,
            CapabilityId::from_u128(4),
            DEVICE,
            time(0),
            until,
        )
        .expect("authority"),
    }
    .into_grant()
    .expect("grant")
}

fn time(ms: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), ms * 1_000_000)
}
fn flight_verifier() -> kinetra_runtime::JointVerifier {
    kinetra_runtime::JointVerifier::new(
        DEVICE,
        limits(),
        JointAngle::new(0.001).expect("tolerance"),
        JointVelocity::ZERO,
    )
    .expect("verifier")
}
fn limits() -> JointLimits {
    JointLimits::new(
        JointAngle::new(-1.0).expect("minimum"),
        JointAngle::new(1.0).expect("maximum"),
        JointVelocity::new(1.0).expect("speed"),
        JointCurrent::new(1.0).expect("current"),
    )
    .expect("limits")
}
fn sim() -> SimJoint {
    SimJoint::new(
        DEVICE,
        limits(),
        JointAngle::ZERO,
        time(0),
        Duration::from_millis(200),
    )
    .expect("sim")
}
fn started(capacity: usize) -> (SimJoint, JointExecution) {
    let f = fixture(0.025);
    let prepared = PreparedJointExecution::prepare(
        f.request,
        &f.registry,
        f.authority,
        f.state,
        time(0),
        f.config.with_stop_reservation_until(time(400)),
    )
    .expect("prepared");
    let mut device = sim();
    let execution = JointExecution::start_recorded(
        prepared,
        &mut device,
        EpisodeId::from_u128(88),
        EventBufferCapacity::new(capacity).expect("capacity"),
        PolicyId::from_u128(12),
    )
    .expect("recorded start");
    (device, execution)
}
fn feedback(device: &SimJoint, version: u64) -> JointState {
    JointState::new(
        device.observe().expect("feedback"),
        StateSourceId::from_u128(5),
        StateVersion::new(version),
        time(150),
    )
    .expect("state")
}

#[test]
fn recorded_joint_faults_survive_file_archive_and_causal_replay() {
    for mode in 0..3 {
        let (mut device, mut execution) = started(64);
        assert_eq!(
            execution.recording().expect("journal").export_events(),
            Err(JointRecordingError::Incomplete)
        );
        device.advance_to(time(0)).expect("primary write");
        if mode != 0 {
            execution.route_one(&mut device).expect("primary ACK");
        }
        if mode == 2 {
            device.advance_to(time(99)).expect("reach target");
            execution
                .observe(&device, feedback(&device, 2))
                .expect("arrival measurement");
            execution.supervise(&mut device).expect("arrival Stop");
            device.advance_to(time(99)).expect("Stop write");
            execution.route_one(&mut device).expect("Stop ACK");
            device.advance_to(time(100)).expect("Stop deadline");
            assert!(execution.observe(&device, feedback(&device, 3)).is_err());
            device.advance_to(time(101)).expect("deferred supervision");
            execution.supervise(&mut device).expect("holding recovery");
        } else {
            device.advance_to(time(100)).expect("holding deadline");
            execution.supervise(&mut device).expect("Stop admitted");
            device.advance_to(time(100)).expect("Stop write");
            if mode == 0 {
                device
                    .advance_to(time(120))
                    .expect("missing completion timeout");
                execution
                    .supervise(&mut device)
                    .expect("task failure without owner replies");
                execution.route_one(&mut device).expect("late primary ACK");
                execution.route_one(&mut device).expect("late Stop ACK");
            } else {
                execution.route_one(&mut device).expect("Stop ACK");
                execution
                    .observe(&device, feedback(&device, 2))
                    .expect("verified stopping");
                execution
                    .supervise(&mut device)
                    .expect("failed task with verified Stop");
            }
        }
        roundtrip(&execution, mode);
    }
}

fn roundtrip(execution: &JointExecution, mode: u8) {
    let journal = execution.recording().expect("journal");
    let events = journal
        .export_events()
        .expect("complete captured event snapshot");
    let config = JointReplayConfig::new(
        flight_verifier(),
        Duration::from_millis(100),
        Duration::from_millis(20),
    )
    .expect("timing");
    let before =
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), &events, None, config)
            .expect("source replay");
    let count = events.len() as u64;
    let archive = Archive::new(
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(1).expect("generation"),
        events,
        count,
        None,
    )
    .expect("archive");
    let path = std::env::temp_dir().join(format!(
        "kinetra-joint-archive-{}-{mode}.pb",
        std::process::id()
    ));
    let staging = path.with_extension("pending");
    archive
        .publish_new(&path, &staging)
        .expect("synchronized publication");
    assert!(!staging.exists());
    let reopened =
        Archive::read_from(&mut std::fs::File::open(&path).expect("reopen")).expect("read archive");
    std::fs::remove_file(path).expect("remove test archive");
    assert_eq!(reopened.events(), archive.events());
    let after = CausalReplay::replay_joint_with_timing(
        reopened.execution_id(),
        reopened.events(),
        None,
        config,
    )
    .expect("restored causal replay");
    assert_eq!(after, before);
    assert_eq!(after.phase(), ReplayPhase::Terminal);
    assert_eq!(
        after.termination(),
        journal
            .terminal_receipt()
            .map(ExecutionTerminalReceipt::termination)
    );
    assert_eq!(
        after.conclusion(),
        if mode == 1 {
            Some(VerificationConclusion::Verified)
        } else {
            None
        }
    );
    assert!(
        CausalReplay::replay(reopened.execution_id(), reopened.events(), None).is_err(),
        "joint verification cannot be omitted"
    );
}

#[test]
fn incomplete_capture_cannot_export_a_success_looking_prefix() {
    let (mut device, mut execution) = started(21);
    for at in 1..=5 {
        device.advance_to(time(at)).expect("cadence");
        execution
            .renew(SessionId::from_u128(44), time(at), time(300 + at))
            .expect("renewal");
    }
    device.advance_to(time(100)).expect("holding expiry");
    execution.supervise(&mut device).expect("Stop admitted");
    device.advance_to(time(120)).expect("Stop timeout");
    execution.supervise(&mut device).expect("failed stopping");
    assert!(matches!(
        execution.recording().expect("journal").export_events(),
        Err(JointRecordingError::Recorder(
            RecorderError::InsufficientCapacity
        ))
    ));
}

#[test]
fn incremental_joint_recording_recovers_running_and_terminal_but_unsealed_prefixes() {
    use kinetra_protocol::{EpisodeStreamRecovery, EpisodeStreamStatus};
    let (mut device, mut execution) = started(64);
    let (path, mut writer) = new_event_stream();
    let mut copied = 0;
    copy_new_events(
        &mut writer,
        execution.recording().expect("journal"),
        &mut copied,
    );
    writer.sync_all().expect("persist running prefix");
    let recovered = EpisodeStreamRecovery::<64>::read_from(
        &mut std::fs::File::open(&path).expect("read running stream"),
    )
    .expect("prefix");
    assert_eq!(recovered.status(), EpisodeStreamStatus::Unfinished);
    let config = JointReplayConfig::new(
        flight_verifier(),
        Duration::from_millis(100),
        Duration::from_millis(20),
    )
    .expect("timing");
    let prefix = CausalReplay::replay_joint_with_timing(
        recovered.execution_id(),
        recovered.events(),
        None,
        config,
    )
    .expect("preterminal replay");
    assert_eq!(prefix.phase(), ReplayPhase::PermitUsed);
    assert!(recovered.into_archive().is_err());
    device.advance_to(time(0)).expect("primary write");
    execution.route_one(&mut device).expect("ACK");
    copy_new_events(
        &mut writer,
        execution.recording().expect("journal"),
        &mut copied,
    );
    device.advance_to(time(100)).expect("holding deadline");
    execution.supervise(&mut device).expect("Stop admitted");
    copy_new_events(
        &mut writer,
        execution.recording().expect("journal"),
        &mut copied,
    );
    device.advance_to(time(100)).expect("Stop write");
    execution.route_one(&mut device).expect("Stop ACK");
    execution
        .observe(&device, feedback(&device, 2))
        .expect("Stop measured");
    execution
        .supervise(&mut device)
        .expect("failed task with verified stopping");
    copy_new_events(
        &mut writer,
        execution.recording().expect("journal"),
        &mut copied,
    );
    writer.sync_all().expect("persist terminal before seal");
    let recovered =
        EpisodeStreamRecovery::<64>::read_from(&mut std::fs::File::open(&path).expect("reopen"))
            .expect("terminal prefix");
    assert_eq!(recovered.status(), EpisodeStreamStatus::Unfinished);
    assert!(
        recovered
            .events()
            .iter()
            .any(|event| matches!(event.payload_ref(), ExecutionEventPayload::Terminal { .. }))
    );
    assert!(
        recovered.into_archive().is_err(),
        "task terminal is not a source-stream seal"
    );
    let file = writer.finish(copied).expect("explicit final count");
    file.sync_all().expect("seal sync");
    drop(file);
    let recovered = EpisodeStreamRecovery::<64>::read_from(
        &mut std::fs::File::open(&path).expect("read sealed stream"),
    )
    .expect("sealed");
    std::fs::remove_file(path).expect("remove owned file");
    assert_eq!(recovered.status(), EpisodeStreamStatus::Complete);
    let archive = recovered.into_archive().expect("complete archive");
    assert_eq!(
        archive.events(),
        execution
            .recording()
            .expect("journal")
            .export_events()
            .expect("source")
    );
    let summary = CausalReplay::replay_joint_with_timing(
        archive.execution_id(),
        archive.events(),
        None,
        config,
    )
    .expect("restored causal outcome");
    assert_eq!(summary.phase(), ReplayPhase::Terminal);
    assert_eq!(summary.conclusion(), Some(VerificationConclusion::Verified));
}

fn copy_new_events(
    writer: &mut kinetra_protocol::EpisodeStreamWriter<std::fs::File, 64>,
    recording: &JointRecording,
    copied: &mut u64,
) {
    assert_eq!(recording.failure(), None, "never seal capture loss");
    for event in recording
        .events()
        .skip(usize::try_from(*copied).expect("bounded copied count"))
    {
        writer
            .append(event, event.sequence().get() + 1)
            .expect("bounded incremental event");
        *copied += 1;
    }
}

fn new_event_stream() -> (
    std::path::PathBuf,
    kinetra_protocol::EpisodeStreamWriter<std::fs::File, 64>,
) {
    use kinetra_protocol::EpisodeStreamWriter;
    let path = std::env::temp_dir().join(format!("kinetra-joint-stream-{}.pb", std::process::id()));
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .expect("new stream");
    let writer = EpisodeStreamWriter::<_, 64>::new(
        file,
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(1).expect("generation"),
        EpisodeId::from_u128(88),
        ExecutionId::from_u128(6),
    )
    .expect("header");
    (path, writer)
}

#[test]
fn automatic_joint_handoff_persists_and_replays_without_control_file_io() {
    streamed_joint_roundtrip(0);
}
#[test]
fn unverified_ack_timeout_can_seal_before_late_owner_replies() {
    streamed_joint_roundtrip(1);
}
#[test]
fn unverified_ack_timeout_can_include_late_replies_before_sealing() {
    streamed_joint_roundtrip(2);
}
#[test]
fn unverified_observation_timeout_seals_without_physical_success() {
    streamed_joint_roundtrip(3);
}
#[test]
fn cancellation_stream_records_verified_independent_stop() {
    streamed_joint_roundtrip(4);
}
#[test]
fn cancellation_stream_adopts_arrival_stop_without_resetting_deadline() {
    streamed_joint_roundtrip(5);
}
#[test]
fn cancellation_stream_retains_unverified_stop_timeout() {
    streamed_joint_roundtrip(6);
}
#[test]
fn holding_expiry_precedes_simultaneous_cancellation() {
    streamed_joint_roundtrip(7);
}
#[test]
fn cancellation_before_primary_write_records_supersession_and_stop() {
    streamed_joint_roundtrip(9);
}
#[test]
fn session_expiry_records_verified_stop_and_session_ended_terminal() {
    streamed_joint_roundtrip(10);
}
#[test]
fn session_expiry_uses_latest_renewed_deadline() {
    streamed_joint_roundtrip(11);
}
#[test]
fn session_expiry_retains_late_stop_ack_after_unverified_terminal() {
    streamed_joint_roundtrip(12);
}
#[test]
fn session_expiry_adopts_stop_with_earlier_observation_timeout() {
    streamed_joint_roundtrip(13);
}
#[test]
fn session_expiry_retains_primary_rejected_at_physical_dispatch() {
    streamed_joint_roundtrip(14);
}
fn new_streamed_joint(
    mode: u8,
) -> (
    std::path::PathBuf,
    SimJoint,
    JointExecution,
    kinetra_platform::process::EpisodeRecordingTask,
) {
    use kinetra_platform::process::{LaneCapacity, spawn_episode_recorder};
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "kinetra-joint-worker-{}-{mode}-{nonce}.pb",
        std::process::id()
    ));
    let file = std::fs::File::options()
        .create_new(true)
        .write(true)
        .open(&path)
        .expect("file");
    let (sink, task) = spawn_episode_recorder::<64>(
        file,
        LaneCapacity::new(64).expect("queue"),
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(2).expect("generation"),
        EpisodeId::from_u128(88),
        ExecutionId::from_u128(6),
    )
    .expect("worker");
    let f = fixture(0.025);
    let prepared = PreparedJointExecution::prepare(
        f.request,
        &f.registry,
        f.authority,
        f.state,
        time(0),
        f.config.with_stop_reservation_until(time(400)),
    )
    .expect("prepared");
    let mut device = sim();
    let mut execution = JointExecution::start_streamed(
        prepared,
        &mut device,
        EpisodeId::from_u128(88),
        EventBufferCapacity::new(64).expect("capacity"),
        PolicyId::from_u128(12),
        Box::new(sink),
    )
    .expect("streamed start");
    assert_eq!(
        execution.finish_recording(),
        Err(JointRecordingError::Incomplete)
    );
    (path, device, execution, task)
}
fn settle_streamed_joint(mode: u8, device: &mut SimJoint, execution: &mut JointExecution) {
    if mode >= 10 {
        settle_expired_joint(mode, device, execution);
        return;
    }
    if mode >= 4 {
        settle_cancelled_joint(mode, device, execution);
        return;
    }
    device.advance_to(time(0)).expect("primary write");
    if mode == 0 || mode == 3 {
        execution.route_one(device).expect("ACK");
    }
    device.advance_to(time(100)).expect("holding deadline");
    execution.supervise(device).expect("Stop admitted");
    assert_eq!(
        execution.finish_recording(),
        Err(JointRecordingError::Incomplete)
    );
    device.advance_to(time(100)).expect("Stop write");
    if mode == 0 || mode == 3 {
        execution.route_one(device).expect("Stop ACK");
    }
    if mode == 0 {
        execution
            .observe(device, feedback(device, 2))
            .expect("Stop measured");
        assert_eq!(
            execution.supervise(device).expect("settled"),
            JointWatchdogStatus::Stopped
        );
    } else {
        device.advance_to(time(120)).expect("Stop deadline");
        assert_eq!(
            execution.supervise(device).expect("unverified terminal"),
            JointWatchdogStatus::UnverifiedStop(JointFlightPhase::TimedOut)
        );
        let terminal = execution
            .recording()
            .expect("journal")
            .terminal_receipt()
            .expect("failed receipt");
        assert!(matches!(
            terminal.termination(),
            ExecutionTermination::Failed {
                reason: ExecutionFailureReason::FallbackFailed,
                ..
            }
        ));
        if mode == 2 {
            execution.route_one(device).expect("late primary");
            execution.route_one(device).expect("late Stop");
            assert_eq!(
                execution.recording().expect("journal").terminal_receipt(),
                Some(terminal)
            );
        }
        assert!(execution.successful_receipt(time(120)).is_err());
    }
}
fn settle_cancelled_joint(mode: u8, device: &mut SimJoint, execution: &mut JointExecution) {
    if mode == 9 {
        execution
            .cancel(
                device,
                SessionId::from_u128(44),
                CancellationReason::CallerRequested,
            )
            .expect("cancel before write");
        device
            .advance_to(time(0))
            .expect("Stop supersedes queued primary");
        execution.route_one(device).expect("primary supersession");
        execution.route_one(device).expect("Stop ACK");
        execution
            .observe(device, feedback(device, 2))
            .expect("stopping measurement");
        assert_eq!(
            execution.supervise(device).expect("settled cancellation"),
            JointWatchdogStatus::Stopped
        );
        return;
    }
    device.advance_to(time(0)).expect("primary write");
    execution.route_one(device).expect("primary ACK");
    let at = if mode == 5 {
        99
    } else if mode == 7 {
        100
    } else {
        50
    };
    device.advance_to(time(at)).expect("cancel time");
    if mode == 5 {
        execution
            .observe(device, feedback(device, 2))
            .expect("arrived");
        execution.supervise(device).expect("arrival Stop admitted");
    }
    execution
        .cancel(
            device,
            SessionId::from_u128(44),
            CancellationReason::CallerRequested,
        )
        .expect("cancel");
    assert!(
        matches!(
            execution.cause(),
            Some(JointWatchdogCause::Cancelled { .. })
        ) || mode == 7
    );
    device.advance_to(time(at)).expect("Stop write");
    execution.route_one(device).expect("Stop ACK");
    if mode == 6 {
        device.advance_to(time(70)).expect("Stop timeout");
        execution.supervise(device).expect("failed Stop terminal");
    } else {
        execution
            .observe(device, feedback(device, 3))
            .expect("stopped");
        assert_eq!(
            execution.supervise(device).expect("settled"),
            JointWatchdogStatus::Stopped
        );
    }
    let journal = execution.recording().expect("journal");
    assert_eq!(journal.failure(), None);
    let cancelled = journal.events().any(|event| {
        matches!(
            event.payload(),
            ExecutionEventPayload::CancellationRequested { .. }
        )
    });
    assert_eq!(cancelled, mode != 7);
    let termination = journal.terminal_receipt().expect("terminal").termination();
    if mode == 4 || mode == 5 {
        assert!(matches!(
            termination,
            ExecutionTermination::Cancelled {
                reason: CancellationReason::CallerRequested,
                ..
            }
        ));
    }
    assert!(execution.successful_receipt(time(at)).is_err());
}
fn streamed_joint_roundtrip(mode: u8) {
    use kinetra_platform::process::EpisodeRecordingStatus;
    let (path, mut device, mut execution, mut task) = new_streamed_joint(mode);
    settle_streamed_joint(mode, &mut device, &mut execution);
    let events = execution
        .recording()
        .expect("journal")
        .export_events()
        .expect("source");
    execution.finish_recording().expect("request seal");
    assert!(execution.finish_recording().is_err());
    let until = std::time::Instant::now() + Duration::from_secs(5);
    let count = loop {
        if let Some(count) = task.try_join().expect("worker result") {
            break count;
        }
        assert!(std::time::Instant::now() < until, "worker timeout");
        std::thread::sleep(Duration::from_millis(1));
    };
    assert_eq!(count, events.len() as u64);
    assert_eq!(task.status(), EpisodeRecordingStatus::Complete);
    let archive = kinetra_protocol::EpisodeStreamRecovery::<64>::read_from(
        &mut std::fs::File::open(&path).expect("reopen"),
    )
    .expect("recovery")
    .into_archive()
    .expect("sealed");
    std::fs::remove_file(path).expect("cleanup");
    assert_eq!(archive.events(), events);
    if mode == 4 || mode == 5 {
        reject_forged_cancellation(&archive);
        check_preserved_stop_goal(&archive, mode == 5);
    }
    if mode >= 10 {
        reject_forged_session_expiry(&archive);
    }
    let replay = CausalReplay::replay_joint_with_timing(
        archive.execution_id(),
        archive.events(),
        None,
        JointReplayConfig::new(
            flight_verifier(),
            Duration::from_millis(100),
            Duration::from_millis(20),
        )
        .expect("timing"),
    )
    .expect("causal replay");
    assert_eq!(replay.phase(), ReplayPhase::Terminal);
    assert_eq!(
        replay.conclusion(),
        if matches!(mode, 0 | 4 | 5 | 7 | 9 | 10 | 11 | 14) {
            Some(VerificationConclusion::Verified)
        } else {
            None
        }
    );
    if mode == 1 {
        let retained = execution.recording().expect("journal").events().count();
        execution
            .route_one(&mut device)
            .expect("late primary still routed");
        execution
            .route_one(&mut device)
            .expect("late Stop still routed");
        let journal = execution.recording().expect("journal");
        assert_eq!(
            journal.failure(),
            Some(JointRecordingError::Sink(
                ExecutionEventRecordingError::Closed
            ))
        );
        assert_eq!(journal.events().count(), retained);
        let fault = journal.fault_snapshot().expect("separate fault evidence");
        assert!(fault.primary().completion().is_some());
        assert!(fault.stop().expect("Stop").completion().is_some());
        assert!(journal.export_events().is_err());
        assert!(execution.successful_receipt(time(120)).is_err());
        assert_eq!(task.status(), EpisodeRecordingStatus::Complete);
        assert_eq!(
            execution
                .supervise(&mut device)
                .expect("continue supervision"),
            JointWatchdogStatus::UnverifiedStop(JointFlightPhase::TimedOut)
        );
    }
}

#[derive(Debug)]
struct ControlledSink {
    failed: std::sync::Arc<std::sync::atomic::AtomicBool>,
    episode: EpisodeId,
    reject_at: Option<u64>,
}
impl ExecutionEventSink for ControlledSink {
    fn episode_id(&self) -> EpisodeId {
        self.episode
    }
    fn execution_id(&self) -> ExecutionId {
        ExecutionId::from_u128(6)
    }
    fn is_failed(&self) -> bool {
        self.failed.load(std::sync::atomic::Ordering::Acquire)
    }
    fn try_record(
        &mut self,
        _: &ExecutionEvent,
        count: u64,
    ) -> Result<(), ExecutionEventRecordingError> {
        assert!(!self.is_failed(), "failed handoff must never be retried");
        if self.reject_at == Some(count) {
            self.failed
                .store(true, std::sync::atomic::Ordering::Release);
            Err(ExecutionEventRecordingError::Full)
        } else {
            Ok(())
        }
    }
    fn finish(self: Box<Self>, _: u64) -> Result<(), ExecutionEventRecordingError> {
        Ok(())
    }
}
#[test]
fn recording_failure_blocks_admission_or_triggers_stop_without_new_events() {
    for mode in 0..4 {
        let failed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let sink = ControlledSink {
            failed: failed.clone(),
            episode: EpisodeId::from_u128(if mode == 0 { 99 } else { 88 }),
            reject_at: match mode {
                1 => Some(2),
                3 => Some(14),
                _ => None,
            },
        };
        let f = fixture(0.025);
        let prepared = PreparedJointExecution::prepare(
            f.request,
            &f.registry,
            f.authority,
            f.state,
            time(0),
            f.config.with_stop_reservation_until(time(400)),
        )
        .expect("prepare");
        let mut device = sim();
        let result = JointExecution::start_streamed(
            prepared,
            &mut device,
            EpisodeId::from_u128(88),
            EventBufferCapacity::new(64).expect("capacity"),
            PolicyId::from_u128(12),
            Box::new(sink),
        );
        if mode < 2 {
            assert!(result.is_err());
            device.advance_to(time(0)).expect("no queued action");
            assert!(device.poll_completion().expect("poll").is_none());
            continue;
        }
        let mut execution = result.expect("start");
        let expected = if mode == 2 {
            failed.store(true, std::sync::atomic::Ordering::Release);
            ExecutionEventRecordingError::Closed
        } else {
            device.advance_to(time(0)).expect("write primary");
            execution
                .route_one(&mut device)
                .expect("ACK accepted despite sink loss");
            assert_eq!(execution.recording().expect("journal").events().count(), 14);
            ExecutionEventRecordingError::Full
        };
        assert_eq!(
            execution.recording().expect("journal").failure(),
            Some(JointRecordingError::Sink(expected))
        );
        assert!(matches!(
            execution.supervise(&mut device).expect("fault Stop"),
            JointWatchdogStatus::Stopping(_)
        ));
        assert!(
            execution
                .recording()
                .expect("journal")
                .fault_snapshot()
                .is_some()
        );
        assert!(execution.finish_recording().is_err());
        assert_eq!(
            execution
                .recording()
                .expect("journal")
                .fault_snapshot()
                .expect("frozen-log diagnostic")
                .recording_failure(),
            Some(JointRecordingError::Sink(expected))
        );
        assert!(
            execution
                .recording()
                .expect("journal")
                .export_events()
                .is_err()
        );
    }
}

fn reject_forged_cancellation(archive: &Archive) {
    let index = archive
        .events()
        .iter()
        .position(|event| {
            matches!(
                event.payload(),
                ExecutionEventPayload::CancellationRequested { .. }
            )
        })
        .expect("cancel event");
    let original = archive.events()[index];
    let ExecutionEventPayload::CancellationRequested {
        reason,
        requested_at,
        ..
    } = original.payload()
    else {
        panic!("cancel event")
    };
    for forged in [
        ExecutionEventPayload::CancellationRequested {
            reason,
            requested_at,
            disposition: CancellationDisposition::AlreadyStopping,
        },
        ExecutionEventPayload::CancellationRequested {
            reason,
            requested_at: time(100),
            disposition: CancellationDisposition::ControlledStop,
        },
        ExecutionEventPayload::CancellationRequested {
            reason: CancellationReason::Shutdown,
            requested_at,
            disposition: if let ExecutionEventPayload::CancellationRequested {
                disposition, ..
            } = original.payload()
            {
                disposition
            } else {
                panic!("cancel event")
            },
        },
    ] {
        let mut events = archive.events().to_vec();
        let recorded = if matches!(forged, ExecutionEventPayload::CancellationRequested { requested_at, .. } if requested_at == time(100))
        {
            time(100)
        } else {
            original.recorded_at()
        };
        events[index] = ExecutionEvent::new(
            original.event_id(),
            original.episode_id(),
            original.execution_id(),
            original.sequence(),
            recorded,
            forged,
        )
        .expect("well-formed forged event");
        assert!(
            CausalReplay::replay_joint_with_timing(
                archive.execution_id(),
                &events,
                None,
                JointReplayConfig::new(
                    flight_verifier(),
                    Duration::from_millis(100),
                    Duration::from_millis(20)
                )
                .expect("timing")
            )
            .is_err()
        );
    }
}

fn recorded_primary_stop() -> (SimJoint, JointExecution, JointVerifier) {
    let f = fixture(0.0);
    let verifier = flight_verifier();
    let config = JointPreparationConfig::new(
        JointSafetyRuntime::new(
            DEVICE,
            limits(),
            Duration::from_millis(150),
            SafetyRuleId::from_u128(8),
        )
        .expect("safety"),
        verifier,
        ActionId::from_u128(10),
        ActionId::from_u128(11),
        Duration::from_millis(20),
    )
    .expect("config")
    .with_stop_reservation_until(time(400));
    let prepared = PreparedJointExecution::prepare(
        f.request,
        &f.registry,
        f.authority,
        f.state,
        time(0),
        config,
    )
    .expect("prepare");
    let mut device = SimJoint::new(
        DEVICE,
        limits(),
        JointAngle::ZERO,
        time(0),
        Duration::from_millis(500),
    )
    .expect("sim");
    let execution = JointExecution::start_recorded(
        prepared,
        &mut device,
        EpisodeId::from_u128(88),
        EventBufferCapacity::new(64).expect("capacity"),
        PolicyId::from_u128(12),
    )
    .expect("start");
    (device, execution, verifier)
}
#[test]
fn fully_verified_primary_stop_settles_before_late_cancellation() {
    let (mut device, mut execution, verifier) = recorded_primary_stop();
    device.advance_to(time(0)).expect("write");
    execution.route_one(&mut device).expect("ACK");
    device.advance_to(time(99)).expect("arrival");
    let proof = execution
        .observe(&device, feedback(&device, 2))
        .expect("primary measurement");
    assert_eq!(proof.conclusion(), VerificationConclusion::Verified);
    // Completion was already physically verified inside its lease and holding
    // bounds. A later cancellation cannot replace that historical outcome.
    device
        .advance_to(time(210))
        .expect("after original completion deadline");
    assert_eq!(
        execution
            .cancel(
                &mut device,
                SessionId::from_u128(44),
                CancellationReason::CallerRequested
            )
            .expect("cancel after verification"),
        JointWatchdogStatus::Completed
    );
    assert_eq!(execution.cause(), None);
    let events = execution
        .recording()
        .expect("journal")
        .export_events()
        .expect("complete capture");
    assert!(!events.iter().any(|event| matches!(
        event.payload(),
        ExecutionEventPayload::CancellationRequested { .. }
    )));
    let timing = JointReplayConfig::new(
        verifier,
        Duration::from_millis(150),
        Duration::from_millis(20),
    )
    .expect("timing");
    assert_eq!(
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), &events, None, timing)
            .expect("completed replay")
            .phase(),
        ReplayPhase::Completed
    );
    reject_replacement_of_verified_stop(&events, timing);
    reject_backdated_completion_reception(&events, timing);
    reject_missing_control_times(&events, timing);
}
fn reject_replacement_of_verified_stop(source: &[ExecutionEvent], timing: JointReplayConfig) {
    let mut events = source.to_vec();
    let index = events.len() - 1;
    let last = events[index];
    for payload in [
        ExecutionEventPayload::JointObserved {
            state: JointState::new(
                JointObservation::new(
                    DEVICE,
                    time(100),
                    JointAngle::ZERO,
                    JointVelocity::new(0.1).expect("later motion"),
                    JointCurrent::ZERO,
                ),
                StateSourceId::from_u128(5),
                StateVersion::new(3),
                time(500),
            )
            .expect("coherent later sample"),
        },
        ExecutionEventPayload::CancellationRequested {
            reason: CancellationReason::CallerRequested,
            disposition: CancellationDisposition::ControlledStop,
            requested_at: time(99),
        },
        ExecutionEventPayload::WatchdogExpired {
            session_id: SessionId::from_u128(44),
            valid_until: time(300),
            detected_at: time(300),
            handled_at: time(300),
        },
        ExecutionEventPayload::JointHoldingDeadlineReached {
            action_id: ActionId::from_u128(10),
            deadline: time(150),
            detected_at: time(150),
        },
    ] {
        events[index] = ExecutionEvent::new(
            last.event_id(),
            last.episode_id(),
            last.execution_id(),
            last.sequence(),
            time(300),
            payload,
        )
        .expect("syntactic interruption");
        assert!(
            CausalReplay::replay_joint_with_timing(
                ExecutionId::from_u128(6),
                &events,
                None,
                timing
            )
            .is_err()
        );
    }
}

fn check_preserved_stop_goal(archive: &Archive, adopted: bool) {
    let mut events = archive.events().to_vec();
    let index = events
        .iter()
        .rposition(|event| {
            matches!(
                event.payload(),
                ExecutionEventPayload::JointObservationChecked { .. }
            )
        })
        .expect("Stop observation");
    let original = events[index];
    let ExecutionEventPayload::JointObservationChecked { state, checked_at } = original.payload()
    else {
        panic!("observation")
    };
    let observation = state.observation();
    let shifted = JointState::new(
        JointObservation::new(
            observation.device_id(),
            observation.observed_at(),
            JointAngle::new(0.5).expect("inside envelope but outside target"),
            observation.velocity(),
            observation.current(),
        ),
        state.source(),
        state.version(),
        state.valid_until(),
    )
    .expect("coherent shifted state");
    events[index] = ExecutionEvent::new(
        original.event_id(),
        original.episode_id(),
        original.execution_id(),
        original.sequence(),
        original.recorded_at(),
        ExecutionEventPayload::JointObservationChecked {
            state: shifted,
            checked_at,
        },
    )
    .expect("event");
    let replay = CausalReplay::replay_joint_with_timing(
        archive.execution_id(),
        &events,
        None,
        JointReplayConfig::new(
            flight_verifier(),
            Duration::from_millis(100),
            Duration::from_millis(20),
        )
        .expect("timing"),
    );
    if adopted {
        assert!(
            replay.is_err(),
            "adoption cannot discard the original arrival goal"
        );
    } else {
        assert_eq!(
            replay
                .expect("new cancellation Stop only requires stopping inside the envelope")
                .conclusion(),
            Some(VerificationConclusion::Verified)
        );
    }
}

fn settle_expired_joint(mode: u8, device: &mut SimJoint, execution: &mut JointExecution) {
    if mode != 14 {
        device.advance_to(time(0)).expect("primary write");
        execution.route_one(device).expect("primary ACK");
    }
    if mode == 11 {
        device.advance_to(time(50)).expect("renewal time");
        execution
            .renew(SessionId::from_u128(44), time(50), time(350))
            .expect("renewed lease");
    }
    if mode == 13 {
        device.advance_to(time(99)).expect("arrival");
        execution
            .observe(device, feedback(device, 2))
            .expect("arrival measurement");
        execution.supervise(device).expect("arrival Stop");
        device.advance_to(time(99)).expect("Stop write");
        execution.route_one(device).expect("Stop ACK");
        device.advance_to(time(100)).expect("Stop deadline");
        assert!(execution.observe(device, feedback(device, 3)).is_err());
    }
    let expired = if mode == 11 { 350 } else { 300 };
    device.advance_to(time(expired)).expect("lease expiry");
    execution
        .supervise(device)
        .expect("expired session recovery");
    assert!(
        matches!(execution.cause(), Some(JointWatchdogCause::SessionExpired { expired_at, .. }) if expired_at == time(expired))
    );
    assert!(
        execution
            .renew(SessionId::from_u128(44), time(expired), time(380))
            .is_err()
    );
    if mode != 13 {
        device.advance_to(time(expired)).expect("fault Stop write");
        if mode == 14 {
            execution
                .route_one(device)
                .expect("primary rejected by dispatch cutoff");
        }
        if mode == 12 {
            device
                .advance_to(time(expired + 20))
                .expect("missing Stop ACK deadline");
            execution
                .supervise(device)
                .expect("unverified Stop terminal");
            execution.route_one(device).expect("late Stop ACK retained");
        } else {
            execution.route_one(device).expect("Stop ACK");
            let state = JointState::new(
                device.observe().expect("observation"),
                StateSourceId::from_u128(5),
                StateVersion::new(3),
                time(500),
            )
            .expect("fresh state");
            execution.observe(device, state).expect("Stop measurement");
            assert_eq!(
                execution.supervise(device).expect("settlement"),
                JointWatchdogStatus::Stopped
            );
        }
    }
    let journal = execution.recording().expect("journal");
    assert_eq!(journal.failure(), None);
    let terminal = journal.terminal_receipt().expect("terminal").termination();
    if matches!(mode, 10 | 11 | 14) {
        assert_eq!(
            terminal,
            ExecutionTermination::Cancelled {
                reason: CancellationReason::SessionEnded,
                occurred_at: time(expired)
            }
        );
    } else {
        assert!(matches!(
            terminal,
            ExecutionTermination::Failed {
                reason: ExecutionFailureReason::FallbackFailed,
                ..
            }
        ));
    }
    assert!(execution.successful_receipt(time(expired + 20)).is_err());
}
fn reject_forged_session_expiry(archive: &Archive) {
    let index = archive
        .events()
        .iter()
        .position(|event| {
            matches!(
                event.payload(),
                ExecutionEventPayload::WatchdogExpired { .. }
            )
        })
        .expect("expiry event");
    let original = archive.events()[index];
    let ExecutionEventPayload::WatchdogExpired {
        session_id,
        valid_until,
        detected_at,
        ..
    } = original.payload()
    else {
        panic!("expiry event")
    };
    let premature = Timestamp::from_nanos(valid_until.domain(), valid_until.as_nanos() - 1);
    for (case, payload) in [
        ExecutionEventPayload::WatchdogExpired {
            session_id: SessionId::from_u128(99),
            valid_until,
            detected_at,
            handled_at: detected_at,
        },
        ExecutionEventPayload::WatchdogExpired {
            session_id,
            valid_until: time(299),
            detected_at,
            handled_at: detected_at,
        },
        ExecutionEventPayload::WatchdogExpired {
            session_id,
            valid_until,
            detected_at: premature,
            handled_at: premature,
        },
        ExecutionEventPayload::WatchdogExpired {
            session_id,
            valid_until,
            detected_at,
            handled_at: detected_at
                .checked_add(Duration::from_nanos(1))
                .expect("distinct handling"),
        },
    ]
    .into_iter()
    .enumerate()
    {
        let mut events = archive.events().to_vec();
        events[index] = ExecutionEvent::new(
            original.event_id(),
            original.episode_id(),
            original.execution_id(),
            original.sequence(),
            original
                .recorded_at()
                .checked_add(Duration::from_nanos(1))
                .expect("recording time"),
            payload,
        )
        .expect("syntactically valid forged expiry");
        let error = CausalReplay::replay_joint_with_timing(
            archive.execution_id(),
            &events,
            None,
            JointReplayConfig::new(
                flight_verifier(),
                Duration::from_millis(100),
                Duration::from_millis(20),
            )
            .expect("timing"),
        )
        .expect_err("forged expiry rejected");
        if case != 0 {
            assert!(matches!(error, ReplayError::JointTimingContract));
        }
    }
}

// Test owner reports an injected bus outcome while retaining real SimJoint Stop I/O.
struct FailingJoint {
    inner: SimJoint,
    pending: Option<JointDeviceCompletion>,
}
impl Device for FailingJoint {
    fn id(&self) -> DeviceId {
        self.inner.id()
    }
    fn health(&self) -> Health {
        self.inner.health()
    }
}
impl JointDevice for FailingJoint {
    type Error = kinetra_sim::SimJointError;
    fn execution_timestamp(&self) -> Result<Timestamp, Self::Error> {
        self.inner.execution_timestamp()
    }
    fn submit_before(
        &mut self,
        action: PermittedAction<JointAction>,
        before: Timestamp,
    ) -> Result<(), Self::Error> {
        self.inner.submit_before(action, before)
    }
    fn poll_completion(&mut self) -> Result<Option<JointDeviceCompletion>, Self::Error> {
        if let Some(completion) = self.pending.take() {
            return Ok(Some(completion));
        }
        self.inner.poll_completion()
    }
    fn observe(&self) -> Result<JointObservation, Self::Error> {
        self.inner.observe()
    }
}
fn close_owner_failure_stream(
    path: &std::path::Path,
    execution: &mut JointExecution,
    task: &mut kinetra_platform::process::EpisodeRecordingTask,
) -> Archive {
    let events = execution
        .recording()
        .expect("journal")
        .export_events()
        .expect("complete source");
    execution.finish_recording().expect("seal request");
    let until = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(count) = task.try_join().expect("file worker") {
            assert_eq!(count, events.len() as u64);
            break;
        }
        assert!(std::time::Instant::now() < until, "worker timeout");
        std::thread::sleep(Duration::from_millis(1));
    }
    let archive = kinetra_protocol::EpisodeStreamRecovery::<64>::read_from(
        &mut std::fs::File::open(path).expect("reopen"),
    )
    .expect("decode")
    .into_archive()
    .expect("sealed");
    std::fs::remove_file(path).expect("cleanup");
    assert_eq!(archive.events(), events);
    archive
}
fn replay_owner_failure(archive: &Archive) -> ReplaySummary {
    CausalReplay::replay_joint_with_timing(
        archive.execution_id(),
        archive.events(),
        None,
        JointReplayConfig::new(
            flight_verifier(),
            Duration::from_millis(100),
            Duration::from_millis(20),
        )
        .expect("timing"),
    )
    .expect("causal owner-failure recovery")
}
#[test]
fn owner_failures_roundtrip_through_real_stop_and_file_worker() {
    let reports = [
        JointDeviceFailure::Transport,
        JointDeviceFailure::Timeout,
        JointDeviceFailure::Clock,
        JointDeviceFailure::Expired,
        JointDeviceFailure::Rejected,
    ]
    .map(|reason| JointDeviceCompletion::Failed {
        action_id: ActionId::from_u128(10),
        detected_at: time(0),
        reason,
    });
    for completion in reports
        .into_iter()
        .chain([JointDeviceCompletion::Superseded {
            action_id: ActionId::from_u128(10),
            superseded_at: time(0),
        }])
    {
        for detected in [1, 100, 200, 300] {
            owner_failure_roundtrip(completion, detected);
        }
    }
}
fn owner_failure_roundtrip(completion: JointDeviceCompletion, detected: u64) {
    let (path, mut inner, mut execution, mut task) = new_streamed_joint(40);
    if matches!(completion, JointDeviceCompletion::Superseded { .. }) {
        // This test owner suppresses queued motion before any write.
        inner = sim();
    } else {
        inner.advance_to(time(0)).expect("possibly applied primary");
        inner
            .poll_completion()
            .expect("withhold successful ACK")
            .expect("ACK");
    }
    inner.advance_to(time(1)).expect("receive time");
    let mut device = FailingJoint {
        inner,
        pending: Some(completion),
    };
    execution.route_one(&mut device).expect("accepted report");
    device
        .inner
        .advance_to(time(detected))
        .expect("supervision time");
    execution.supervise(&mut device).expect("fault Stop");
    assert_eq!(
        execution.stop().expect("Stop").deadline(),
        time(detected + 20)
    );
    device.inner.advance_to(time(detected)).expect("Stop write");
    execution.route_one(&mut device).expect("Stop ACK");
    execution
        .observe(
            &device,
            JointState::new(
                device.observe().expect("feedback"),
                StateSourceId::from_u128(5),
                StateVersion::new(2),
                time(500),
            )
            .expect("fresh state"),
        )
        .expect("Stop measurement");
    assert_eq!(
        execution.supervise(&mut device).expect("settle"),
        JointWatchdogStatus::Stopped
    );
    assert!(execution.successful_receipt(time(detected)).is_err());
    let archive = close_owner_failure_stream(&path, &mut execution, &mut task);
    let replay = replay_owner_failure(&archive);
    assert_eq!(replay.phase(), ReplayPhase::Terminal);
    assert_eq!(replay.conclusion(), Some(VerificationConclusion::Verified));
    let expected = match detected {
        1 => ExecutionTermination::Failed {
            stage: ExecutionStage::Acknowledgement,
            reason: ExecutionFailureReason::DeviceFailed,
            occurred_at: time(1),
        },
        300 => ExecutionTermination::Cancelled {
            reason: CancellationReason::SessionEnded,
            occurred_at: time(300),
        },
        _ => ExecutionTermination::Failed {
            stage: ExecutionStage::Supervisor,
            reason: ExecutionFailureReason::DeadlineExceeded,
            occurred_at: time(detected),
        },
    };
    assert_eq!(replay.termination(), Some(expected));
    if detected == 1 {
        reject_forged_owner_failure(&archive);
    }
}
fn reject_forged_owner_failure(archive: &Archive) {
    let index = archive
        .events()
        .iter()
        .position(|event| {
            matches!(
                event.payload_ref(),
                ExecutionEventPayload::JointOwnerFailureDetected { .. }
            )
        })
        .expect("owner cause");
    for mutation in 0..4 {
        let mut events = archive.events().to_vec();
        let original = events[index];
        let ExecutionEventPayload::JointOwnerFailureDetected {
            mut completion,
            mut received_at,
            mut detected_at,
        } = original.payload()
        else {
            panic!("owner cause");
        };
        match mutation {
            0 => {
                completion = JointDeviceCompletion::Failed {
                    action_id: ActionId::from_u128(999),
                    detected_at: time(0),
                    reason: JointDeviceFailure::Transport,
                }
            }
            1 => received_at = time(0),
            2 => detected_at = time(100),
            _ => {
                completion = JointDeviceCompletion::Failed {
                    action_id: ActionId::from_u128(10),
                    detected_at: time(1),
                    reason: JointDeviceFailure::Rejected,
                }
            }
        }
        events[index] = ExecutionEvent::new(
            original.event_id(),
            original.episode_id(),
            original.execution_id(),
            original.sequence(),
            if mutation == 2 {
                time(100)
            } else {
                original.recorded_at()
            },
            ExecutionEventPayload::JointOwnerFailureDetected {
                completion,
                received_at,
                detected_at,
            },
        )
        .expect("structural event");
        let error = CausalReplay::replay_joint_with_timing(
            archive.execution_id(),
            &events[..=index],
            None,
            JointReplayConfig::new(
                flight_verifier(),
                Duration::from_millis(100),
                Duration::from_millis(20),
            )
            .expect("timing"),
        )
        .expect_err("forged owner cause");
        assert!(
            matches!(
                (&error, mutation),
                (ReplayError::JointTimingContract, 2)
                    | (ReplayError::JointCommandContract, 0 | 1 | 3)
            ),
            "mutation {mutation}: {error:?}"
        );
    }
}
#[test]
fn failed_arrival_stop_is_adopted_without_retry_and_seals_unverified() {
    for detected in [99, 100, 300] {
        failed_arrival_stop_roundtrip(detected);
    }
}
fn failed_arrival_stop_roundtrip(detected: u64) {
    let (path, mut inner, mut execution, mut task) = new_streamed_joint(41);
    inner.advance_to(time(0)).expect("primary write");
    execution.route_one(&mut inner).expect("primary ACK");
    inner.advance_to(time(99)).expect("arrival");
    execution
        .observe(&inner, feedback(&inner, 2))
        .expect("arrival measurement");
    execution.supervise(&mut inner).expect("normal Stop");
    inner.advance_to(time(99)).expect("possibly applied Stop");
    inner.poll_completion().expect("withhold ACK").expect("ACK");
    let mut device = FailingJoint {
        inner,
        pending: Some(JointDeviceCompletion::Failed {
            action_id: ActionId::from_u128(11),
            detected_at: time(99),
            reason: JointDeviceFailure::Transport,
        }),
    };
    execution.route_one(&mut device).expect("Stop failure");
    device
        .inner
        .advance_to(time(detected))
        .expect("later first supervision");
    assert_eq!(
        execution.supervise(&mut device).expect("adopt failed Stop"),
        JointWatchdogStatus::UnverifiedStop(JointFlightPhase::Failed)
    );
    assert_eq!(execution.stop().expect("same Stop").deadline(), time(100));
    assert_eq!(
        execution.stop().expect("same Stop").submitted_at(),
        time(99)
    );
    let archive = close_owner_failure_stream(&path, &mut execution, &mut task);
    let replay = replay_owner_failure(&archive);
    assert_eq!(replay.phase(), ReplayPhase::Terminal);
    assert_eq!(replay.conclusion(), None);
    assert_eq!(
        replay.termination(),
        Some(ExecutionTermination::Failed {
            stage: ExecutionStage::Acknowledgement,
            reason: ExecutionFailureReason::FallbackFailed,
            occurred_at: time(99),
        })
    );
}

#[test]
fn owner_failure_stop_timeout_retains_late_ack_without_physical_success() {
    let (path, mut inner, mut execution, mut task) = new_streamed_joint(42);
    inner.advance_to(time(0)).expect("possibly applied primary");
    inner.poll_completion().expect("withhold ACK").expect("ACK");
    inner.advance_to(time(1)).expect("receive time");
    let mut device = FailingJoint {
        inner,
        pending: Some(JointDeviceCompletion::Failed {
            action_id: ActionId::from_u128(10),
            detected_at: time(0),
            reason: JointDeviceFailure::Transport,
        }),
    };
    execution.route_one(&mut device).expect("failure");
    execution.supervise(&mut device).expect("reserved Stop");
    device.inner.advance_to(time(1)).expect("Stop write");
    device
        .inner
        .advance_to(time(21))
        .expect("exclusive Stop deadline");
    assert_eq!(
        execution.supervise(&mut device).expect("timeout"),
        JointWatchdogStatus::UnverifiedStop(JointFlightPhase::TimedOut)
    );
    execution.route_one(&mut device).expect("late Stop ACK");
    assert!(execution.successful_receipt(time(21)).is_err());
    let archive = close_owner_failure_stream(&path, &mut execution, &mut task);
    let replay = replay_owner_failure(&archive);
    assert_eq!(replay.phase(), ReplayPhase::Terminal);
    assert_eq!(replay.conclusion(), None);
    assert_eq!(
        replay.termination(),
        Some(ExecutionTermination::Failed {
            stage: ExecutionStage::Acknowledgement,
            reason: ExecutionFailureReason::FallbackFailed,
            occurred_at: time(21),
        })
    );
}

fn reject_backdated_completion_reception(source: &[ExecutionEvent], timing: JointReplayConfig) {
    let start = source
        .iter()
        .position(|event| {
            matches!(
                event.payload_ref(),
                ExecutionEventPayload::JointCompletionReceived { .. }
            )
        })
        .expect("reception evidence");
    let mut deferred = source.to_vec();
    for event in &mut deferred[start..] {
        *event = ExecutionEvent::new(
            event.event_id(),
            event.episode_id(),
            event.execution_id(),
            event.sequence(),
            time(200),
            event.payload(),
        )
        .expect("deferred recording");
    }
    assert!(
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), &deferred, None, timing)
            .is_ok()
    );
    for received_at in [time(100), time(200)] {
        let mut events = deferred.clone();
        let original = events[start];
        let ExecutionEventPayload::JointCompletionReceived { completion, .. } = original.payload()
        else {
            panic!("completion");
        };
        events[start] = ExecutionEvent::new(
            original.event_id(),
            original.episode_id(),
            original.execution_id(),
            original.sequence(),
            original.recorded_at(),
            ExecutionEventPayload::JointCompletionReceived {
                completion,
                received_at,
            },
        )
        .expect("late reception");
        assert!(
            CausalReplay::replay_joint_with_timing(
                ExecutionId::from_u128(6),
                &events,
                None,
                timing
            )
            .is_err(),
            "comparison cannot predate reception"
        );
    }
    for change_check in [false, true] {
        let mut events = deferred.clone();
        for event in &mut events {
            let payload = match event.payload() {
                ExecutionEventPayload::JointObservationChecked { state, .. } if change_check => {
                    ExecutionEventPayload::JointObservationChecked {
                        state,
                        checked_at: time(200),
                    }
                }
                ExecutionEventPayload::VerificationCompleted { conclusion, .. }
                    if !change_check =>
                {
                    ExecutionEventPayload::VerificationCompleted {
                        conclusion,
                        verified_at: time(98),
                    }
                }
                payload => payload,
            };
            *event = ExecutionEvent::new(
                event.event_id(),
                event.episode_id(),
                event.execution_id(),
                event.sequence(),
                event.recorded_at(),
                payload,
            )
            .expect("structural timing mutation");
        }
        assert!(
            CausalReplay::replay_joint_with_timing(
                ExecutionId::from_u128(6),
                &events,
                None,
                timing
            )
            .is_err(),
            "late check or backdated proof"
        );
    }
}

fn reject_missing_control_times(source: &[ExecutionEvent], timing: JointReplayConfig) {
    for missing_reception in [false, true] {
        let mut payloads = Vec::new();
        for event in source {
            match event.payload() {
                ExecutionEventPayload::JointCompletionReceived {
                    completion: JointDeviceCompletion::Acknowledged(ack),
                    ..
                } if missing_reception => {
                    payloads.push(ExecutionEventPayload::Dispatched {
                        action_id: ack.action_id(),
                        device_id: ack.device_id(),
                        dispatched_at: ack.dispatched_at(),
                    });
                    payloads.push(ExecutionEventPayload::Acknowledged {
                        acknowledgement: ack,
                    });
                }
                ExecutionEventPayload::JointObservationChecked { state, .. }
                    if !missing_reception =>
                {
                    payloads.push(ExecutionEventPayload::JointObserved { state });
                }
                payload => payloads.push(payload),
            }
        }
        let events = payloads
            .into_iter()
            .enumerate()
            .map(|(index, payload)| {
                ExecutionEvent::new(
                    EventId::from_u128(index as u128 + 1),
                    source[0].episode_id(),
                    source[0].execution_id(),
                    EventSequence::new(index as u64),
                    time(220),
                    payload,
                )
                .expect("legacy structural evidence")
            })
            .collect::<Vec<_>>();
        let error = CausalReplay::replay_joint_with_timing(
            ExecutionId::from_u128(6),
            &events,
            None,
            timing,
        )
        .expect_err("missing operation time");
        assert!(
            matches!(error, ReplayError::JointOutcomeContract),
            "{error:?}"
        );
    }
}

#[test]
fn historical_stop_uses_comparison_time_with_feedback_acquired_before_ack_reception() {
    let (mut device, mut execution, verifier) = recorded_primary_stop();
    device.advance_to(time(0)).expect("physical Stop write");
    device.advance_to(time(99)).expect("sensor acquisition");
    let state = feedback(&device, 2);
    device.advance_to(time(100)).expect("later ACK reception");
    execution
        .route_one(&mut device)
        .expect("timely delayed ACK");
    execution
        .observe(&device, state)
        .expect("comparison at 100, acquisition at 99");
    device
        .advance_to(time(310))
        .expect("after lease and feedback expiry");
    assert_eq!(
        execution
            .supervise(&mut device)
            .expect("historical completion"),
        JointWatchdogStatus::Completed
    );
    let events = execution
        .recording()
        .expect("journal")
        .export_events()
        .expect("complete history");
    let replay = CausalReplay::replay_joint_with_timing(
        ExecutionId::from_u128(6),
        &events,
        None,
        JointReplayConfig::new(
            verifier,
            Duration::from_millis(150),
            Duration::from_millis(20),
        )
        .expect("timing"),
    )
    .expect("qualified historical comparison");
    assert_eq!(replay.phase(), ReplayPhase::Completed);
    assert_eq!(replay.conclusion(), Some(VerificationConclusion::Verified));
}

fn timeout_execution() -> (SimJoint, JointExecution) {
    timeout_execution_target(0.8)
}
fn timeout_execution_target(target: f64) -> (SimJoint, JointExecution) {
    let f = fixture(target);
    let config = JointPreparationConfig::new(
        JointSafetyRuntime::new(
            DEVICE,
            limits(),
            Duration::from_millis(250),
            SafetyRuleId::from_u128(8),
        )
        .expect("safety"),
        flight_verifier(),
        ActionId::from_u128(10),
        ActionId::from_u128(11),
        Duration::from_millis(20),
    )
    .expect("config")
    .with_stop_reservation_until(time(400));
    let prepared = PreparedJointExecution::prepare(
        f.request,
        &f.registry,
        f.authority,
        f.state,
        time(0),
        config,
    )
    .expect("prepare");
    let mut device = sim();
    let execution = JointExecution::start_recorded(
        prepared,
        &mut device,
        EpisodeId::from_u128(88),
        EventBufferCapacity::new(64).expect("capacity"),
        PolicyId::from_u128(12),
    )
    .expect("start");
    (device, execution)
}

#[test]
fn primary_timeout_recovery_roundtrips_ack_observation_and_late_reception() {
    for mode in 0..3 {
        let (mut device, mut execution) = timeout_execution();
        device.advance_to(time(0)).expect("primary write");
        if mode == 1 {
            execution
                .route_one(&mut device)
                .expect("timely primary ACK");
        }
        device
            .advance_to(time(201))
            .expect("first timeout operation");
        if mode == 2 {
            execution
                .route_one(&mut device)
                .expect("late primary ACK retained");
        }
        device.advance_to(time(220)).expect("later supervision");
        execution
            .supervise(&mut device)
            .expect("timeout Stop admission");
        device.advance_to(time(220)).expect("Stop write");
        if mode == 0 {
            execution.route_one(&mut device).expect("late primary ACK");
        }
        execution.route_one(&mut device).expect("Stop ACK");
        let state = JointState::new(
            device.observe().expect("stopped feedback"),
            StateSourceId::from_u128(5),
            StateVersion::new(2),
            time(500),
        )
        .expect("fresh state");
        execution.observe(&device, state).expect("Stop comparison");
        assert_eq!(
            execution.supervise(&mut device).expect("settled timeout"),
            JointWatchdogStatus::Stopped
        );
        let events = execution
            .recording()
            .expect("recording")
            .export_events()
            .expect("complete timeout history");
        let config = JointReplayConfig::new(
            flight_verifier(),
            Duration::from_millis(250),
            Duration::from_millis(20),
        )
        .expect("timing");
        let replay = CausalReplay::replay_joint_with_timing(
            ExecutionId::from_u128(6),
            &events,
            None,
            config,
        )
        .expect("timeout replay");
        assert_eq!(replay.phase(), ReplayPhase::Terminal);
        assert_eq!(replay.conclusion(), Some(VerificationConclusion::Verified));
        let detected = if mode == 2 { 201 } else { 220 };
        let failed_phase = if mode == 1 {
            kinetra_core::ExecutionStage::Observation
        } else {
            kinetra_core::ExecutionStage::Acknowledgement
        };
        assert_eq!(
            replay.termination(),
            Some(kinetra_core::ExecutionTermination::Failed {
                stage: failed_phase,
                reason: kinetra_core::ExecutionFailureReason::DeadlineExceeded,
                occurred_at: time(detected)
            })
        );
        reject_primary_timeout_mutations(&events, config, mode);
        let count = events.len() as u64;
        let archive = Archive::new(
            RuntimeId::new(1).expect("runtime"),
            RuntimeGenerationId::new(1).expect("generation"),
            events,
            count,
            None,
        )
        .expect("archive");
        let mut bytes = Vec::new();
        archive.write_to(&mut bytes).expect("archive serialization");
        let restored = Archive::read_from(&mut bytes.as_slice()).expect("archive read");
        assert_eq!(
            CausalReplay::replay_joint_with_timing(
                restored.execution_id(),
                restored.events(),
                None,
                config
            )
            .expect("restored replay"),
            replay
        );
    }
}

#[test]
fn primary_timeout_retains_unverified_stop_and_late_replies() {
    for observation_timeout in [false, true] {
        let (mut device, mut execution) = timeout_execution();
        device.advance_to(time(0)).expect("primary write");
        execution.route_one(&mut device).expect("primary ACK");
        device.advance_to(time(220)).expect("primary deadline");
        execution.supervise(&mut device).expect("Stop admission");
        device.advance_to(time(220)).expect("Stop write");
        if observation_timeout {
            execution.route_one(&mut device).expect("Stop ACK");
        }
        device.advance_to(time(240)).expect("Stop deadline");
        assert_eq!(
            execution
                .supervise(&mut device)
                .expect("unverified settlement"),
            JointWatchdogStatus::UnverifiedStop(JointFlightPhase::TimedOut)
        );
        if !observation_timeout {
            execution
                .route_one(&mut device)
                .expect("late Stop ACK retained");
        }
        let events = execution
            .recording()
            .expect("journal")
            .export_events()
            .expect("complete failed Stop history");
        let replay = CausalReplay::replay_joint_with_timing(
            ExecutionId::from_u128(6),
            &events,
            None,
            JointReplayConfig::new(
                flight_verifier(),
                Duration::from_millis(250),
                Duration::from_millis(20),
            )
            .expect("timing"),
        )
        .expect("unverified Stop replay");
        assert_eq!(replay.phase(), ReplayPhase::Terminal);
        assert_eq!(replay.conclusion(), None);
        assert_eq!(
            replay.termination(),
            Some(kinetra_core::ExecutionTermination::Failed {
                stage: if observation_timeout {
                    kinetra_core::ExecutionStage::Observation
                } else {
                    kinetra_core::ExecutionStage::Acknowledgement
                },
                reason: kinetra_core::ExecutionFailureReason::FallbackFailed,
                occurred_at: time(240),
            })
        );
    }
}

fn reject_primary_timeout_mutations(
    events: &[ExecutionEvent],
    config: JointReplayConfig,
    mode: i32,
) {
    let index = events
        .iter()
        .position(|event| {
            matches!(
                event.payload(),
                ExecutionEventPayload::JointCompletionDeadlineReached { .. }
            )
        })
        .expect("timeout cause");
    for mutation in 0..5 {
        let mut changed = events.to_vec();
        let source = events[index];
        let ExecutionEventPayload::JointCompletionDeadlineReached {
            mut action_id,
            mut stage,
            mut deadline,
            mut detected_at,
            mut supervised_at,
        } = source.payload()
        else {
            panic!("timeout cause")
        };
        match mutation {
            0 => action_id = ActionId::from_u128(11),
            1 => {
                stage = if mode == 1 {
                    kinetra_core::ExecutionStage::Acknowledgement
                } else {
                    kinetra_core::ExecutionStage::Observation
                }
            }
            2 => deadline = time(199),
            3 => {
                detected_at = time(202);
                if mode != 2 {
                    continue;
                }
            }
            _ => supervised_at = time(300),
        }
        changed[index] = ExecutionEvent::new(
            source.event_id(),
            source.episode_id(),
            source.execution_id(),
            source.sequence(),
            time(300),
            ExecutionEventPayload::JointCompletionDeadlineReached {
                action_id,
                stage,
                deadline,
                detected_at,
                supervised_at,
            },
        )
        .expect("structural timeout mutation");
        assert!(
            CausalReplay::replay_joint_with_timing(
                ExecutionId::from_u128(6),
                &changed[..=index],
                None,
                config
            )
            .is_err(),
            "timeout mutation {mutation}, mode {mode}"
        );
    }
}

#[test]
fn primary_timeout_adopts_existing_arrival_stop_without_extending_deadline() {
    for stop_ack in [false, true] {
        let (mut device, mut execution) = timeout_execution_target(0.003);
        device.advance_to(time(0)).expect("primary write");
        execution.route_one(&mut device).expect("primary ACK");
        device.advance_to(time(190)).expect("arrival comparison");
        let state = JointState::new(
            device.observe().expect("actual arrival feedback"),
            StateSourceId::from_u128(5),
            StateVersion::new(2),
            time(500),
        )
        .expect("state");
        execution
            .observe(&device, state)
            .expect("arrival comparison");
        execution.supervise(&mut device).expect("arrival Stop");
        device.advance_to(time(190)).expect("Stop write");
        if stop_ack {
            execution.route_one(&mut device).expect("Stop ACK");
        }
        device
            .advance_to(time(200))
            .expect("primary timeout takes precedence");
        assert_eq!(
            execution
                .supervise(&mut device)
                .expect("adopt existing Stop"),
            JointWatchdogStatus::UnverifiedStop(JointFlightPhase::TimedOut)
        );
        if !stop_ack {
            execution.route_one(&mut device).expect("late Stop reply");
        }
        let events = execution
            .recording()
            .expect("journal")
            .export_events()
            .expect("adopted timeout history");
        assert!(events.iter().any(|e| matches!(e.payload(), ExecutionEventPayload::JointFaultStopBound { submitted_at, complete_before, .. } if submitted_at == time(190) && complete_before == time(200))));
        let replay = CausalReplay::replay_joint_with_timing(
            ExecutionId::from_u128(6),
            &events,
            None,
            JointReplayConfig::new(
                flight_verifier(),
                Duration::from_millis(250),
                Duration::from_millis(20),
            )
            .expect("timing"),
        )
        .expect("adopted timeout replay");
        assert_eq!(replay.conclusion(), None);
        assert_eq!(replay.phase(), ReplayPhase::Terminal);
    }
}

#[test]
fn arrival_stop_timeout_is_first_cause_and_retains_original_deadline() {
    for mode in 0..4 {
        let (inner, mut execution) = timeout_execution_target(0.0015);
        let mut device = FailingJoint {
            inner,
            pending: None,
        };
        device.inner.advance_to(time(0)).expect("primary write");
        execution.route_one(&mut device).expect("primary ACK");
        device.inner.advance_to(time(100)).expect("arrival");
        let feedback = JointState::new(
            device.observe().expect("measured arrival"),
            StateSourceId::from_u128(5),
            StateVersion::new(2),
            time(500),
        )
        .expect("feedback");
        execution
            .observe(&device, feedback)
            .expect("arrival comparison");
        execution
            .supervise(&mut device)
            .expect("arrival Stop admission");
        device.inner.advance_to(time(100)).expect("Stop write");
        if mode == 1 {
            execution.route_one(&mut device).expect("timely Stop ACK");
        }
        if mode >= 2 {
            if mode == 3 {
                device
                    .inner
                    .poll_completion()
                    .expect("withhold actual Stop ACK");
                device.pending = Some(JointDeviceCompletion::Failed {
                    action_id: ActionId::from_u128(11),
                    detected_at: time(100),
                    reason: JointDeviceFailure::Transport,
                });
            }
            device
                .inner
                .advance_to(time(121))
                .expect("late ACK reception");
            execution.route_one(&mut device).expect("late ACK retained");
        }
        device
            .inner
            .advance_to(time(150))
            .expect("later supervision");
        assert_eq!(
            execution.supervise(&mut device).expect("arrival timeout"),
            JointWatchdogStatus::UnverifiedStop(JointFlightPhase::TimedOut)
        );
        if mode == 0 {
            execution
                .route_one(&mut device)
                .expect("late Stop ACK after settlement");
        }
        let events = execution
            .recording()
            .expect("journal")
            .export_events()
            .expect("complete arrival timeout history");
        let timing = JointReplayConfig::new(
            flight_verifier(),
            Duration::from_millis(250),
            Duration::from_millis(20),
        )
        .expect("timing");
        let replay = CausalReplay::replay_joint_with_timing(
            ExecutionId::from_u128(6),
            &events,
            None,
            timing,
        )
        .expect("arrival timeout replay");
        assert_eq!(replay.phase(), ReplayPhase::Terminal);
        assert_eq!(replay.conclusion(), None);
        reject_arrival_timeout_mutations(&events, timing, mode);
        let archive = Archive::new(
            RuntimeId::new(1).expect("runtime"),
            RuntimeGenerationId::new(1).expect("generation"),
            events.clone(),
            events.len() as u64,
            None,
        )
        .expect("archive");
        let restored = Archive::decode(&archive.encode().expect("encode")).expect("decode");
        assert_eq!(
            CausalReplay::replay_joint_with_timing(
                restored.execution_id(),
                restored.events(),
                None,
                timing
            )
            .expect("restored replay"),
            replay
        );
    }
}

fn reject_arrival_timeout_mutations(
    events: &[ExecutionEvent],
    timing: JointReplayConfig,
    mode: i32,
) {
    let cause = events
        .iter()
        .position(|e| {
            matches!(
                e.payload(),
                ExecutionEventPayload::JointCompletionDeadlineReached { .. }
            )
        })
        .expect("cause");
    let source = events[cause];
    let ExecutionEventPayload::JointCompletionDeadlineReached {
        action_id,
        stage,
        deadline,
        detected_at,
        supervised_at,
    } = source.payload()
    else {
        panic!("cause")
    };
    assert_eq!(action_id, ActionId::from_u128(11));
    assert_eq!(deadline, time(120));
    assert_eq!(supervised_at, time(150));
    assert_eq!(detected_at, time(if mode >= 2 { 121 } else { 150 }));
    for mutation in 0..3 {
        let mut changed = events[..=cause].to_vec();
        let payload = ExecutionEventPayload::JointCompletionDeadlineReached {
            action_id: if mutation == 0 {
                ActionId::from_u128(10)
            } else {
                action_id
            },
            stage,
            deadline: if mutation == 1 { time(119) } else { deadline },
            detected_at,
            supervised_at: if mutation == 2 {
                time(200)
            } else {
                supervised_at
            },
        };
        changed[cause] = ExecutionEvent::new(
            source.event_id(),
            source.episode_id(),
            source.execution_id(),
            source.sequence(),
            time(200),
            payload,
        )
        .expect("mutation");
        assert!(
            CausalReplay::replay_joint_with_timing(
                ExecutionId::from_u128(6),
                &changed,
                None,
                timing
            )
            .is_err(),
            "mode {mode}, mutation {mutation}"
        );
    }
}

#[test]
fn higher_priority_fault_adopts_stop_after_late_ack_or_failure() {
    for cause in 0..3 {
        for failed in [false, true] {
            higher_priority_late_stop(cause, failed);
        }
    }
}
fn higher_priority_late_stop(cause: u8, failed: bool) {
    let (inner, mut execution) = if cause == 0 {
        started(64)
    } else {
        timeout_execution_target(0.0015)
    };
    let mut device = FailingJoint {
        inner,
        pending: None,
    };
    device.inner.advance_to(time(0)).expect("primary write");
    execution.route_one(&mut device).expect("primary ACK");
    let arrival = if cause == 0 { 99 } else { 100 };
    let received = if cause == 0 { 101 } else { 121 };
    device.inner.advance_to(time(arrival)).expect("arrival");
    let feedback = JointState::new(
        device.observe().expect("actual arrival"),
        StateSourceId::from_u128(5),
        StateVersion::new(2),
        time(500),
    )
    .expect("feedback");
    execution
        .observe(&device, feedback)
        .expect("arrival comparison");
    execution.supervise(&mut device).expect("arrival Stop");
    device.inner.advance_to(time(arrival)).expect("Stop write");
    if failed {
        device.inner.poll_completion().expect("withhold ACK");
        device.pending = Some(JointDeviceCompletion::Failed {
            action_id: ActionId::from_u128(11),
            detected_at: time(arrival),
            reason: JointDeviceFailure::Transport,
        });
    }
    device
        .inner
        .advance_to(time(received))
        .expect("late reception");
    execution.route_one(&mut device).expect("retain late reply");
    device
        .inner
        .advance_to(time(match cause {
            0 => 110,
            1 => 200,
            _ => 300,
        }))
        .expect("higher priority supervision");
    assert_eq!(
        execution.supervise(&mut device).expect("adopt Stop"),
        JointWatchdogStatus::UnverifiedStop(JointFlightPhase::TimedOut)
    );
    let events = execution
        .recording()
        .expect("journal")
        .export_events()
        .expect("complete history");
    let config = JointReplayConfig::new(
        flight_verifier(),
        Duration::from_millis(if cause == 0 { 100 } else { 250 }),
        Duration::from_millis(20),
    )
    .expect("timing");
    check_higher_priority_evidence(&events, cause, arrival, config);
    let replay =
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), &events, None, config)
            .expect("higher priority adopted Stop replay");
    assert_eq!(replay.phase(), ReplayPhase::Terminal);
    assert_eq!(replay.conclusion(), None);
    assert_eq!(
        replay.termination(),
        Some(kinetra_core::ExecutionTermination::Failed {
            stage: kinetra_core::ExecutionStage::Acknowledgement,
            reason: kinetra_core::ExecutionFailureReason::FallbackFailed,
            occurred_at: time(received),
        })
    );
    let archive = Archive::new(
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(1).expect("generation"),
        events.clone(),
        events.len() as u64,
        None,
    )
    .expect("archive");
    let restored = Archive::decode(&archive.encode().expect("encode")).expect("decode");
    assert_eq!(
        CausalReplay::replay_joint_with_timing(
            restored.execution_id(),
            restored.events(),
            None,
            config
        )
        .expect("restored replay"),
        replay
    );
}

fn check_higher_priority_evidence(
    events: &[ExecutionEvent],
    cause: u8,
    arrival: u64,
    config: JointReplayConfig,
) {
    assert!(events.iter().any(|event| match (cause, event.payload()) {
        (
            0,
            ExecutionEventPayload::JointHoldingDeadlineReached {
                action_id,
                deadline,
                ..
            },
        ) => action_id == ActionId::from_u128(10) && deadline == time(100),
        (1, ExecutionEventPayload::JointCompletionDeadlineReached { action_id, .. }) =>
            action_id == ActionId::from_u128(10),
        (
            2,
            ExecutionEventPayload::WatchdogExpired {
                session_id,
                valid_until,
                ..
            },
        ) => session_id == SessionId::from_u128(44) && valid_until == time(300),
        _ => false,
    }));
    assert!(events.iter().any(|event| matches!(event.payload(), ExecutionEventPayload::JointFaultStopBound { submitted_at, complete_before, .. }
        if submitted_at == time(arrival) && complete_before == time(if cause == 0 {100} else {120}))));
    let reply = events
        .iter()
        .find(|event| match event.payload() {
            ExecutionEventPayload::JointCompletionReceived {
                completion: JointDeviceCompletion::Acknowledged(ack),
                ..
            } => ack.action_id() == ActionId::from_u128(11),
            ExecutionEventPayload::JointCompletionReceived {
                completion: JointDeviceCompletion::Failed { action_id, .. },
                ..
            } => action_id == ActionId::from_u128(11),
            _ => false,
        })
        .expect("retained Stop reply");
    let last = events.last().expect("terminal");
    let sequence = last.sequence().checked_next().expect("sequence");
    let ExecutionEventPayload::JointCompletionReceived { completion, .. } = reply.payload() else {
        panic!("reply")
    };
    let duplicate = ExecutionEvent::new(
        EventId::from_u128(u128::from(sequence.get()) + 1),
        last.episode_id(),
        last.execution_id(),
        sequence,
        last.recorded_at(),
        ExecutionEventPayload::JointCompletionReceived {
            completion,
            received_at: last.recorded_at(),
        },
    )
    .expect("duplicate structural evidence");
    let mut changed = events.to_vec();
    changed.push(duplicate);
    let duplicate_result =
        CausalReplay::replay_joint_with_timing(last.execution_id(), &changed, None, config);
    assert!(
        matches!(duplicate_result, Err(ReplayError::JointCommandContract)),
        "duplicate result: {duplicate_result:?}"
    );
    let index = events
        .iter()
        .position(|event| {
            matches!(
                event.payload(),
                ExecutionEventPayload::DeadlineExceeded { .. }
            )
        })
        .expect("Stop timeout");
    let source = events[index];
    let ExecutionEventPayload::DeadlineExceeded {
        deadline_at,
        detected_at,
        ..
    } = source.payload()
    else {
        panic!("Stop timeout")
    };
    changed = events[..=index].to_vec();
    changed[index] = ExecutionEvent::new(
        source.event_id(),
        source.episode_id(),
        source.execution_id(),
        source.sequence(),
        source.recorded_at(),
        ExecutionEventPayload::DeadlineExceeded {
            stage: kinetra_core::ExecutionStage::Observation,
            deadline_at,
            detected_at,
        },
    )
    .expect("changed stage");
    assert!(matches!(
        CausalReplay::replay_joint_with_timing(last.execution_id(), &changed, None, config),
        Err(ReplayError::JointTimingContract)
    ));
}

#[test]
fn adopted_observation_timeout_requires_actual_ack_reception_evidence() {
    for cause in 0..3 {
        let (source, timing) = timely_stop_ack_timeout_history(cause);
        let baseline =
            CausalReplay::replay_joint_with_timing(source[0].execution_id(), &source, None, timing)
                .expect("baseline");
        let source = source
            .iter()
            .map(|event| {
                ExecutionEvent::new(
                    event.event_id(),
                    event.episode_id(),
                    event.execution_id(),
                    event.sequence(),
                    time(300),
                    event.payload(),
                )
                .expect("delayed capture")
            })
            .collect::<Vec<_>>();
        assert_eq!(
            CausalReplay::replay_joint_with_timing(source[0].execution_id(), &source, None, timing)
                .expect("timely operation, delayed capture"),
            baseline
        );
        let mut rewritten = Vec::new();
        for event in &source {
            match event.payload() {
                ExecutionEventPayload::JointCompletionReceived {
                    completion: JointDeviceCompletion::Acknowledged(ack),
                    ..
                } if ack.action_id() == ActionId::from_u128(11) => {
                    rewritten.push((
                        event.recorded_at(),
                        ExecutionEventPayload::Dispatched {
                            action_id: ack.action_id(),
                            device_id: ack.device_id(),
                            dispatched_at: ack.dispatched_at(),
                        },
                    ));
                    rewritten.push((
                        event.recorded_at(),
                        ExecutionEventPayload::Acknowledged {
                            acknowledgement: ack,
                        },
                    ));
                }
                payload => rewritten.push((event.recorded_at(), payload)),
            }
        }
        let events = rewritten
            .into_iter()
            .enumerate()
            .map(|(index, (recorded, payload))| {
                ExecutionEvent::new(
                    EventId::from_u128(index as u128 + 1),
                    source[0].episode_id(),
                    source[0].execution_id(),
                    EventSequence::new(index as u64),
                    recorded,
                    payload,
                )
                .expect("legacy structural evidence")
            })
            .collect::<Vec<_>>();
        let archive = Archive::new(
            RuntimeId::new(1).expect("runtime"),
            RuntimeGenerationId::new(1).expect("generation"),
            events.clone(),
            events.len() as u64,
            None,
        )
        .expect("legacy structure");
        let restored =
            Archive::decode(&archive.encode().expect("legacy encode")).expect("legacy decode");
        assert_eq!(restored.events(), events.as_slice());
        assert!(
            matches!(
                CausalReplay::replay_joint_with_timing(
                    restored.execution_id(),
                    restored.events(),
                    None,
                    timing
                ),
                Err(ReplayError::JointTimingContract)
            ),
            "missing reception for cause {cause}"
        );
    }
}

fn timely_stop_ack_timeout_history(cause: u8) -> (Vec<ExecutionEvent>, JointReplayConfig) {
    let (mut device, mut execution) = if cause == 0 {
        started(64)
    } else {
        timeout_execution_target(0.0015)
    };
    device.advance_to(time(0)).expect("primary write");
    execution.route_one(&mut device).expect("primary ACK");
    let arrival = if cause == 0 { 99 } else { 100 };
    device.advance_to(time(arrival)).expect("arrival");
    let feedback = JointState::new(
        device.observe().expect("actual arrival"),
        StateSourceId::from_u128(5),
        StateVersion::new(2),
        time(500),
    )
    .expect("feedback");
    execution
        .observe(&device, feedback)
        .expect("arrival comparison");
    execution.supervise(&mut device).expect("arrival Stop");
    device.advance_to(time(arrival)).expect("Stop write");
    execution.route_one(&mut device).expect("timely Stop ACK");
    device
        .advance_to(time(match cause {
            0 => 110,
            1 => 200,
            _ => 300,
        }))
        .expect("supervision");
    assert_eq!(
        execution.supervise(&mut device).expect("adopt Stop"),
        JointWatchdogStatus::UnverifiedStop(JointFlightPhase::TimedOut)
    );
    let events = execution
        .recording()
        .expect("journal")
        .export_events()
        .expect("complete history");
    let timing = JointReplayConfig::new(
        flight_verifier(),
        Duration::from_millis(if cause == 0 { 100 } else { 250 }),
        Duration::from_millis(20),
    )
    .expect("timing");
    let replay =
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), &events, None, timing)
            .expect("source observation timeout");
    assert_eq!(replay.phase(), ReplayPhase::Terminal);
    assert_eq!(replay.conclusion(), None);
    assert_eq!(
        replay.termination(),
        Some(kinetra_core::ExecutionTermination::Failed {
            stage: kinetra_core::ExecutionStage::Observation,
            reason: kinetra_core::ExecutionFailureReason::FallbackFailed,
            occurred_at: time(match cause {
                0 => 110,
                1 => 200,
                _ => 300,
            }),
        })
    );
    (events, timing)
}

struct RefusingStopJoint {
    inner: SimJoint,
    refusals: usize,
    accept_stop: bool,
    clock_calls: Cell<usize>,
    entry_sample: Cell<Option<(usize, Timestamp)>>,
    pending: Option<JointDeviceCompletion>,
    fail_clock_after_refusal: bool,
}
impl Device for RefusingStopJoint {
    fn id(&self) -> DeviceId {
        self.inner.id()
    }
    fn health(&self) -> Health {
        self.inner.health()
    }
}
impl JointDevice for RefusingStopJoint {
    type Error = kinetra_sim::SimJointError;
    fn execution_timestamp(&self) -> Result<Timestamp, Self::Error> {
        let call = self.clock_calls.get() + 1;
        self.clock_calls.set(call);
        if let Some((index, at)) = self.entry_sample.get() {
            if index == call {
                return Ok(at);
            }
        }
        if self.refusals > 0 && self.fail_clock_after_refusal {
            return Err(kinetra_sim::SimJointError::ClockDomain);
        }
        self.inner.execution_timestamp()
    }
    fn submit_before(
        &mut self,
        action: PermittedAction<JointAction>,
        before: Timestamp,
    ) -> Result<(), Self::Error> {
        if *action.action() == JointAction::Stop {
            let entry = self
                .entry_sample
                .get()
                .filter(|(index, _)| *index == self.clock_calls.get())
                .map_or(self.inner.execution_timestamp()?, |(_, at)| at);
            if self.accept_stop {
                self.inner.advance_to(entry)?;
                return self.inner.submit_before(action, before);
            }
            self.refusals += 1;
            let returned = entry
                .checked_add(Duration::from_millis(3))
                .expect("test time");
            self.inner.advance_to(returned)?;
            return Err(kinetra_sim::SimJointError::ClockDomain);
        }
        self.inner.submit_before(action, before)
    }
    fn poll_completion(&mut self) -> Result<Option<JointDeviceCompletion>, Self::Error> {
        if let Some(completion) = self.pending.take() {
            // Replace the simulator result with an uncertain transport outcome.
            let _ = self.inner.poll_completion()?;
            return Ok(Some(completion));
        }
        self.inner.poll_completion()
    }
    fn observe(&self) -> Result<JointObservation, Self::Error> {
        self.inner.observe()
    }
}

#[test]
fn refused_fault_stop_archives_first_cause_and_never_claims_stopping() {
    for mode in 0..5 {
        let (inner, mut execution) = if mode == 3 {
            timeout_execution()
        } else {
            started(64)
        };
        let mut device = RefusingStopJoint {
            inner,
            refusals: 0,
            accept_stop: false,
            clock_calls: Cell::new(0),
            entry_sample: Cell::new(None),
            pending: None,
            fail_clock_after_refusal: false,
        };
        let detected = match mode {
            0 => 100,
            2 => 300,
            3 => 200,
            _ => 10,
        };
        device.inner.advance_to(time(detected)).expect("cause time");
        if mode == 4 {
            device.pending = Some(JointDeviceCompletion::Failed {
                action_id: ActionId::from_u128(10),
                detected_at: time(0),
                reason: JointDeviceFailure::Transport,
            });
            execution.route_one(&mut device).expect("owner failure");
        }
        let result = if mode == 1 {
            execution.cancel(
                &mut device,
                SessionId::from_u128(44),
                CancellationReason::CallerRequested,
            )
        } else {
            execution.supervise(&mut device)
        };
        assert!(matches!(
            result,
            Err(JointWatchdogError::Submission(
                JointSubmissionError::OwnerAdmission { .. }
            ))
        ));
        assert_eq!(execution.status(), JointWatchdogStatus::StopRejected);
        let first_cause = execution.cause().expect("immutable cause");
        let (events, config, before) = check_refusal_history(&execution, detected, mode);
        reject_refusal_mutations(&events, config, detected);
        check_refusal_tail(&mut execution, &mut device, config, &before, detected);
        assert!(execution.supervise(&mut device).is_err());
        assert_eq!(device.refusals, 1);
        assert_eq!(execution.cause(), Some(first_cause));
        assert!(execution.successful_receipt(time(detected + 3)).is_err());
    }
}

fn check_refusal_history(
    execution: &JointExecution,
    detected: u64,
    mode: u8,
) -> (Vec<ExecutionEvent>, JointReplayConfig, ReplaySummary) {
    let journal = execution.recording().expect("recording");
    assert_eq!(journal.failure(), None);
    let snapshot = journal.fault_snapshot().expect("snapshot");
    assert!(snapshot.stop().is_none());
    assert_eq!(
        snapshot.stop_admission_observed_at(),
        Some(time(detected + 3))
    );
    let events = journal.export_events().expect("complete refusal history");
    assert!(events.iter().any(|e| matches!(e.payload_ref(),
        ExecutionEventPayload::JointStopAdmissionRejected { primary_action_id, stop_action_id,
            attempted_at, complete_before, observed_at }
            if *primary_action_id == ActionId::from_u128(10)
                && *stop_action_id == ActionId::from_u128(11)
                && *attempted_at == time(detected) && *complete_before == time(detected + 20)
                && *observed_at == time(detected + 3)
    )));
    assert!(!events.iter().any(|e| matches!(
        e.payload_ref(),
        ExecutionEventPayload::JointFaultStopBound { .. }
            | ExecutionEventPayload::FallbackVerified { .. }
    )));
    assert_eq!(
        journal.terminal_receipt().expect("terminal").termination(),
        ExecutionTermination::Failed {
            stage: ExecutionStage::Supervisor,
            reason: ExecutionFailureReason::FallbackFailed,
            occurred_at: time(detected + 3)
        }
    );
    let config = JointReplayConfig::new(
        flight_verifier(),
        Duration::from_millis(if mode == 3 { 250 } else { 100 }),
        Duration::from_millis(20),
    )
    .expect("timing");
    let before =
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), &events, None, config)
            .expect("refusal replay");
    assert_eq!(before.phase(), ReplayPhase::Terminal);
    assert_eq!(before.conclusion(), None);
    let archive = Archive::new(
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(1).expect("generation"),
        events.clone(),
        events.len() as u64,
        None,
    )
    .expect("archive");
    let restored = Archive::decode(&archive.encode().expect("encode")).expect("decode");
    assert_eq!(
        before,
        CausalReplay::replay_joint_with_timing(
            restored.execution_id(),
            restored.events(),
            None,
            config
        )
        .expect("restored replay")
    );
    (events, config, before)
}

fn reject_refusal_mutations(events: &[ExecutionEvent], config: JointReplayConfig, detected: u64) {
    for change in 0..3 {
        let mut changed = events.to_vec();
        let index = changed
            .iter()
            .position(|e| {
                matches!(
                    e.payload_ref(),
                    ExecutionEventPayload::JointStopAdmissionRejected { .. }
                )
            })
            .expect("refusal");
        let event = changed[index];
        let ExecutionEventPayload::JointStopAdmissionRejected {
            primary_action_id,
            stop_action_id,
            attempted_at,
            complete_before,
            observed_at,
        } = event.payload()
        else {
            panic!("refusal");
        };
        let payload = ExecutionEventPayload::JointStopAdmissionRejected {
            primary_action_id,
            stop_action_id: if change == 0 {
                ActionId::from_u128(99)
            } else {
                stop_action_id
            },
            attempted_at: if change == 1 {
                time(detected - 1)
            } else {
                attempted_at
            },
            complete_before: if change == 2 {
                time(detected + 21)
            } else {
                complete_before
            },
            observed_at,
        };
        changed[index] = ExecutionEvent::new(
            event.event_id(),
            event.episode_id(),
            event.execution_id(),
            event.sequence(),
            event.recorded_at(),
            payload,
        )
        .expect("structurally valid mutation");
        assert!(
            CausalReplay::replay_joint_with_timing(event.execution_id(), &changed, None, config)
                .is_err()
        );
    }
}

fn check_refusal_tail(
    execution: &mut JointExecution,
    device: &mut RefusingStopJoint,
    config: JointReplayConfig,
    before: &ReplaySummary,
    detected: u64,
) {
    // Delayed primary ACK remains observable after the failure terminal.
    execution
        .route_one(device)
        .expect("late primary completion");
    let after = execution
        .recording()
        .expect("recording")
        .export_events()
        .expect("terminal tail");
    assert_eq!(
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), &after, None, config)
            .expect("late replay")
            .termination(),
        before.termination()
    );
    let tail_archive = Archive::new(
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(1).expect("generation"),
        after.clone(),
        after.len() as u64,
        None,
    )
    .expect("refusal tail archive");
    let tail_restored =
        Archive::decode(&tail_archive.encode().expect("tail encode")).expect("tail decode");
    assert_eq!(
        CausalReplay::replay_joint_with_timing(
            tail_restored.execution_id(),
            tail_restored.events(),
            None,
            config
        )
        .expect("tail replay")
        .termination(),
        before.termination()
    );
    let last = after.last().expect("tail");
    let next = last.sequence().checked_next().expect("sequence");
    let fake_ack = DeviceDispatchAck::new(
        DEVICE,
        ExecutionId::from_u128(6),
        IntentId::from_u128(7),
        ActionId::from_u128(11),
        time(detected),
        time(detected + 3),
    )
    .expect("structural ACK");
    let mut fake = after.clone();
    fake.push(
        ExecutionEvent::new(
            EventId::from_u128(u128::from(next.get()) + 1),
            last.episode_id(),
            last.execution_id(),
            next,
            last.recorded_at(),
            ExecutionEventPayload::JointCompletionReceived {
                completion: JointDeviceCompletion::Acknowledged(fake_ack),
                received_at: last.recorded_at(),
            },
        )
        .expect("unaccepted Stop ACK"),
    );
    assert!(
        CausalReplay::replay_joint_with_timing(last.execution_id(), &fake, None, config).is_err(),
        "refused Stop cannot acquire completion evidence"
    );
}

#[test]
fn refusal_without_post_return_clock_cannot_export_a_terminal_history() {
    let (inner, mut execution) = started(64);
    let mut device = RefusingStopJoint {
        inner,
        refusals: 0,
        accept_stop: false,
        clock_calls: Cell::new(0),
        entry_sample: Cell::new(None),
        pending: None,
        fail_clock_after_refusal: true,
    };
    device.inner.advance_to(time(100)).expect("holding");
    assert!(execution.supervise(&mut device).is_err());
    let journal = execution.recording().expect("journal");
    let snapshot = journal.fault_snapshot().expect("fixed diagnostic");
    assert!(snapshot.stop_admission_failure().is_some());
    assert!(snapshot.stop_admission_observed_at().is_none());
    assert!(snapshot.stop().is_none());
    assert_eq!(journal.failure(), Some(JointRecordingError::FaultPath));
    assert!(journal.export_events().is_err());
    assert!(!journal.events().any(|e| matches!(
        e.payload_ref(),
        ExecutionEventPayload::JointStopAdmissionRejected { .. }
            | ExecutionEventPayload::Terminal { .. }
    )));
}

#[test]
fn refused_stop_failure_seals_through_bounded_file_worker() {
    let (path, inner, mut execution, mut task) = new_streamed_joint(100);
    let mut device = RefusingStopJoint {
        inner,
        refusals: 0,
        accept_stop: false,
        clock_calls: Cell::new(0),
        entry_sample: Cell::new(None),
        pending: None,
        fail_clock_after_refusal: false,
    };
    device.inner.advance_to(time(100)).expect("holding");
    assert!(execution.supervise(&mut device).is_err());
    assert_eq!(execution.status(), JointWatchdogStatus::StopRejected);
    execution.route_one(&mut device).expect("late primary");
    let archive = close_owner_failure_stream(&path, &mut execution, &mut task);
    let report = replay_owner_failure(&archive);
    assert_eq!(report.phase(), ReplayPhase::Terminal);
    assert_eq!(report.conclusion(), None);
    assert_eq!(
        report.termination(),
        Some(ExecutionTermination::Failed {
            stage: ExecutionStage::Supervisor,
            reason: ExecutionFailureReason::FallbackFailed,
            occurred_at: time(103),
        })
    );
    assert_eq!(device.refusals, 1);
    assert!(execution.successful_receipt(time(103)).is_err());
}

#[test]
fn arrival_refusal_cannot_be_relabelled_as_a_later_fault_stop_attempt() {
    let (inner, mut execution) = timeout_execution_target(0.0015);
    let mut device = RefusingStopJoint {
        inner,
        refusals: 0,
        accept_stop: false,
        clock_calls: Cell::new(0),
        entry_sample: Cell::new(None),
        pending: None,
        fail_clock_after_refusal: false,
    };
    device.inner.advance_to(time(0)).expect("primary write");
    execution.route_one(&mut device).expect("primary ACK");
    device.inner.advance_to(time(100)).expect("arrival");
    execution
        .observe(&device, feedback(&device.inner, 2))
        .expect("arrival feedback");
    assert!(execution.supervise(&mut device).is_err());
    let first_cause = JointWatchdogCause::ArrivalStopAdmissionRejected {
        action_id: ActionId::from_u128(11),
        selected_at: time(100),
    };
    assert_eq!(execution.cause(), Some(first_cause));
    assert_eq!(execution.status(), JointWatchdogStatus::StopRejected);
    assert!(
        execution
            .cancel(
                &mut device,
                SessionId::from_u128(44),
                CancellationReason::CallerRequested
            )
            .is_err()
    );
    let journal = execution.recording().expect("journal");
    assert_eq!(journal.failure(), None);
    assert!(journal.export_events().is_ok());
    assert!(
        journal
            .fault_snapshot()
            .expect("later cause")
            .stop()
            .is_none()
    );
    assert!(!journal.events().any(|e| matches!(
        e.payload_ref(),
        ExecutionEventPayload::JointStopAdmissionRejected { .. }
            | ExecutionEventPayload::CancellationRequested { .. }
    )));
    assert_eq!(device.refusals, 1);
    assert_eq!(execution.cause(), Some(first_cause));
}

#[test]
fn normal_arrival_refusal_roundtrips_without_deadline_extension_or_physical_success() {
    for mode in 0..3 {
        let (inner, mut execution) = if mode == 2 {
            started(64)
        } else {
            timeout_execution_target(0.0015)
        };
        let mut device = RefusingStopJoint {
            inner,
            refusals: 0,
            accept_stop: false,
            clock_calls: Cell::new(0),
            entry_sample: Cell::new(None),
            pending: None,
            fail_clock_after_refusal: false,
        };
        let selected = if mode == 2 { 99 } else { 100 };
        device.inner.advance_to(time(0)).expect("primary write");
        execution.route_one(&mut device).expect("primary ACK");
        device.inner.advance_to(time(selected)).expect("arrival");
        execution
            .observe(&device, feedback(&device.inner, 2))
            .expect("arrival comparison");
        let attempted = if mode == 1 { 105 } else { selected };
        if mode == 1 {
            device
                .entry_sample
                .set(Some((device.clock_calls.get() + 2, time(attempted))));
        }
        assert!(execution.supervise(&mut device).is_err());
        let cause = JointWatchdogCause::ArrivalStopAdmissionRejected {
            action_id: ActionId::from_u128(11),
            selected_at: time(selected),
        };
        assert_eq!(execution.cause(), Some(cause));
        assert_eq!(execution.status(), JointWatchdogStatus::StopRejected);
        assert!(execution.stop().is_none());
        let journal = execution.recording().expect("journal");
        let events = journal.export_events().expect("complete arrival refusal");
        let deadline = if mode == 2 { 100 } else { 120 };
        assert!(events.iter().any(|e| matches!(e.payload_ref(),
            ExecutionEventPayload::JointArrivalStopAdmissionRejected {
                selected_at, attempted_at, complete_before, observed_at, .. }
                if *selected_at == time(selected) && *attempted_at == time(attempted)
                    && *complete_before == time(deadline) && *observed_at == time(attempted + 3))));
        let config = JointReplayConfig::new(
            flight_verifier(),
            Duration::from_millis(if mode == 2 { 100 } else { 250 }),
            Duration::from_millis(20),
        )
        .expect("timing");
        check_arrival_refusal_archive(&events, config, attempted + 3);
        reject_arrival_refusal_mutations(&events, config);
        let before = CausalReplay::replay_joint_with_timing(
            ExecutionId::from_u128(6),
            &events,
            None,
            config,
        )
        .expect("refusal replay");
        check_refusal_tail(&mut execution, &mut device, config, &before, selected);
        device.inner.advance_to(time(350)).expect("later expiry");
        assert!(execution.supervise(&mut device).is_err());
        assert!(
            execution
                .cancel(
                    &mut device,
                    SessionId::from_u128(44),
                    CancellationReason::CallerRequested
                )
                .is_err()
        );
        assert_eq!(execution.cause(), Some(cause));
        assert_eq!(device.refusals, 1);
        assert_eq!(
            execution
                .recording()
                .expect("journal")
                .export_events()
                .expect("unchanged history"),
            events
        );
        assert!(execution.successful_receipt(time(350)).is_err());
    }
}

fn check_arrival_refusal_archive(
    events: &[ExecutionEvent],
    config: JointReplayConfig,
    observed: u64,
) {
    let before =
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), events, None, config)
            .expect("arrival refusal replay");
    assert_eq!(before.phase(), ReplayPhase::Terminal);
    assert_eq!(before.conclusion(), None);
    assert_eq!(
        before.termination(),
        Some(ExecutionTermination::Failed {
            stage: ExecutionStage::Supervisor,
            reason: ExecutionFailureReason::FallbackFailed,
            occurred_at: time(observed),
        })
    );
    let archive = Archive::new(
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(1).expect("generation"),
        events.to_vec(),
        events.len() as u64,
        None,
    )
    .expect("archive");
    let restored = Archive::decode(&archive.encode().expect("encode")).expect("decode");
    assert_eq!(
        before,
        CausalReplay::replay_joint_with_timing(
            restored.execution_id(),
            restored.events(),
            None,
            config
        )
        .expect("restored refusal")
    );
    let delayed: Vec<_> = events
        .iter()
        .map(|event| {
            ExecutionEvent::new(
                event.event_id(),
                event.episode_id(),
                event.execution_id(),
                event.sequence(),
                time(350),
                event.payload(),
            )
            .expect("delayed capture")
        })
        .collect();
    assert_eq!(
        before,
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), &delayed, None, config)
            .expect("capture time cannot change actual decision evidence")
    );
}

fn reject_arrival_refusal_mutations(events: &[ExecutionEvent], config: JointReplayConfig) {
    for mode in 0..5 {
        let mut changed = events.to_vec();
        for event in &mut changed {
            let payload = match (mode, event.payload()) {
                (
                    0..=2,
                    ExecutionEventPayload::JointArrivalStopAdmissionRejected {
                        primary_action_id,
                        stop_action_id,
                        selected_at,
                        attempted_at,
                        complete_before,
                        observed_at,
                    },
                ) => ExecutionEventPayload::JointArrivalStopAdmissionRejected {
                    primary_action_id,
                    stop_action_id: if mode == 0 {
                        ActionId::from_u128(99)
                    } else {
                        stop_action_id
                    },
                    selected_at: if mode == 1 {
                        time(selected_at.as_nanos() / 1_000_000 - 1)
                    } else {
                        selected_at
                    },
                    attempted_at,
                    complete_before: if mode == 2 {
                        complete_before
                            .checked_add(Duration::from_millis(1))
                            .expect("time")
                    } else {
                        complete_before
                    },
                    observed_at,
                },
                (
                    4,
                    ExecutionEventPayload::JointArrivalStopAdmissionRejected {
                        primary_action_id,
                        stop_action_id,
                        attempted_at,
                        complete_before,
                        observed_at,
                        ..
                    },
                ) => ExecutionEventPayload::JointStopAdmissionRejected {
                    primary_action_id,
                    stop_action_id,
                    attempted_at,
                    complete_before,
                    observed_at,
                },
                (3, ExecutionEventPayload::JointObservationChecked { state, .. }) => {
                    ExecutionEventPayload::JointObserved { state }
                }
                _ => continue,
            };
            *event = ExecutionEvent::new(
                event.event_id(),
                event.episode_id(),
                event.execution_id(),
                event.sequence(),
                event.recorded_at(),
                payload,
            )
            .expect("structurally valid mutation");
        }
        assert!(
            CausalReplay::replay_joint_with_timing(
                ExecutionId::from_u128(6),
                &changed,
                None,
                config
            )
            .is_err()
        );
    }
}

#[test]
fn arrival_refusal_with_missing_post_return_time_cannot_export_terminal_evidence() {
    let (inner, mut execution) = timeout_execution_target(0.0015);
    let mut device = RefusingStopJoint {
        inner,
        refusals: 0,
        accept_stop: false,
        clock_calls: Cell::new(0),
        entry_sample: Cell::new(None),
        pending: None,
        fail_clock_after_refusal: true,
    };
    device.inner.advance_to(time(0)).expect("primary write");
    execution.route_one(&mut device).expect("primary ACK");
    device.inner.advance_to(time(100)).expect("arrival");
    execution
        .observe(&device, feedback(&device.inner, 2))
        .expect("comparison");
    assert!(execution.supervise(&mut device).is_err());
    assert!(matches!(
        execution.cause(),
        Some(JointWatchdogCause::ArrivalStopAdmissionRejected { .. })
    ));
    let journal = execution.recording().expect("journal");
    assert_eq!(journal.failure(), Some(JointRecordingError::FaultPath));
    assert!(journal.export_events().is_err());
    assert!(
        journal
            .fault_snapshot()
            .expect("fixed cause")
            .stop_admission_observed_at()
            .is_none()
    );
    assert!(!journal.events().any(|e| matches!(
        e.payload_ref(),
        ExecutionEventPayload::JointArrivalStopAdmissionRejected { .. }
            | ExecutionEventPayload::Terminal { .. }
    )));
}

#[test]
fn normal_arrival_refusal_seals_through_bounded_file_worker() {
    let (path, inner, mut execution, mut task) = new_streamed_joint(101);
    let mut device = RefusingStopJoint {
        inner,
        refusals: 0,
        accept_stop: false,
        clock_calls: Cell::new(0),
        entry_sample: Cell::new(None),
        pending: None,
        fail_clock_after_refusal: false,
    };
    device.inner.advance_to(time(0)).expect("primary write");
    execution.route_one(&mut device).expect("primary ACK");
    device.inner.advance_to(time(99)).expect("arrival");
    execution
        .observe(&device, feedback(&device.inner, 2))
        .expect("comparison");
    assert!(execution.supervise(&mut device).is_err());
    let archive = close_owner_failure_stream(&path, &mut execution, &mut task);
    check_arrival_refusal_archive(
        archive.events(),
        JointReplayConfig::new(
            flight_verifier(),
            Duration::from_millis(100),
            Duration::from_millis(20),
        )
        .expect("timing"),
        102,
    );
    assert_eq!(device.refusals, 1);
}

#[test]
fn accepted_arrival_stop_preserves_decision_budget_when_entry_is_delayed() {
    let (inner, mut execution) = timeout_execution_target(0.0015);
    let mut device = RefusingStopJoint {
        inner,
        refusals: 0,
        accept_stop: true,
        clock_calls: Cell::new(0),
        entry_sample: Cell::new(None),
        pending: None,
        fail_clock_after_refusal: false,
    };
    device.inner.advance_to(time(0)).expect("primary write");
    execution.route_one(&mut device).expect("primary ACK");
    device.inner.advance_to(time(100)).expect("arrival");
    execution
        .observe(&device, feedback(&device.inner, 2))
        .expect("arrival comparison");
    device
        .entry_sample
        .set(Some((device.clock_calls.get() + 2, time(105))));
    execution.supervise(&mut device).expect("accepted Stop");
    assert_eq!(execution.stop().expect("Stop").submitted_at(), time(105));
    assert_eq!(execution.stop().expect("Stop").deadline(), time(120));
    device.inner.advance_to(time(105)).expect("Stop write");
    execution.route_one(&mut device).expect("Stop ACK");
    execution
        .observe(&device, feedback(&device.inner, 3))
        .expect("measured Stop");
    assert_eq!(
        execution.supervise(&mut device).expect("settled"),
        JointWatchdogStatus::Completed
    );
    assert!(execution.successful_receipt(time(105)).is_ok());
    let events = execution
        .recording()
        .expect("journal")
        .export_events()
        .expect("complete");
    let config = JointReplayConfig::new(
        flight_verifier(),
        Duration::from_millis(250),
        Duration::from_millis(20),
    )
    .expect("timing");
    let report =
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), &events, None, config)
            .expect("valid delayed entry must replay original decision budget");
    assert_eq!(report.phase(), ReplayPhase::Completed);
    assert_eq!(report.conclusion(), Some(VerificationConclusion::Verified));
    check_admitted_arrival_archive(&events, config);
    reject_admitted_arrival_mutations(&events, config);
}

fn check_admitted_arrival_archive(events: &[ExecutionEvent], config: JointReplayConfig) {
    let source =
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), events, None, config)
            .expect("source replay");
    let archive = Archive::new(
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(1).expect("generation"),
        events.to_vec(),
        events.len() as u64,
        None,
    )
    .expect("archive");
    let restored = Archive::decode(&archive.encode().expect("encode")).expect("decode");
    assert_eq!(
        source,
        CausalReplay::replay_joint_with_timing(
            restored.execution_id(),
            restored.events(),
            None,
            config
        )
        .expect("restored replay")
    );
    let delayed: Vec<_> = events
        .iter()
        .map(|e| {
            ExecutionEvent::new(
                e.event_id(),
                e.episode_id(),
                e.execution_id(),
                e.sequence(),
                time(350),
                e.payload(),
            )
            .expect("delayed capture")
        })
        .collect();
    assert_eq!(
        source,
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), &delayed, None, config)
            .expect("recording envelope is not a decision time")
    );
}

fn reject_admitted_arrival_mutations(events: &[ExecutionEvent], config: JointReplayConfig) {
    for mode in 0..4 {
        let mut changed = events.to_vec();
        for event in &mut changed {
            let ExecutionEventPayload::JointArrivalStopAdmitted {
                primary_action_id,
                stop_action_id,
                selected_at,
                submitted_at,
                complete_before,
            } = event.payload()
            else {
                continue;
            };
            let payload = if mode == 3 {
                ExecutionEventPayload::JointArrivalStopSubmitted {
                    primary_action_id,
                    stop_action_id,
                    submitted_at,
                    complete_before,
                }
            } else {
                ExecutionEventPayload::JointArrivalStopAdmitted {
                    primary_action_id,
                    stop_action_id,
                    selected_at: if mode == 0 { time(99) } else { selected_at },
                    submitted_at,
                    complete_before: if mode == 1 {
                        time(125)
                    } else if mode == 2 {
                        time(119)
                    } else {
                        complete_before
                    },
                }
            };
            *event = ExecutionEvent::new(
                event.event_id(),
                event.episode_id(),
                event.execution_id(),
                event.sequence(),
                event.recorded_at(),
                payload,
            )
            .expect("structural mutation");
        }
        assert!(
            CausalReplay::replay_joint_with_timing(
                ExecutionId::from_u128(6),
                &changed,
                None,
                config
            )
            .is_err()
        );
    }
}

#[test]
fn delayed_arrival_stop_is_adopted_without_changing_its_original_deadline() {
    let (inner, mut execution) = timeout_execution_target(0.0015);
    let mut device = RefusingStopJoint {
        inner,
        refusals: 0,
        accept_stop: true,
        clock_calls: Cell::new(0),
        entry_sample: Cell::new(None),
        pending: None,
        fail_clock_after_refusal: false,
    };
    device.inner.advance_to(time(0)).expect("primary write");
    execution.route_one(&mut device).expect("primary ACK");
    device.inner.advance_to(time(100)).expect("arrival");
    execution
        .observe(&device, feedback(&device.inner, 2))
        .expect("arrival comparison");
    device
        .entry_sample
        .set(Some((device.clock_calls.get() + 2, time(105))));
    execution.supervise(&mut device).expect("Stop accepted");
    device.inner.advance_to(time(105)).expect("Stop write");
    device.inner.advance_to(time(110)).expect("cancel");
    execution
        .cancel(
            &mut device,
            SessionId::from_u128(44),
            CancellationReason::CallerRequested,
        )
        .expect("adopt");
    assert_eq!(
        execution.stop().expect("same Stop").submitted_at(),
        time(105)
    );
    assert_eq!(execution.stop().expect("same Stop").deadline(), time(120));
    execution.route_one(&mut device).expect("timely Stop ACK");
    execution
        .observe(&device, feedback(&device.inner, 3))
        .expect("measured target Stop");
    assert_eq!(
        execution.supervise(&mut device).expect("stopped"),
        JointWatchdogStatus::Stopped
    );
    assert!(execution.successful_receipt(time(110)).is_err());
    let events = execution
        .recording()
        .expect("journal")
        .export_events()
        .expect("complete");
    let config = JointReplayConfig::new(
        flight_verifier(),
        Duration::from_millis(250),
        Duration::from_millis(20),
    )
    .expect("config");
    check_admitted_arrival_archive(&events, config);
    let report =
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), &events, None, config)
            .expect("replay");
    assert_eq!(report.phase(), ReplayPhase::Terminal);
    assert_eq!(report.conclusion(), Some(VerificationConclusion::Verified));
    assert_eq!(
        report.termination(),
        Some(ExecutionTermination::Cancelled {
            reason: CancellationReason::CallerRequested,
            occurred_at: time(110),
        })
    );
}

#[test]
fn clipped_arrival_deadline_remains_qualified_with_delayed_entry_and_legacy_record() {
    let (inner, mut execution) = started(64);
    let mut device = RefusingStopJoint {
        inner,
        refusals: 0,
        accept_stop: true,
        clock_calls: Cell::new(0),
        entry_sample: Cell::new(None),
        pending: None,
        fail_clock_after_refusal: false,
    };
    device.inner.advance_to(time(0)).expect("primary write");
    execution.route_one(&mut device).expect("primary ACK");
    device.inner.advance_to(time(99)).expect("arrival");
    execution
        .observe(&device, feedback(&device.inner, 2))
        .expect("arrival comparison");
    let entry = time(99)
        .checked_add(Duration::from_micros(500))
        .expect("entry");
    device
        .entry_sample
        .set(Some((device.clock_calls.get() + 2, entry)));
    execution.supervise(&mut device).expect("admitted");
    assert_eq!(execution.stop().expect("Stop").deadline(), time(100));
    device.inner.advance_to(entry).expect("Stop write");
    execution.route_one(&mut device).expect("ACK");
    execution
        .observe(&device, feedback(&device.inner, 3))
        .expect("Stop proof");
    assert_eq!(
        execution.supervise(&mut device).expect("settled"),
        JointWatchdogStatus::Completed
    );
    let events = execution
        .recording()
        .expect("journal")
        .export_events()
        .expect("complete");
    let config = JointReplayConfig::new(
        flight_verifier(),
        Duration::from_millis(100),
        Duration::from_millis(20),
    )
    .expect("config");
    check_admitted_arrival_archive(&events, config);
    let legacy: Vec<_> = events
        .iter()
        .map(|event| {
            let payload = match event.payload() {
                ExecutionEventPayload::JointArrivalStopAdmitted {
                    primary_action_id,
                    stop_action_id,
                    submitted_at,
                    complete_before,
                    ..
                } => ExecutionEventPayload::JointArrivalStopSubmitted {
                    primary_action_id,
                    stop_action_id,
                    submitted_at,
                    complete_before,
                },
                payload => payload,
            };
            ExecutionEvent::new(
                event.event_id(),
                event.episode_id(),
                event.execution_id(),
                event.sequence(),
                event.recorded_at(),
                payload,
            )
            .expect("legacy structural event")
        })
        .collect();
    assert_eq!(
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), &legacy, None, config)
            .expect("deadline is invariant over the possible decision interval")
            .conclusion(),
        Some(VerificationConclusion::Verified)
    );
}

fn retained_sink_execution(
    capacity: usize,
    closed: bool,
    reject_at: u64,
) -> (SimJoint, JointExecution) {
    let failed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let sink = ControlledSink {
        failed: failed.clone(),
        episode: EpisodeId::from_u128(88),
        reject_at: (!closed).then_some(reject_at),
    };
    let f = fixture(0.025);
    let prepared = PreparedJointExecution::prepare(
        f.request,
        &f.registry,
        f.authority,
        f.state,
        time(0),
        f.config.with_stop_reservation_until(time(400)),
    )
    .expect("prepare");
    let mut device = sim();
    let mut execution = JointExecution::start_streamed_retaining_local(
        prepared,
        &mut device,
        EpisodeId::from_u128(88),
        EventBufferCapacity::new(capacity).expect("capacity"),
        PolicyId::from_u128(12),
        Box::new(sink),
    )
    .expect("retained start");
    device.advance_to(time(0)).expect("primary write");
    execution.route_one(&mut device).expect("primary ACK");
    if closed {
        failed.store(true, std::sync::atomic::Ordering::Release);
    }
    (device, execution)
}

fn check_degraded_capture(execution: &JointExecution) -> Vec<ExecutionEvent> {
    let journal = execution.recording().expect("journal");
    assert!(
        journal.export_events().is_err(),
        "ordinary export retains failure"
    );
    let capture = journal
        .export_degraded_capture()
        .expect("complete local source");
    assert_eq!(
        journal.failure(),
        Some(JointRecordingError::Sink(capture.handoff_failure()))
    );
    let events = capture.events().to_vec();
    let config = JointReplayConfig::new(
        flight_verifier(),
        Duration::from_millis(100),
        Duration::from_millis(20),
    )
    .expect("timing");
    let before =
        CausalReplay::replay_joint_with_timing(ExecutionId::from_u128(6), &events, None, config)
            .expect("local causal qualification");
    assert_eq!(before.phase(), ReplayPhase::Terminal);
    assert_eq!(
        before.termination(),
        journal
            .terminal_receipt()
            .map(ExecutionTerminalReceipt::termination)
    );
    let archive = Archive::new(
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(1).expect("generation"),
        events.clone(),
        events.len() as u64,
        None,
    )
    .expect("local-source archive");
    let mut encoded = Vec::new();
    archive.write_to(&mut encoded).expect("encode");
    let decoded = Archive::read_from(&mut &encoded[..]).expect("decode");
    assert_eq!(decoded.events(), &events);
    assert_eq!(
        CausalReplay::replay_joint_with_timing(
            decoded.execution_id(),
            decoded.events(),
            None,
            config
        )
        .expect("decoded replay"),
        before
    );
    events
}

#[test]
fn sink_failure_retains_complete_local_stop_history_without_sealing_failed_stream() {
    for (closed, at) in [(false, 50), (true, 50), (false, 100)] {
        let (mut device, mut execution) = retained_sink_execution(64, closed, 14);
        device.advance_to(time(at)).expect("detect loss");
        assert!(matches!(
            execution.supervise(&mut device).expect("Stop"),
            JointWatchdogStatus::Stopping(_)
        ));
        assert!(
            execution
                .recording()
                .expect("journal")
                .export_degraded_capture()
                .is_err()
        );
        device.advance_to(time(at)).expect("Stop write");
        execution.route_one(&mut device).expect("Stop ACK");
        execution
            .observe(&device, feedback(&device, 2))
            .expect("stationary proof");
        assert_eq!(
            execution.supervise(&mut device).expect("settled"),
            JointWatchdogStatus::Stopped
        );
        assert!(execution.successful_receipt(time(at)).is_err());
        assert!(execution.finish_recording().is_err());
        let events = check_degraded_capture(&execution);
        let receipt = execution
            .recording()
            .expect("journal")
            .terminal_receipt()
            .expect("failed task");
        assert_eq!(
            receipt.termination(),
            ExecutionTermination::Failed {
                stage: if at == 100 {
                    ExecutionStage::Supervisor
                } else {
                    ExecutionStage::Recording
                },
                reason: if at == 100 {
                    ExecutionFailureReason::DeadlineExceeded
                } else {
                    ExecutionFailureReason::RecordingDegraded
                },
                occurred_at: time(at),
            }
        );
        assert_eq!(
            events
                .iter()
                .filter(|e| e.kind() == ExecutionEventKind::RecordingDegraded)
                .count(),
            usize::from(at == 50)
        );
        assert_eq!(device.poll_completion().expect("no retry"), None);
    }
}

#[test]
fn retained_sink_history_records_exact_stop_timeout_stage() {
    for acknowledged in [false, true] {
        let (mut device, mut execution) = retained_sink_execution(64, false, 14);
        device.advance_to(time(50)).expect("loss detected");
        execution.supervise(&mut device).expect("Stop admitted");
        if acknowledged {
            device.advance_to(time(50)).expect("Stop write");
            execution.route_one(&mut device).expect("Stop ACK");
        }
        device.advance_to(time(70)).expect("Stop deadline");
        assert_eq!(
            execution.supervise(&mut device).expect("timeout"),
            JointWatchdogStatus::UnverifiedStop(JointFlightPhase::TimedOut)
        );
        let events = check_degraded_capture(&execution);
        let stage = if acknowledged {
            ExecutionStage::Observation
        } else {
            ExecutionStage::Acknowledgement
        };
        assert!(events.iter().any(|e| matches!(e.payload(), ExecutionEventPayload::DeadlineExceeded {
            stage: s, deadline_at, detected_at } if s == stage && deadline_at == time(70) && detected_at == time(70))));
        assert_eq!(
            execution
                .recording()
                .expect("journal")
                .terminal_receipt()
                .expect("terminal")
                .termination(),
            ExecutionTermination::Failed {
                stage,
                reason: ExecutionFailureReason::FallbackFailed,
                occurred_at: time(70)
            }
        );
        assert!(execution.successful_receipt(time(70)).is_err());
    }
}

#[test]
fn local_overflow_after_sink_failure_never_exports_a_complete_degraded_history() {
    let (mut device, mut execution) = retained_sink_execution(21, false, 14);
    for version in 2..=10 {
        execution
            .observe(&device, feedback(&device, version))
            .expect("accepted comparison");
    }
    device.advance_to(time(50)).expect("safety cadence");
    execution
        .supervise(&mut device)
        .expect("Stop despite capture loss");
    device.advance_to(time(50)).expect("Stop write");
    execution.route_one(&mut device).expect("ACK");
    execution
        .observe(&device, feedback(&device, 11))
        .expect("physical stopping");
    assert_eq!(
        execution.supervise(&mut device).expect("settled"),
        JointWatchdogStatus::Stopped
    );
    let journal = execution.recording().expect("journal");
    assert_eq!(
        journal.failure(),
        Some(JointRecordingError::Sink(
            ExecutionEventRecordingError::Full
        ))
    );
    assert_eq!(
        journal
            .export_degraded_capture()
            .expect_err("missing local event"),
        JointRecordingError::Recorder(RecorderError::InsufficientCapacity)
    );
    assert!(execution.successful_receipt(time(50)).is_err());
}

#[test]
fn recording_loss_adopts_arrival_stop_without_extending_its_deadline() {
    let (mut device, mut execution) = retained_sink_execution(64, false, 16);
    device.advance_to(time(99)).expect("arrival");
    execution
        .observe(&device, feedback(&device, 2))
        .expect("target comparison");
    execution.supervise(&mut device).expect("arrival Stop");
    assert_eq!(
        execution.recording().expect("journal").failure(),
        Some(JointRecordingError::Sink(
            ExecutionEventRecordingError::Full
        ))
    );
    let admitted = execution.stop().expect("admitted").command_evidence();
    assert_eq!(execution.stop().expect("Stop").deadline(), time(100));
    execution
        .supervise(&mut device)
        .expect("recording loss selects fault");
    assert_eq!(
        execution.stop().expect("same Stop").command_evidence(),
        admitted
    );
    assert_eq!(execution.stop().expect("same budget").deadline(), time(100));
    device.advance_to(time(99)).expect("Stop write");
    execution.route_one(&mut device).expect("ACK");
    execution
        .observe(&device, feedback(&device, 3))
        .expect("target stopped");
    assert_eq!(
        execution.supervise(&mut device).expect("settled"),
        JointWatchdogStatus::Stopped
    );
    let events = check_degraded_capture(&execution);
    reject_degradation_history_tampering(&events);
    assert!(execution.successful_receipt(time(99)).is_err());
    assert_eq!(device.poll_completion().expect("no second Stop"), None);
}

fn reject_degradation_history_tampering(events: &[ExecutionEvent]) {
    let config = JointReplayConfig::new(
        flight_verifier(),
        Duration::from_millis(100),
        Duration::from_millis(20),
    )
    .expect("timing");
    for mode in 0..5 {
        let mut changed = events.to_vec();
        let index = changed
            .iter()
            .position(|e| match mode {
                0 | 1 => e.kind() == ExecutionEventKind::RecordingDegraded,
                2 | 3 => e.kind() == ExecutionEventKind::JointFaultStopBound,
                _ => e.kind() == ExecutionEventKind::Terminal,
            })
            .expect("mutation target");
        let original = changed[index];
        let payload = match mode {
            0 => ExecutionEventPayload::WatchdogHeartbeat {
                session_id: SessionId::from_u128(44),
                valid_until: time(310),
                received_at: time(99),
                applied_at: time(99),
            },
            1 => ExecutionEventPayload::RecordingDegraded {
                detected_at: time(100),
            },
            2 => {
                let ExecutionEventPayload::JointFaultStopBound {
                    primary_action_id,
                    stop_action_id,
                    submitted_at,
                    complete_before: _,
                    bound_at,
                } = original.payload()
                else {
                    panic!("binding")
                };
                ExecutionEventPayload::JointFaultStopBound {
                    primary_action_id,
                    stop_action_id,
                    submitted_at,
                    complete_before: time(101),
                    bound_at,
                }
            }
            3 => ExecutionEventPayload::RecordingDegraded {
                detected_at: time(99),
            },
            _ => ExecutionEventPayload::Terminal {
                receipt: ExecutionTerminalReceipt::new(
                    ExecutionId::from_u128(6),
                    IntentId::from_u128(7),
                    ExecutionTermination::Failed {
                        stage: ExecutionStage::Recording,
                        reason: ExecutionFailureReason::RecordingDegraded,
                        occurred_at: time(98),
                    },
                    time(99),
                )
                .expect("typed terminal"),
            },
        };
        changed[index] = ExecutionEvent::new(
            original.event_id(),
            original.episode_id(),
            original.execution_id(),
            original.sequence(),
            time(350),
            payload,
        )
        .expect("typed mutation");
        // Captures can all be delayed; physical decision and deadline facts remain exact.
        for event in &mut changed {
            *event = ExecutionEvent::new(
                event.event_id(),
                event.episode_id(),
                event.execution_id(),
                event.sequence(),
                time(350),
                event.payload(),
            )
            .expect("delayed capture");
        }
        assert!(
            CausalReplay::replay_joint_with_timing(
                ExecutionId::from_u128(6),
                &changed,
                None,
                config
            )
            .is_err(),
            "tampering mode {mode}"
        );
    }
}

#[test]
fn retained_local_mode_still_blocks_primary_when_preparation_handoff_fails() {
    for wrong_identity in [false, true] {
        let f = fixture(0.025);
        let prepared = PreparedJointExecution::prepare(
            f.request,
            &f.registry,
            f.authority,
            f.state,
            time(0),
            f.config,
        )
        .expect("prepare");
        let sink = ControlledSink {
            failed: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            episode: EpisodeId::from_u128(if wrong_identity { 99 } else { 88 }),
            reject_at: Some(2),
        };
        let mut device = sim();
        let error = JointExecution::start_streamed_retaining_local(
            prepared,
            &mut device,
            EpisodeId::from_u128(88),
            EventBufferCapacity::new(64).expect("capacity"),
            PolicyId::from_u128(12),
            Box::new(sink),
        )
        .expect_err("preparation is mandatory");
        assert!(matches!(*error, JointRecordedStartError::Recording { .. }));
        device.advance_to(time(0)).expect("no actuator submission");
        assert_eq!(device.poll_completion().expect("no primary"), None);
    }
}

#[test]
fn retained_recording_loss_preserves_stop_refusal_without_stopping_claim() {
    let (inner, mut execution) = retained_sink_execution(64, false, 14);
    let mut device = RefusingStopJoint {
        inner,
        refusals: 0,
        accept_stop: false,
        clock_calls: Cell::new(0),
        entry_sample: Cell::new(None),
        pending: None,
        fail_clock_after_refusal: false,
    };
    device.inner.advance_to(time(50)).expect("supervision");
    assert!(matches!(
        execution.supervise(&mut device),
        Err(JointWatchdogError::Submission(
            JointSubmissionError::OwnerAdmission { .. }
        ))
    ));
    assert!(execution.stop().is_none());
    let events = check_degraded_capture(&execution);
    assert!(events.iter().any(|e| matches!(e.payload(),
        ExecutionEventPayload::JointStopAdmissionRejected { attempted_at, complete_before,
            observed_at, .. } if attempted_at == time(50) && complete_before == time(70)
            && observed_at == time(53))));
    assert!(
        !events
            .iter()
            .any(|e| e.kind() == ExecutionEventKind::FallbackVerified)
    );
    assert!(
        execution.supervise(&mut device).is_err(),
        "unique Stop token cannot be retried"
    );
    assert_eq!(device.refusals, 1);
    assert_eq!(check_degraded_capture(&execution), events);
    assert!(execution.successful_receipt(time(53)).is_err());
    assert!(execution.finish_recording().is_err());
}

#[test]
fn offline_handoff_report_survives_file_archive_with_its_original_boundary() {
    for closed in [false, true] {
        let (mut device, mut execution) = retained_sink_execution(64, closed, 14);
        device.advance_to(time(50)).expect("degraded supervision");
        execution.supervise(&mut device).expect("Stop");
        device.advance_to(time(50)).expect("write Stop");
        execution.route_one(&mut device).expect("ACK");
        execution
            .observe(&device, feedback(&device, 2))
            .expect("stopped");
        execution.supervise(&mut device).expect("terminal");
        assert!(execution.export_degraded_capture_at(time(49)).is_err());
        let foreign = Timestamp::from_nanos(ClockDomain::monotonic(9).expect("clock"), 50_000_000);
        assert!(execution.export_degraded_capture_at(foreign).is_err());
        let report_at = device
            .execution_timestamp()
            .expect("actual offline report clock");
        let capture = execution
            .export_degraded_capture_at(report_at)
            .expect("close local source");
        assert_eq!(
            execution
                .export_degraded_capture_at(report_at)
                .expect("idempotent")
                .events(),
            capture.events()
        );
        let count = capture.events().len() as u64;
        let archive = Archive::new(
            RuntimeId::new(1).expect("runtime"),
            RuntimeGenerationId::new(1).expect("generation"),
            capture.events().to_vec(),
            count,
            None,
        )
        .expect("source");
        let path = std::env::temp_dir().join(format!(
            "kinetra-handoff-report-{}-{closed}.pb",
            std::process::id()
        ));
        archive
            .publish_new(&path, &path.with_extension("pending"))
            .expect("new file publication");
        let reopened =
            Archive::read_from(&mut std::fs::File::open(&path).expect("open")).expect("read");
        std::fs::remove_file(path).expect("cleanup");
        assert_eq!(archive.events(), reopened.events());
        let config = JointReplayConfig::new(
            flight_verifier(),
            Duration::from_millis(100),
            Duration::from_millis(20),
        )
        .expect("timing");
        let summary = CausalReplay::replay_joint_with_timing(
            reopened.execution_id(),
            reopened.events(),
            None,
            config,
        )
        .expect("causality");
        let report = summary
            .recording_handoff_failure()
            .expect("reason retained in bytes");
        assert_eq!(report.reason(), capture.handoff_failure());
        assert_eq!(
            report.first_local_sequence(),
            EventSequence::new(if closed { 14 } else { 13 })
        );
        assert_eq!(report.reported_at(), report_at);
        assert_eq!(summary.conclusion(), Some(VerificationConclusion::Verified));
        reject_offline_report_placement(capture.events(), config);
        assert!(execution.successful_receipt(report_at).is_err());
        assert!(execution.finish_recording().is_err());
    }
}

fn reject_offline_report_placement(events: &[ExecutionEvent], config: JointReplayConfig) {
    let last = events.last().expect("report");
    let original = last.payload();
    for mode in 0..3 {
        let mut changed = events.to_vec();
        if mode == 0 {
            let failure = RecordingHandoffFailure::new(
                ExecutionEventRecordingError::Full,
                EventSequence::new(0),
                time(50),
            )
            .expect("typed boundary");
            *changed.last_mut().expect("report") = ExecutionEvent::new(
                last.event_id(),
                last.episode_id(),
                last.execution_id(),
                last.sequence(),
                time(50),
                ExecutionEventPayload::JointRecordingHandoffFailed { failure },
            )
            .expect("typed report");
        } else if mode == 1 {
            let index = changed
                .iter()
                .position(|e| e.kind() == ExecutionEventKind::JointFaultStopBound)
                .expect("before terminal");
            let e = changed[index];
            changed[index] = ExecutionEvent::new(
                e.event_id(),
                e.episode_id(),
                e.execution_id(),
                e.sequence(),
                time(50),
                original,
            )
            .expect("early report");
        } else {
            changed.push(
                ExecutionEvent::new(
                    EventId::from_u128(u128::from(last.sequence().get()) + 2),
                    last.episode_id(),
                    last.execution_id(),
                    last.sequence().checked_next().expect("sequence"),
                    time(50),
                    original,
                )
                .expect("duplicate closure"),
            );
        }
        assert!(
            CausalReplay::replay_joint_with_timing(
                ExecutionId::from_u128(6),
                &changed,
                None,
                config
            )
            .is_err()
        );
    }
    assert_eq!(
        RecordingHandoffFailure::new(
            ExecutionEventRecordingError::Identity,
            EventSequence::new(13),
            time(50)
        ),
        Err(EventCreationError::InvalidRecordingHandoff)
    );
}

#[test]
fn offline_report_closes_local_capture_without_blocking_late_owner_outcomes() {
    let (mut device, mut execution) = retained_sink_execution(64, false, 14);
    device.advance_to(time(50)).expect("fault");
    execution.supervise(&mut device).expect("Stop");
    device.advance_to(time(70)).expect("timeout");
    execution
        .supervise(&mut device)
        .expect("unverified terminal");
    let capture = execution
        .export_degraded_capture_at(device.execution_timestamp().expect("report clock"))
        .expect("closed source");
    device.advance_to(time(75)).expect("later actual reception");
    execution
        .route_one(&mut device)
        .expect("late result retained by flight");
    assert_eq!(
        execution
            .recording()
            .expect("journal")
            .export_degraded_capture()
            .expect_err("after closure"),
        JointRecordingError::LocalCaptureClosed
    );
    assert_eq!(
        execution.recording().expect("journal").failure(),
        Some(JointRecordingError::Sink(
            ExecutionEventRecordingError::Full
        ))
    );
    let config = JointReplayConfig::new(
        flight_verifier(),
        Duration::from_millis(100),
        Duration::from_millis(20),
    )
    .expect("timing");
    let summary = CausalReplay::replay_joint_with_timing(
        ExecutionId::from_u128(6),
        capture.events(),
        None,
        config,
    )
    .expect("original closure stays valid");
    assert_eq!(summary.conclusion(), None);
    assert!(execution.successful_receipt(time(75)).is_err());
}

#[test]
fn handoff_report_codec_rejects_unknown_reasons_missing_time_and_future_boundary() {
    let failure = RecordingHandoffFailure::new(
        ExecutionEventRecordingError::Full,
        EventSequence::new(13),
        time(50),
    )
    .expect("report");
    let event = ExecutionEvent::new(
        EventId::from_u128(22),
        EpisodeId::from_u128(88),
        ExecutionId::from_u128(6),
        EventSequence::new(21),
        time(50),
        ExecutionEventPayload::JointRecordingHandoffFailed { failure },
    )
    .expect("typed event");
    assert_eq!(event.evidence_at(), time(50));
    assert!(
        ExecutionEvent::new(
            event.event_id(),
            event.episode_id(),
            event.execution_id(),
            event.sequence(),
            time(49),
            event.payload()
        )
        .is_err()
    );
    let original = kinetra_protocol::encode_execution_event(&event).expect("encode");
    assert_eq!(
        kinetra_protocol::decode_execution_event(original.clone()).expect("decode"),
        event
    );
    for mode in 0..5 {
        let mut changed = original.clone();
        let Some(kinetra_protocol::wire::execution_event::Payload::JointRecordingHandoffFailed(
            report,
        )) = &mut changed.payload
        else {
            panic!("report DTO")
        };
        match mode {
            0 => report.reason = 0,
            1 => report.reason = 3,
            2 => report.reason = u32::MAX,
            3 => report.reported_at = None,
            _ => report.first_local_sequence = 22,
        }
        assert!(kinetra_protocol::decode_execution_event(changed).is_err());
    }
}

#[test]
fn offline_report_cannot_hide_exhaustion_of_its_local_source_buffer() {
    let (mut device, mut execution) = retained_sink_execution(21, false, 14);
    execution
        .observe(&device, feedback(&device, 2))
        .expect("one additional primary comparison");
    device.advance_to(time(50)).expect("fault");
    execution.supervise(&mut device).expect("Stop");
    device.advance_to(time(50)).expect("Stop write");
    execution.route_one(&mut device).expect("ACK");
    execution
        .observe(&device, feedback(&device, 3))
        .expect("stationary proof");
    execution.supervise(&mut device).expect("terminal");
    assert_eq!(execution.recording().expect("journal").events().len(), 21);
    assert_eq!(
        execution
            .export_degraded_capture_at(device.execution_timestamp().expect("report clock"))
            .expect_err("no report slot"),
        JointRecordingError::Recorder(RecorderError::InsufficientCapacity)
    );
    assert!(
        execution
            .recording()
            .expect("journal")
            .export_degraded_capture()
            .is_err()
    );
    assert_eq!(
        execution.recording().expect("journal").failure(),
        Some(JointRecordingError::Sink(
            ExecutionEventRecordingError::Full
        ))
    );
}

#[test]
fn offline_report_preserves_handoff_failure_during_normal_arrival_refusal_terminal() {
    let (inner, mut execution) = retained_sink_execution(64, false, 16);
    let mut device = RefusingStopJoint {
        inner,
        refusals: 0,
        accept_stop: false,
        clock_calls: Cell::new(0),
        entry_sample: Cell::new(None),
        pending: None,
        fail_clock_after_refusal: false,
    };
    device.inner.advance_to(time(99)).expect("arrival");
    execution
        .observe(&device, feedback(&device.inner, 2))
        .expect("moving target");
    assert!(execution.supervise(&mut device).is_err());
    assert!(execution.stop().is_none());
    assert_eq!(
        execution.recording().expect("journal").failure(),
        Some(JointRecordingError::Sink(
            ExecutionEventRecordingError::Full
        ))
    );
    let capture = execution
        .export_degraded_capture_at(device.execution_timestamp().expect("actual report"))
        .expect("local refusal source");
    let events = capture.events().to_vec();
    let archive = Archive::new(
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(1).expect("generation"),
        events.clone(),
        events.len() as u64,
        None,
    )
    .expect("refusal with final diagnostic");
    let mut encoded = Vec::new();
    archive.write_to(&mut encoded).expect("encode");
    let reopened = Archive::read_from(&mut &encoded[..]).expect("decode");
    let config = JointReplayConfig::new(
        flight_verifier(),
        Duration::from_millis(100),
        Duration::from_millis(20),
    )
    .expect("timing");
    let summary = CausalReplay::replay_joint_with_timing(
        reopened.execution_id(),
        reopened.events(),
        None,
        config,
    )
    .expect("causality");
    let report = summary
        .recording_handoff_failure()
        .expect("persisted original error");
    assert_eq!(report.first_local_sequence(), EventSequence::new(15));
    assert_eq!(report.reported_at(), time(102));
    assert_eq!(summary.conclusion(), None);
    assert_eq!(device.refusals, 1);
}

fn reported_handoff_archive() -> Archive {
    reported_handoff_archive_with_sink(false)
}

fn reported_handoff_archive_with_sink(closed: bool) -> Archive {
    let (mut device, mut execution) = retained_sink_execution(64, closed, 14);
    device.advance_to(time(50)).expect("supervision");
    execution.supervise(&mut device).expect("Stop");
    device.advance_to(time(50)).expect("actual Stop");
    execution.route_one(&mut device).expect("ACK");
    execution
        .observe(&device, feedback(&device, 2))
        .expect("stopped");
    execution.supervise(&mut device).expect("terminal");
    let capture = execution
        .export_degraded_capture_at(time(50))
        .expect("report");
    Archive::new(
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(1).expect("generation"),
        capture.events().to_vec(),
        capture.events().len() as u64,
        None,
    )
    .expect("archive")
}

fn handoff_source_prefix(
    archive: &Archive,
    count: usize,
    sealed: bool,
    torn: bool,
) -> kinetra_protocol::EpisodeStreamRecovery<64> {
    let mut bytes = Vec::new();
    let mut writer = kinetra_protocol::EpisodeStreamWriter::<_, 64>::new(
        &mut bytes,
        archive.runtime_id(),
        archive.generation(),
        archive.episode_id(),
        archive.execution_id(),
    )
    .expect("header");
    for event in &archive.events()[..count] {
        writer
            .append(event, event.sequence().get() + 1)
            .expect("source event");
    }
    if sealed {
        writer.finish(count as u64).expect("footer");
    } else {
        drop(writer);
    }
    if torn {
        bytes.push(0x81);
    }
    kinetra_protocol::EpisodeStreamRecovery::read_from(&mut bytes.as_slice()).expect("prefix")
}

#[test]
fn offline_handoff_source_accepts_exact_unfinished_and_torn_prefixes_without_sealing() {
    use kinetra_protocol::EpisodeStreamStatus;
    let archive = reported_handoff_archive();
    let reopened = Archive::decode(&archive.encode().expect("encode")).expect("reopen");
    for count in [0, 5, 13] {
        for torn in [false, true] {
            let prefix = handoff_source_prefix(&archive, count, false, torn);
            assert_eq!(
                prefix.status(),
                if torn {
                    EpisodeStreamStatus::TornTail
                } else {
                    EpisodeStreamStatus::Unfinished
                }
            );
            prefix
                .validate_handoff_capture(&reopened)
                .expect("exact source prefix");
            assert!(
                prefix.into_archive().is_err(),
                "comparison never seals the original"
            );
        }
    }
    let config = JointReplayConfig::new(
        flight_verifier(),
        Duration::from_millis(100),
        Duration::from_millis(20),
    )
    .expect("timing");
    let replay = CausalReplay::replay_joint_with_timing(
        reopened.execution_id(),
        reopened.events(),
        None,
        config,
    )
    .expect("independent causality");
    assert_eq!(replay.conclusion(), Some(VerificationConclusion::Verified));
    assert!(replay.termination().is_some());
}

#[test]
fn offline_handoff_source_rejects_identity_rewrites_changed_events_and_boundary_contradictions() {
    use kinetra_protocol::HandoffCaptureError;
    let archive = reported_handoff_archive();
    let prefix = handoff_source_prefix(&archive, 13, false, false);
    for mode in 0..4 {
        let mut header = Vec::new();
        let writer = kinetra_protocol::EpisodeStreamWriter::<_, 64>::new(
            &mut header,
            RuntimeId::new(if mode == 0 { 2 } else { 1 }).expect("runtime"),
            RuntimeGenerationId::new(if mode == 1 { 2 } else { 1 }).expect("generation"),
            EpisodeId::from_u128(if mode == 2 {
                99
            } else {
                archive.episode_id().as_u128()
            }),
            ExecutionId::from_u128(if mode == 3 {
                99
            } else {
                archive.execution_id().as_u128()
            }),
        )
        .expect("foreign header");
        drop(writer);
        let foreign =
            kinetra_protocol::EpisodeStreamRecovery::<64>::read_from(&mut header.as_slice())
                .expect("foreign source");
        assert_eq!(
            foreign.validate_handoff_capture(&archive),
            Err(HandoffCaptureError::Identity)
        );
    }
    let mut events = archive.events().to_vec();
    let first = events[0];
    events[0] = ExecutionEvent::new(
        EventId::from_u128(999),
        first.episode_id(),
        first.execution_id(),
        first.sequence(),
        first.recorded_at(),
        first.payload(),
    )
    .expect("changed ID");
    let changed = Archive::new(
        archive.runtime_id(),
        archive.generation(),
        events,
        archive.events().len() as u64,
        None,
    )
    .expect("structural mutation");
    assert_eq!(
        prefix.validate_handoff_capture(&changed),
        Err(HandoffCaptureError::PrefixMismatch {
            sequence: EventSequence::FIRST
        })
    );
    let overrun = handoff_source_prefix(&archive, 14, false, false);
    assert_eq!(
        overrun.validate_handoff_capture(&archive),
        Err(HandoffCaptureError::PrefixBeyondHandoff)
    );
    let count = archive.events().len() - 1;
    let unreported = Archive::new(
        archive.runtime_id(),
        archive.generation(),
        archive.events()[..count].to_vec(),
        count as u64,
        None,
    )
    .expect("legacy unreported");
    assert_eq!(
        prefix.validate_handoff_capture(&unreported),
        Err(HandoffCaptureError::MissingReport)
    );
    let sealed = handoff_source_prefix(&unreported, count, true, false);
    assert_eq!(
        sealed.validate_handoff_capture(&archive),
        Err(HandoffCaptureError::SealedOriginal)
    );
}

/// Creates real simulator evidence for repeatable offline command qualification.
#[test]
fn handoff_command_fixture_files_preserve_source_status_and_causal_evidence() {
    let retained = std::env::var_os("KINETRA_HANDOFF_FIXTURE_DIRECTORY");
    let directory = retained.clone().map_or_else(
        || std::env::temp_dir().join(format!("kinetra-handoff-command-{}", std::process::id())),
        std::path::PathBuf::from,
    );
    std::fs::create_dir(&directory).expect("new fixture directory; never overwrite existing files");
    let archive = write_handoff_capture_files(&directory);
    for (name, count, torn, sealed) in [
        ("original.stream", 13, false, false),
        ("short.stream", 5, false, false),
        ("torn.stream", 12, true, false),
        ("overrun.stream", 14, false, false),
        ("sealed.stream", archive.events().len() - 1, false, true),
    ] {
        let mut bytes = Vec::new();
        let mut writer = kinetra_protocol::EpisodeStreamWriter::<_, 64>::new(
            &mut bytes,
            archive.runtime_id(),
            archive.generation(),
            archive.episode_id(),
            archive.execution_id(),
        )
        .expect("header");
        for event in &archive.events()[..count] {
            writer
                .append(event, event.sequence().get() + 1)
                .expect("frame");
        }
        if sealed {
            writer.finish(count as u64).expect("footer");
        } else {
            drop(writer);
        }
        if torn {
            bytes.push(0x81);
        }
        std::fs::write(directory.join(name), &bytes).expect("source file");
        let recovery = kinetra_protocol::EpisodeStreamRecovery::<64>::read_from(
            &mut std::fs::File::open(directory.join(name)).expect("source open"),
        )
        .expect("source read");
        assert_eq!(recovery.events().len(), count);
        assert_eq!(
            recovery.status(),
            if sealed {
                kinetra_protocol::EpisodeStreamStatus::Complete
            } else if torn {
                kinetra_protocol::EpisodeStreamStatus::TornTail
            } else {
                kinetra_protocol::EpisodeStreamStatus::Unfinished
            }
        );
    }
    let invalid = invalid_handoff_boundary(&archive);
    std::fs::write(
        directory.join("invalid-causality.pb"),
        invalid.encode().expect("encode invalid history"),
    )
    .expect("invalid fixture");
    let config = JointReplayConfig::new(
        flight_verifier(),
        Duration::from_millis(100),
        Duration::from_millis(20),
    )
    .expect("timing");
    let reopened = Archive::read_from(
        &mut std::fs::File::open(directory.join("capture.pb")).expect("capture open"),
    )
    .expect("capture read");
    assert_eq!(reopened.events(), archive.events());
    CausalReplay::replay_joint_with_timing(
        reopened.execution_id(),
        reopened.events(),
        None,
        config,
    )
    .expect("valid physical history");
    assert!(
        CausalReplay::replay_joint_with_timing(
            invalid.execution_id(),
            invalid.events(),
            None,
            config
        )
        .is_err()
    );
    if retained.is_none() {
        std::fs::remove_dir_all(directory).expect("remove owned fixtures");
    }
}

fn invalid_handoff_boundary(archive: &Archive) -> Archive {
    let mut events = archive.events().to_vec();
    let final_event = events.last_mut().expect("report");
    let ExecutionEventPayload::JointRecordingHandoffFailed { failure } = final_event.payload()
    else {
        panic!("report")
    };
    *final_event = ExecutionEvent::new(
        final_event.event_id(),
        final_event.episode_id(),
        final_event.execution_id(),
        final_event.sequence(),
        final_event.recorded_at(),
        ExecutionEventPayload::JointRecordingHandoffFailed {
            failure: RecordingHandoffFailure::new(
                failure.reason(),
                EventSequence::new(12),
                failure.reported_at(),
            )
            .expect("typed impossible preparation boundary"),
        },
    )
    .expect("structural report");
    Archive::new(
        archive.runtime_id(),
        archive.generation(),
        events,
        archive.events().len() as u64,
        None,
    )
    .expect("structural capture")
}

fn write_handoff_capture_files(directory: &std::path::Path) -> Archive {
    let archive = reported_handoff_archive();
    let capture = archive.encode().expect("capture bytes");
    std::fs::write(directory.join("capture.pb"), &capture).expect("capture file");
    let closed = reported_handoff_archive_with_sink(true);
    std::fs::write(
        directory.join("capture-closed.pb"),
        closed.encode().expect("closed capture"),
    )
    .expect("closed file");
    let count = archive.events().len() - 1;
    let legacy = Archive::new(
        archive.runtime_id(),
        archive.generation(),
        archive.events()[..count].to_vec(),
        count as u64,
        None,
    )
    .expect("legacy capture");
    std::fs::write(
        directory.join("capture-unreported.pb"),
        legacy.encode().expect("legacy bytes"),
    )
    .expect("legacy file");
    archive
}
