//! Structural source framing only; opaque Task codec records are not progress evidence.
use kinetra_core::*;
use kinetra_protocol::*;
use sha2::{Digest, Sha256};
use std::io::{self, Cursor, Write};
type Archive = TaskProgressArchive<4096, 256, 1>;
fn prefix() -> TaskTransitionArchive {
    let domain = ClockDomain::simulation(1).expect("clock");
    let at = |n| Timestamp::from_nanos(domain, n);
    let identity = TaskIdentity::new(
        TaskId::from_u128(1),
        SessionId::from_u128(2),
        PrincipalId::from_u128(3),
        at(0),
        at(180_000_000_000),
    )
    .expect("identity");
    let declaration = TaskDeclaration::new(
        identity,
        VisitAndReturnGoal::new(&[WorldEntityId::from_u128(4)], WorldEntityId::from_u128(6))
            .expect("goal"),
        TaskLimits::SIMULATION,
    )
    .expect("declaration");
    let frame = FrameId::from_u128(7);
    let home = StateSnapshot::new(
        MotionObservation::new(
            DeviceId::from_u128(8),
            at(0),
            PlanarPose::new(frame, -0.0, 0.0, 0.0).expect("pose"),
            PlanarVelocity::stationary(frame),
        ),
        StateVersion::new(1),
        StateSourceId::from_u128(9),
        at(0),
        at(1),
    )
    .expect("home");
    let origin = TaskOriginArchive::new(
        RuntimeId::new(1).expect("runtime"),
        RuntimeGenerationId::new(2).expect("generation"),
        declaration,
        home,
    )
    .expect("origin");
    TaskTransitionArchive::new(origin, vec![vec![1, 2, 3]], 1, false)
        .expect("opaque original payload, not accepted task records")
}
fn reseal(bytes: &mut [u8]) {
    let mut hash = Sha256::new();
    hash.update(&bytes[..16]);
    hash.update(&bytes[48..]);
    bytes[16..48].copy_from_slice(&hash.finalize());
}
#[test]
fn progress_archive_preserves_original_prefix_whole_digest_and_complete_extent_without_claiming_progress()
 {
    let prefix = prefix();
    let original = prefix.encode().expect("original");
    let archive = Archive::new(prefix, vec![]).expect("structural prefix only");
    let bytes = archive.encode().expect("bounded");
    let (cold, digest) = Archive::decode_with_digest(&bytes).expect("complete decode");
    assert_eq!(digest, <[u8; 32]>::from(Sha256::digest(&bytes)));
    assert_eq!(
        cold.task().encode().expect("original canonical prefix"),
        original
    );
    assert_eq!(cold.encode().expect("original envelope"), bytes);
    assert_eq!(cold.children().len(), 0);
    assert_eq!(
        Archive::original_bytes_digest(&mut Cursor::new(&bytes)).expect("complete current bytes"),
        digest
    );
    let mut written = Vec::new();
    archive.write_to(&mut written).expect("complete flush");
    assert_eq!(written, bytes);
    assert_eq!(
        Archive::read_from(&mut Cursor::new(&bytes))
            .expect("bounded reopen")
            .encode()
            .expect("same"),
        bytes
    );
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(Archive::read_from(&mut Cursor::new(trailing)).is_err());
    for end in [0, 7, 47, bytes.len() - 1] {
        assert!(Archive::decode(&bytes[..end]).is_err());
    }
    println!(
        "task_progress_archive original_prefix_bytes=true whole_file_digest=true exact_extent=true canonical_reopen=true opaque_codec_not_progress=true provider=none"
    );
}
#[test]
fn progress_archive_refuses_resealed_versions_counts_component_lengths_and_unbounded_reads() {
    let bytes = Archive::new(prefix(), vec![])
        .expect("archive")
        .encode()
        .expect("bytes");
    let mut version = bytes.clone();
    version[8..12].copy_from_slice(&3u32.to_le_bytes());
    reseal(&mut version);
    assert!(matches!(
        Archive::decode(&version),
        Err(TaskProgressArchiveError::Version(3))
    ));
    let mut count = bytes.clone();
    let offset = count.len() - 2;
    count[offset..].copy_from_slice(&7u16.to_le_bytes());
    reseal(&mut count);
    assert!(matches!(
        Archive::decode(&count),
        Err(TaskProgressArchiveError::Bounds)
    ));
    let mut extent = bytes.clone();
    extent[48..52].copy_from_slice(&u32::MAX.to_le_bytes());
    reseal(&mut extent);
    assert!(matches!(
        Archive::decode(&extent),
        Err(TaskProgressArchiveError::Bounds)
    ));
    let mut corrupt = bytes;
    corrupt[16] ^= 1;
    assert!(matches!(
        Archive::decode(&corrupt),
        Err(TaskProgressArchiveError::Checksum)
    ));
    assert!(matches!(
        Archive::new(prefix(), vec![vec![1]; 7]),
        Err(TaskProgressArchiveError::Bounds)
    ));
    assert!(matches!(
        Archive::read_from(&mut io::repeat(0)),
        Err(TaskProgressArchiveError::Bounds)
    ));
    assert!(matches!(
        Archive::original_bytes_digest(&mut io::repeat(0)),
        Err(TaskProgressArchiveError::Bounds)
    ));
    for flush in [false, true] {
        assert!(matches!(
            Archive::new(prefix(), vec![])
                .expect("archive")
                .write_to(&mut Fault(flush)),
            Err(TaskProgressArchiveError::Io(_))
        ));
    }
    println!(
        "task_progress_archive_fault unsupported_version=refused oversized_count=refused malicious_length=refused checksum=refused infinite_reader=bounded write_flush_failure=retained provider=none"
    );
}

struct Fault(bool);
impl Write for Fault {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.0 {
            Ok(bytes.len())
        } else {
            Err(io::Error::other("original write failure"))
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::other("original flush failure"))
    }
}
