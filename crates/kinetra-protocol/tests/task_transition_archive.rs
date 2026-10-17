//! Storage tests preserve exact source bytes; payload interpretation is separate.
use kinetra_core::{
    ClockDomain, DeviceId, FrameId, MotionObservation, PlanarPose, PlanarVelocity, PrincipalId,
    RuntimeGenerationId, RuntimeId, SessionId, StateSnapshot, StateSourceId, StateVersion,
    TaskDeclaration, TaskId, TaskIdentity, TaskLimits, Timestamp, VisitAndReturnGoal,
    WorldEntityId,
};
use kinetra_protocol::{
    MAX_TASK_TRANSITION_ARCHIVE_BYTES, MAX_TASK_TRANSITION_RECORD_BYTES, TaskOriginArchive,
    TaskTransitionArchive, TaskTransitionArchiveError, episode_wire as dto,
};
use prost::Message;
use sha2::{Digest, Sha256};
use std::io::{self, Cursor, Write};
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

fn archive() -> TaskTransitionArchive {
    // Explicit controlled opaque codec fixtures; these are not accepted task records.
    TaskTransitionArchive::new(origin(), vec![vec![1, 0, 255], vec![2, 128, 0]], 2, false)
        .expect("bounded original bytes")
}
fn reseal(body: &dto::TaskTransitionArchive) -> Vec<u8> {
    let body = body.encode_to_vec();
    dto::SealedArchive {
        sha256: Sha256::digest(&body).to_vec(),
        body,
    }
    .encode_to_vec()
}
#[test]
fn transition_archive_reopens_exact_original_origin_counts_and_payload_bytes() {
    let original = archive();
    let bytes = original.encode().expect("encode");
    let reopened =
        TaskTransitionArchive::read_from(&mut Cursor::new(&bytes)).expect("read exact source");
    assert_eq!(reopened, original);
    assert_eq!(reopened.produced_count(), 2);
    assert_eq!(
        reopened.records().collect::<Vec<_>>(),
        vec![&[1, 0, 255][..], &[2, 128, 0][..]]
    );
    assert_eq!(
        reopened.origin().encode().expect("original origin bytes"),
        original.origin().encode().expect("original")
    );
    assert_eq!(
        reopened.origin().home().state().pose().x_meters().to_bits(),
        (-0.0_f64).to_bits()
    );
    assert_eq!(reopened.encode().expect("canonical"), bytes);
}
#[test]
fn transition_archive_refuses_loss_prefix_and_original_budget_overflow() {
    assert!(matches!(
        TaskTransitionArchive::new(origin(), vec![vec![1]], 2, false),
        Err(TaskTransitionArchiveError::Incomplete)
    ));
    assert!(matches!(
        TaskTransitionArchive::new(origin(), vec![vec![1]], 1, true),
        Err(TaskTransitionArchiveError::Incomplete)
    ));
    assert!(matches!(
        TaskTransitionArchive::new(origin(), vec![vec![1]; 108], 108, false),
        Err(TaskTransitionArchiveError::Bounds)
    ));
    assert!(matches!(
        TaskTransitionArchive::new(origin(), vec![vec![]], 1, false),
        Err(TaskTransitionArchiveError::RecordBounds)
    ));
    assert!(matches!(
        TaskTransitionArchive::new(
            origin(),
            vec![vec![0; MAX_TASK_TRANSITION_RECORD_BYTES + 1]],
            1,
            false
        ),
        Err(TaskTransitionArchiveError::RecordBounds)
    ));
    let empty =
        TaskTransitionArchive::new(origin(), vec![], 0, false).expect("unstarted original source");
    assert_eq!(
        TaskTransitionArchive::decode(&empty.encode().expect("encode"))
            .expect("read")
            .produced_count(),
        0
    );
}
#[test]
fn transition_archive_refuses_corrupt_truncated_noncanonical_and_rehashed_invalid_counts() {
    let bytes = archive().encode().expect("source");
    for end in 0..bytes.len() {
        assert!(
            TaskTransitionArchive::decode(&bytes[..end]).is_err(),
            "truncated {end}"
        );
    }
    for index in 0..bytes.len() {
        let mut corrupt = bytes.clone();
        corrupt[index] ^= 1;
        assert!(
            TaskTransitionArchive::decode(&corrupt).is_err(),
            "corrupt {index}"
        );
    }
    let outer = dto::SealedArchive::decode(bytes.as_slice()).expect("outer");
    let original = dto::TaskTransitionArchive::decode(outer.body.as_slice()).expect("body");
    for kind in 0..4 {
        let mut body = original.clone();
        match kind {
            0 => body.produced_count = 3,
            1 => body.version = 2,
            2 => body.records.push(vec![]),
            _ => body.original_task_origin[0] ^= 1,
        }
        assert!(
            TaskTransitionArchive::decode(&reseal(&body)).is_err(),
            "valid hash, invalid source {kind}"
        );
    }
    for extra in [vec![8, 1], vec![0xf8, 7, 1]] {
        let mut body = outer.body.clone();
        body.extend(extra);
        let raw = dto::SealedArchive {
            sha256: Sha256::digest(&body).to_vec(),
            body,
        }
        .encode_to_vec();
        assert!(matches!(
            TaskTransitionArchive::decode(&raw),
            Err(TaskTransitionArchiveError::Noncanonical)
        ));
    }
    assert!(matches!(
        TaskTransitionArchive::decode(&vec![0; MAX_TASK_TRANSITION_ARCHIVE_BYTES + 1]),
        Err(TaskTransitionArchiveError::Bounds)
    ));
}
struct Broken;
impl Write for Broken {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(
            io::ErrorKind::WriteZero,
            "original injected write",
        ))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
#[test]
fn transition_archive_preserves_original_io_stage_and_private_exclusive_file_reopen() {
    let source = archive();
    let error = source
        .write_to(&mut Broken)
        .expect_err("original IO failure");
    assert!(matches!(
        error,
        TaskTransitionArchiveError::Io { stage: "write", .. }
    ));
    assert!(std::error::Error::source(&error).is_some());
    #[cfg(unix)]
    {
        use std::{fs, os::unix::fs::PermissionsExt};
        let directory = std::env::temp_dir().join(format!(
            "ktr-transition-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir(&directory).expect("owned directory");
        let path = directory.join("transitions.pb");
        source.publish_new(&path).expect("create sync close reopen");
        let original = fs::read(&path).expect("original bytes");
        assert_eq!(
            fs::metadata(&path)
                .expect("private file")
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert!(matches!(
            source.publish_new(&path),
            Err(TaskTransitionArchiveError::Io {
                stage: "create_new",
                ..
            })
        ));
        assert_eq!(fs::read(&path).expect("never overwritten"), original);
        fs::remove_dir_all(directory).expect("owned cleanup");
    }
}
