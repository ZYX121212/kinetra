//! Exact measured task origins are historical records, never task completion.
use kinetra_core::{
    ClockDomain, DeviceId, FrameId, MotionObservation, PlanarPose, PlanarVelocity, PrincipalId,
    RuntimeGenerationId, RuntimeId, SessionId, StateSnapshot, StateSourceId, StateVersion,
    TaskDeclaration, TaskId, TaskIdentity, TaskLimits, Timestamp, VisitAndReturnGoal,
    WorldEntityId,
};
use kinetra_protocol::{
    MAX_TASK_ORIGIN_ARCHIVE_BYTES, TaskOriginArchive, TaskOriginError, episode_wire as dto,
};
use prost::Message;
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    io::{self, Cursor, Write},
};
fn at(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), n)
}
fn origin() -> TaskOriginArchive {
    let declaration = TaskDeclaration::new(
        TaskIdentity::new(
            TaskId::from_u128(1),
            SessionId::from_u128(2),
            PrincipalId::from_u128(3),
            at(10),
            at(1000),
        )
        .expect("identity"),
        VisitAndReturnGoal::new(&[WorldEntityId::from_u128(4)], WorldEntityId::from_u128(5))
            .expect("goal"),
        TaskLimits::SIMULATION,
    )
    .expect("complete task");
    let frame = FrameId::from_u128(6);
    let observation = MotionObservation::new(
        DeviceId::from_u128(7),
        at(8),
        PlanarPose::new(frame, -0.0, 0.0, -0.0).expect("pose"),
        PlanarVelocity::new(FrameId::from_u128(12), -0.0, 0.0, -0.0).expect("velocity"),
    );
    TaskOriginArchive::new(
        RuntimeId::new(8).expect("runtime"),
        RuntimeGenerationId::new(9).expect("generation"),
        declaration,
        StateSnapshot::new(
            observation,
            StateVersion::new(10),
            StateSourceId::from_u128(11),
            at(8),
            at(12),
        )
        .expect("snapshot"),
    )
    .expect("original origin")
}
fn body() -> dto::TaskOriginArchive {
    let outer = dto::SealedArchive::decode(origin().encode().expect("origin").as_slice())
        .expect("envelope");
    dto::TaskOriginArchive::decode(outer.body.as_slice()).expect("body")
}
fn reseal(body: &dto::TaskOriginArchive) -> Vec<u8> {
    let body = body.encode_to_vec();
    let sha256 = Sha256::digest(&body).to_vec();
    dto::SealedArchive { body, sha256 }.encode_to_vec()
}
fn mutated(f: impl FnOnce(&mut dto::TaskOriginArchive)) -> Vec<u8> {
    let mut body = body();
    f(&mut body);
    reseal(&body)
}

#[test]
fn origin_reopens_exact_original_contract_time_source_and_signed_zero_bits() {
    let original = origin();
    let bytes = original.encode().expect("bounded archive");
    assert!(bytes.len() <= MAX_TASK_ORIGIN_ARCHIVE_BYTES);
    let reopened = TaskOriginArchive::decode(&bytes).expect("original archive");
    let (fingerprinted, digest) =
        TaskOriginArchive::decode_with_digest(&bytes).expect("whole original bytes");
    assert_eq!(fingerprinted, reopened);
    assert_eq!(digest.as_slice(), Sha256::digest(&bytes).as_slice());
    assert_eq!(reopened, original);
    assert_eq!(reopened.encode().expect("canonical bytes"), bytes);
    let o = reopened.home().state();
    assert_ne!(o.pose().frame(), o.velocity().frame());
    for v in [
        o.pose().x_meters(),
        o.pose().heading_radians(),
        o.velocity().x_meters_per_second(),
        o.velocity().yaw_radians_per_second(),
    ] {
        assert_eq!(v.to_bits(), (-0.0f64).to_bits());
    }
    assert!(reopened.home().require_fresh_at(at(12)).is_err());
    assert_eq!(reopened.home().valid_until(), at(12));
    assert_eq!(reopened.declaration().identity().deadline(), at(1000));
}

#[test]
fn origin_refuses_each_corrupted_byte_truncated_prefix_and_trailing_data() {
    let bytes = origin().encode().expect("archive");
    for index in 0..bytes.len() {
        let mut changed = bytes.clone();
        changed[index] ^= 1;
        assert!(TaskOriginArchive::decode(&changed).is_err(), "byte {index}");
    }
    for end in 0..bytes.len() {
        assert!(
            TaskOriginArchive::decode(&bytes[..end]).is_err(),
            "prefix {end}"
        );
    }
    let mut unknown = bytes.clone();
    unknown.extend([0xa0, 0x06, 0x01]);
    assert!(matches!(
        TaskOriginArchive::decode(&unknown),
        Err(TaskOriginError::Noncanonical)
    ));
    let mut outer = dto::SealedArchive::decode(bytes.as_slice()).expect("envelope");
    outer.body.extend([0xa0, 0x06, 0x01]);
    outer.sha256 = Sha256::digest(&outer.body).to_vec();
    assert!(matches!(
        TaskOriginArchive::decode(&outer.encode_to_vec()),
        Err(TaskOriginError::Noncanonical)
    ));
    outer.body = body().encode_to_vec();
    outer.body.extend([0x08, 0x01]);
    outer.sha256 = Sha256::digest(&outer.body).to_vec();
    assert!(matches!(
        TaskOriginArchive::decode(&outer.encode_to_vec()),
        Err(TaskOriginError::Noncanonical)
    ));
}

#[test]
fn origin_rehashed_bytes_still_require_original_consistent_anchor_metadata() {
    for bytes in [
        mutated(|v| v.version = 3),
        mutated(|v| v.runtime_id = vec![0; 16]),
        mutated(|v| v.runtime_generation = vec![0; 16]),
        mutated(|v| v.state_version = 0),
        mutated(|v| v.state_source_id = vec![0; 16]),
        mutated(|v| v.home = None),
        mutated(|v| v.home.as_mut().expect("home").device_id = vec![0; 16]),
        mutated(|v| v.home.as_mut().expect("home").velocity_frame_id = vec![0; 16]),
        mutated(|v| {
            v.home
                .as_mut()
                .expect("home")
                .observed_at
                .as_mut()
                .expect("time")
                .nanos = 9;
        }),
        mutated(|v| v.valid_until.as_mut().expect("time").nanos = 10),
        mutated(|v| v.observed_at.as_mut().expect("time").nanos = 11),
        mutated(|v| v.home.as_mut().expect("home").x_meters = Some(f64::NAN)),
        mutated(|v| v.home.as_mut().expect("home").heading_radians = Some(4.0)),
        mutated(|v| v.home.as_mut().expect("home").y_meters_per_second = Some(f64::INFINITY)),
    ] {
        assert!(TaskOriginArchive::decode(&bytes).is_err());
    }
    for field in 0..6 {
        assert!(
            TaskOriginArchive::decode(&mutated(|v| {
                let home = v.home.as_mut().expect("home");
                match field {
                    0 => home.x_meters = None,
                    1 => home.y_meters = None,
                    2 => home.heading_radians = None,
                    3 => home.x_meters_per_second = None,
                    4 => home.y_meters_per_second = None,
                    _ => home.yaw_radians_per_second = None,
                }
            }))
            .is_err()
        );
    }
}

#[test]
fn origin_integrity_is_not_authentication_and_decoding_never_mints_freshness() {
    let altered = mutated(|v| v.runtime_generation = 30u128.to_be_bytes().to_vec());
    let foreign =
        TaskOriginArchive::decode(&altered).expect("structural validity is not authentication");
    assert_ne!(foreign.generation(), origin().generation());
    assert_eq!(foreign.home(), origin().home());
    assert!(foreign.home().require_fresh_at(at(100)).is_err());
    // A replay caller must independently bind the expected generation/source.
    assert_ne!(foreign, origin());
}

#[test]
fn origin_io_is_bounded_and_retains_original_write_and_flush_failure_causes() {
    struct Failing(bool);
    impl Write for Failing {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            if self.0 {
                Ok(b.len())
            } else {
                Err(io::Error::new(
                    io::ErrorKind::StorageFull,
                    "original write failure",
                ))
            }
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("original flush failure"))
        }
    }
    let mut input = Cursor::new(vec![0; MAX_TASK_ORIGIN_ARCHIVE_BYTES + 100]);
    assert!(matches!(
        TaskOriginArchive::read_from(&mut input),
        Err(TaskOriginError::Bounds)
    ));
    assert_eq!(input.position(), (MAX_TASK_ORIGIN_ARCHIVE_BYTES + 1) as u64);
    for flush in [false, true] {
        let e = origin()
            .write_to(&mut Failing(flush))
            .expect_err("original IO error");
        assert!(e.source().is_some());
        assert!(
            matches!(e,TaskOriginError::Io{stage,..} if stage==if flush {"flush"}else{"write"})
        );
    }
}

#[cfg(unix)]
#[test]
fn origin_real_file_sync_close_reopen_preserves_private_bytes_and_never_overwrites() {
    use std::{
        fs,
        os::unix::fs::PermissionsExt,
        time::{SystemTime, UNIX_EPOCH},
    };
    struct Directory(std::path::PathBuf);
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let path = std::env::temp_dir().join(format!(
        "kinetra-task-origin-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("test epoch")
            .as_nanos()
    ));
    fs::create_dir(&path).expect("exclusive fixture directory");
    let dir = Directory(path);
    let file = dir.0.join("origin.pb");
    let original = origin();
    original
        .publish_new(&file)
        .expect("original sync close reopen");
    assert_eq!(
        fs::metadata(&file).expect("file").permissions().mode() & 0o777,
        0o600
    );
    let before = fs::read(&file).expect("original bytes");
    assert_eq!(before, original.encode().expect("canonical original"));
    let reopened =
        TaskOriginArchive::read_from(&mut fs::File::open(&file).expect("independent file"))
            .expect("independent decode");
    assert_eq!(reopened, original);
    assert!(
        matches!(original.publish_new(&file),Err(TaskOriginError::Io{stage:"create new",source}) if source.kind()==io::ErrorKind::AlreadyExists)
    );
    assert_eq!(fs::read(&file).expect("preserved file"), before);
    let partial = dir.0.join("partial.pb");
    fs::write(&partial, b"incomplete original").expect("fixture partial");
    assert!(original.publish_new(&partial).is_err());
    assert_eq!(
        fs::read(&partial).expect("partial retained"),
        b"incomplete original"
    );
}

#[test]
fn new_goal_policy_is_explicit_in_original_root_and_never_upgrades_legacy_bytes() {
    let old = origin();
    let old_bytes = old.encode().expect("original v1 bytes");
    let new = TaskOriginArchive::new_with_goal_observations(
        old.runtime_id(),
        old.generation(),
        old.declaration().clone(),
        old.home().clone(),
    )
    .expect("explicit v2");
    assert_eq!(old.version(), 1);
    assert_eq!(new.version(), 2);
    assert_ne!(new.encode().expect("v2 bytes"), old_bytes);
    assert_eq!(
        TaskOriginArchive::decode(&old_bytes).expect("legacy root"),
        old
    );
    assert_eq!(
        TaskOriginArchive::decode(&new.encode().expect("v2")).expect("new root"),
        new
    );
}

fn goal_measurement() -> kinetra_core::TaskGoalObservation {
    let root = origin();
    let old = root.home().state();
    let at = at(100);
    let state = MotionObservation::new(old.device_id(), at, old.pose(), old.velocity());
    kinetra_core::TaskGoalObservation::new(
        kinetra_core::EventId::from_u128(17),
        root.declaration().identity(),
        kinetra_core::ExecutionId::from_u128(18),
        kinetra_core::IntentId::from_u128(19),
        StateSnapshot::new(
            state,
            StateVersion::new(11),
            root.home().source(),
            at,
            at.checked_add(std::time::Duration::from_nanos(10))
                .expect("expiry"),
        )
        .expect("snapshot"),
    )
    .expect("new measurement")
}
#[test]
fn goal_measurement_archive_preserves_original_scope_and_float_bits_and_refuses_corruption() {
    use kinetra_protocol::TaskGoalObservationArchive;
    let root = origin();
    let source = goal_measurement();
    let archive = TaskGoalObservationArchive::new(root.runtime_id(), root.generation(), source);
    let bytes = archive.encode().expect("canonical goal source");
    let reopened = TaskGoalObservationArchive::decode(&bytes).expect("cold decode");
    assert_eq!(reopened, archive);
    assert_eq!(
        reopened
            .observation()
            .snapshot()
            .state()
            .pose()
            .x_meters()
            .to_bits(),
        (-0.0_f64).to_bits()
    );
    assert_eq!(
        reopened
            .observation()
            .snapshot()
            .state()
            .velocity()
            .yaw_radians_per_second()
            .to_bits(),
        (-0.0_f64).to_bits()
    );
    assert!(
        reopened
            .observation()
            .snapshot()
            .require_fresh_at(at(110))
            .is_err()
    );
    for i in 0..bytes.len() {
        let mut changed = bytes.clone();
        changed[i] ^= 1;
        assert!(
            TaskGoalObservationArchive::decode(&changed).is_err(),
            "byte {i}"
        );
        assert!(
            TaskGoalObservationArchive::decode(&bytes[..i]).is_err(),
            "prefix {i}"
        );
    }
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(TaskGoalObservationArchive::decode(&trailing).is_err());
    let mut reader = Cursor::new(vec![
        0;
        kinetra_protocol::MAX_TASK_GOAL_OBSERVATION_BYTES + 10
    ]);
    assert!(TaskGoalObservationArchive::read_from(&mut reader).is_err());
    assert_eq!(
        reader.position(),
        kinetra_protocol::MAX_TASK_GOAL_OBSERVATION_BYTES as u64 + 1
    );
}
#[test]
fn goal_measurement_rehashed_unknown_duplicate_fields_and_invalid_metadata_are_rejected() {
    use kinetra_protocol::TaskGoalObservationArchive;
    let root = origin();
    let bytes =
        TaskGoalObservationArchive::new(root.runtime_id(), root.generation(), goal_measurement())
            .encode()
            .expect("source");
    let original = dto::SealedArchive::decode(bytes.as_slice()).expect("envelope");
    let body = String::from_utf8(original.body).expect("closed JSON source fields");
    for text in [
        body.replacen('{', "{\"unknown\":1,", 1),
        body.replacen('{', "{\"version\":1,", 1),
        body.replacen("\"version\":1", "\"version\":2", 1),
        body.replacen("\"state_version\":11", "\"state_version\":0", 1),
    ] {
        let body = text.into_bytes();
        let sha256 = Sha256::digest(&body).to_vec();
        assert!(
            TaskGoalObservationArchive::decode(
                &dto::SealedArchive { body, sha256 }.encode_to_vec()
            )
            .is_err()
        );
    }
    let good = goal_measurement();
    for index in 0..5 {
        let original = good.snapshot();
        let observed = original.state();
        let sample = if index == 2 {
            at(9)
        } else {
            observed.observed_at()
        };
        let state = MotionObservation::new(
            observed.device_id(),
            sample,
            observed.pose(),
            observed.velocity(),
        );
        let snapshot = StateSnapshot::new(
            state,
            StateVersion::new(if index == 0 { 0 } else { 11 }),
            StateSourceId::from_u128(if index == 1 { 0 } else { 11 }),
            if index == 3 { at(99) } else { sample },
            if index == 4 { at(1001) } else { at(110) },
        )
        .expect("untrusted valid snapshot framing");
        assert!(
            kinetra_core::TaskGoalObservation::new(
                good.id(),
                good.task(),
                good.execution_id(),
                good.intent_id(),
                snapshot
            )
            .is_err(),
            "metadata {index}"
        );
    }
}
