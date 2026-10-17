//! Pure finite data assertions; no source authentication, model or physical execution.
use kinetra_core::*;
use kinetra_protocol::{
    ContextArchive, ContextArchiveError, ContextArchiveFreshness, MAX_CONTEXT_ARCHIVE_BYTES,
};
use sha2::{Digest, Sha256};
use std::io::{self, Cursor, Read, Write};
fn at(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(1).expect("epoch"), n)
}
fn wall(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::realtime(2).expect("civil epoch"), n)
}
fn scope() -> MemoryScope {
    MemoryScope::new(PrincipalId::from_u128(3), RobotId::new(1).expect("robot")).expect("scope")
}
fn task() -> TaskDeclaration {
    TaskDeclaration::new(
        TaskIdentity::new(
            TaskId::from_u128(1),
            SessionId::from_u128(2),
            scope().principal(),
            at(0),
            at(1_000_000_000),
        )
        .expect("task"),
        VisitAndReturnGoal::new(&[WorldEntityId::from_u128(4)], WorldEntityId::from_u128(5))
            .expect("goal"),
        TaskLimits::SIMULATION,
    )
    .expect("declaration")
}
fn usage() -> ContextTaskUsage {
    ContextTaskUsage {
        motions: 0,
        recoveries: 0,
        model_calls: 0,
        queries: 1,
        memory_queries: 0,
        searches: 0,
        candidates: 0,
        trials: 0,
    }
}
fn input(d: &TaskDeclaration) -> ContextPacketInput<'_> {
    ContextPacketInput {
        id: ContextId::new(1).expect("cause"),
        original: d,
        scope: scope(),
        at: at(20),
        conditions: None,
        retention_now: Some(wall(50)),
        control_frame: FrameId::from_u128(1),
        minimum_confidence: WorldEntityConfidence::new(0.8).expect("threshold"),
        scene_revision: WorldSceneRevision::new(2),
        progress: ContextTaskProgress::new(d, ContextTaskPhase::Ready, usage(), &[], 1, None)
            .expect("progress"),
        robot: None,
        world: &[],
        capabilities: &[],
        receipts: &[],
        bulk: &[],
        memory: ContextMemory::not_requested(),
        omissions: ContextOmissions::default(),
    }
}
fn selection(
    id: u128,
    frame: u128,
    confidence: f64,
    observed: Timestamp,
    until: Timestamp,
    scene: u64,
) -> WorldEntitySelection {
    WorldEntitySelection::new(
        WorldEntityRecord::new(
            WorldEntityId::from_u128(id),
            WorldEntityClass::Landmark,
            WorldEntityGeometry::point(
                PlanarPose::new(FrameId::from_u128(frame), 1.0, 2.0, 0.0).expect("geometry"),
            ),
            WorldEntityConfidence::new(confidence).expect("confidence"),
            StateVersion::new(2),
            StateSourceId::from_u128(10),
            observed,
            until,
        )
        .expect("record"),
        WorldSceneRevision::new(scene),
    )
}
fn motion() -> ContextRobotState {
    ContextRobotState::Motion(
        StateSnapshot::new(
            MotionObservation::new(
                DeviceId::from_u128(8),
                at(10),
                PlanarPose::new(FrameId::from_u128(1), 0.0, 0.0, 0.0).expect("pose"),
                PlanarVelocity::stationary(FrameId::from_u128(2)),
            ),
            StateVersion::new(4),
            StateSourceId::from_u128(9),
            at(10),
            at(30),
        )
        .expect("snapshot"),
    )
}
fn capability() -> ContextCapability {
    let descriptor = CapabilityDescriptor::new(
        CapabilityId::from_u128(7),
        DeviceId::from_u128(99),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        false,
    );
    let evidence = CapabilityEvidence::new(
        Health::new(HealthStatus::Healthy, at(5)),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        None,
        at(30),
    )
    .expect("bounded original evidence");
    ContextCapability::new(
        descriptor
            .evaluate(evidence, at(6))
            .expect("original evaluation"),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        ContextConfigurationRequirement::Optional,
    )
    .expect("device-free view")
}
fn bulk(kind: BulkDataKind) -> BulkDataDescriptor {
    BulkDataDescriptor::new(
        BulkDataHandle::new(0, 1).expect("handle"),
        kind,
        BulkDataSchemaRevision::new(1).expect("schema"),
        4_000_000_000,
        BulkDataShape::scalar(),
        StateSourceId::from_u128(8),
        at(5),
        at(30),
        StateVersion::new(7),
        BulkDataDigest::from_bytes([8; 32]),
        None,
    )
    .expect("metadata only")
}
fn original_packet() -> ContextPacket {
    let declaration = task();
    let world = [
        selection(4, 2, 0.1, at(10), at(15), 1),
        selection(5, 1, 1.0, at(10), at(30), 2),
    ];
    let capabilities = [capability()];
    let bulk = [bulk(BulkDataKind::PointCloud)];
    let active = ContextActivePlan::new(
        &declaration,
        SkillRunIdentity::new(
            InvocationId::from_u128(10),
            ExecutionId::from_u128(11),
            SkillId::from_u128(12),
            SkillRevision::new(2).expect("revision"),
            scope().principal(),
            declaration.identity().session(),
            at(2),
            at(60),
        ),
        ExecutionId::from_u128(13),
        IntentId::from_u128(14),
        CapabilityId::from_u128(7),
        Some(world[1]),
    )
    .expect("original active assertions");
    let source = MemorySourceReference::new(
        scope(),
        declaration.identity(),
        MemorySourceKind::Episode {
            episode: EpisodeId::from_u128(90),
            execution: ExecutionId::from_u128(91),
        },
        [7; 32],
        StateVersion::new(3),
        at(7),
    )
    .expect("original source assertion");
    let receipts =
        [
            ContextReceiptReference::new(source, ContextReceiptOutcome::Failure, at(8), at(9))
                .expect("original distinct times"),
        ];
    let mut packet_input = input(&declaration);
    packet_input.progress = ContextTaskProgress::new(
        &declaration,
        ContextTaskPhase::Executing,
        ContextTaskUsage {
            motions: 2,
            ..usage()
        },
        &[],
        4,
        Some(active),
    )
    .expect("original progress");
    packet_input.robot = Some(motion());
    packet_input.world = &world;
    packet_input.capabilities = &capabilities;
    packet_input.bulk = &bulk;
    packet_input.receipts = &receipts;
    ContextPacket::new(packet_input).expect("bounded controlled packet")
}
fn rehash(mut bytes: Vec<u8>) -> Vec<u8> {
    let length = u32::try_from(bytes.len() - 48).expect("bounded test body");
    bytes[12..16].copy_from_slice(&length.to_le_bytes());
    let mut hash = Sha256::new();
    hash.update(&bytes[..16]);
    hash.update(&bytes[48..]);
    bytes[16..48].copy_from_slice(&hash.finalize());
    bytes
}
fn changed(original: &[u8], edit: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
    let mut value: serde_json::Value =
        serde_json::from_slice(&original[48..]).expect("closed test DTO");
    edit(&mut value);
    let mut bytes = original[..48].to_vec();
    bytes.extend_from_slice(&serde_json::to_vec(&value).expect("test mutation"));
    rehash(bytes)
}
#[test]
fn complete_packet_roundtrip_retains_original_identity_times_uncertainties_and_counters() {
    let packet = original_packet();
    let bytes = ContextArchive::new(packet.clone())
        .encode()
        .expect("archive");
    let (reopened, digest) =
        ContextArchive::decode_with_digest(&bytes).expect("historical reconstruction");
    assert_eq!(digest, <[u8; 32]>::from(Sha256::digest(&bytes)));
    assert_eq!(reopened.recorded_packet(), &packet);
    assert_eq!(reopened.freshness(), ContextArchiveFreshness::Historical);
    assert_eq!(reopened.encode().expect("canonical"), bytes);
    let old = reopened.recorded_packet();
    assert_eq!(old.assembled_at(), at(20));
    assert!(!old.world()[0].is_current());
    assert!(old.world()[1].is_current());
    assert_eq!(old.receipts()[0].source().recorded_at(), at(7));
    assert_eq!(old.receipts()[0].settled_at(), at(8));
    assert_eq!(old.receipts()[0].adopted_at(), at(9));
    assert_eq!(old.progress().usage().queries, 1);
    assert_eq!(old.progress().plan_version(), StateVersion::new(2));
}
#[test]
fn full_envelope_rejects_wrong_version_checksum_length_truncation_and_trailing_bytes() {
    let original = ContextArchive::new(original_packet())
        .encode()
        .expect("archive");
    for position in [0, 12, 16, 48] {
        let mut bytes = original.clone();
        bytes[position] ^= 1;
        assert!(ContextArchive::decode_with_digest(&bytes).is_err());
    }
    let mut version = original.clone();
    version[8] = 3;
    assert!(matches!(
        ContextArchive::decode_with_digest(&version),
        Err(ContextArchiveError::Version)
    ));
    let mut trailing = original.clone();
    trailing.push(0);
    assert!(ContextArchive::decode_with_digest(&trailing).is_err());
    for length in [0, 47, original.len() - 1] {
        assert!(ContextArchive::decode_with_digest(&original[..length]).is_err());
    }
}
#[test]
fn rehashed_unknown_duplicate_noncanonical_and_forged_assessments_are_rejected() {
    let original = ContextArchive::new(original_packet())
        .encode()
        .expect("archive");
    for bytes in [
        changed(&original, |v| {
            v["unexpected"] = true.into();
        }),
        changed(&original, |v| {
            v["assessments"]["world"][0][0] = 0.into();
        }),
        changed(&original, |v| {
            v["progress"]["extra"] = 1.into();
        }),
    ] {
        assert!(ContextArchive::decode_with_digest(&bytes).is_err());
    }
    let body = std::str::from_utf8(&original[48..]).expect("JSON");
    let duplicate = body.replacen('{', "{\"version\":1,", 1);
    let mut bytes = original[..48].to_vec();
    bytes.extend_from_slice(duplicate.as_bytes());
    assert!(ContextArchive::decode_with_digest(&rehash(bytes)).is_err());
    let mut whitespace = original[..48].to_vec();
    whitespace.push(b' ');
    whitespace.extend_from_slice(&original[48..]);
    assert!(matches!(
        ContextArchive::decode_with_digest(&rehash(whitespace)),
        Err(ContextArchiveError::Noncanonical)
    ));
}
#[test]
fn excessive_nested_world_and_false_original_bindings_are_rejected_after_rehash() {
    let original = ContextArchive::new(original_packet())
        .encode()
        .expect("archive");
    for edit in [0, 1, 2, 3, 4] {
        let bytes = changed(&original, |v| match edit {
            0 => {
                let first = v["world"][0].clone();
                v["world"] = vec![first; 9].into();
            }
            1 => {
                v["scope"]["principal"][15] = 4.into();
            }
            2 => {
                v["at"]["nanos"] = 1_000_000_000_u64.into();
            }
            3 => {
                v["receipts"][0]["adopted"]["nanos"] = 6.into();
            }
            _ => {
                v["progress"]["usage"][3] = 129.into();
            }
        });
        assert!(ContextArchive::decode_with_digest(&bytes).is_err());
    }
}
#[test]
fn all_robot_classes_and_all_bulk_kinds_roundtrip_without_payload_copy_or_device_handle() {
    let joint = ContextRobotState::Joint(
        StateSnapshot::new(
            JointObservation::new(
                DeviceId::from_u128(3),
                at(10),
                JointAngle::new(-0.25).expect("angle"),
                JointVelocity::new(0.3).expect("velocity"),
                JointCurrent::new(-0.4).expect("current"),
            ),
            StateVersion::new(2),
            StateSourceId::from_u128(4),
            at(10),
            at(30),
        )
        .expect("scalar"),
    );
    let gripper = ContextRobotState::Gripper(
        StateSnapshot::new(
            GripperObservation::new(
                DeviceId::from_u128(3),
                at(10),
                GripperWidth::new(2.0).expect("width"),
                GripperForce::new(1.0).expect("force"),
                GripperVelocity::ZERO,
                true,
            ),
            StateVersion::new(2),
            StateSourceId::from_u128(4),
            at(10),
            at(30),
        )
        .expect("scalar"),
    );
    for robot in [motion(), joint, gripper] {
        for kind in [
            BulkDataKind::Image,
            BulkDataKind::PointCloud,
            BulkDataKind::Audio,
            BulkDataKind::Tensor,
        ] {
            let declaration = task();
            let mut packet_input = input(&declaration);
            let descriptors = [bulk(kind)];
            packet_input.robot = Some(robot.clone());
            packet_input.bulk = &descriptors;
            let packet = ContextPacket::new(packet_input).expect("scalar metadata");
            for archive in [
                ContextArchive::new(packet.clone()),
                ContextArchive::compact(packet.clone()),
            ] {
                let bytes = archive.encode().expect("bounded");
                assert!(bytes.len() < 8192);
                let (reopened, _) =
                    ContextArchive::decode_with_digest(&bytes).expect("all classes and encodings");
                assert_eq!(reopened.recorded_packet(), &packet);
                assert_eq!(reopened.encode().expect("exact bytes"), bytes);
            }
        }
    }
}
fn record(id: u128, body: &str) -> MemoryRecord {
    let source = MemorySourceReference::new(
        scope(),
        task().identity(),
        MemorySourceKind::Task,
        [2; 32],
        StateVersion::new(1),
        at(1),
    )
    .expect("source assertion");
    MemoryRecord::new(
        MemoryId::new(id).expect("id"),
        MemoryRevision::FIRST,
        scope(),
        MemoryKind::Knowledge,
        at(2),
        MemoryRetention::new(wall(0), wall(100)).expect("retention"),
        MemoryEvidence::RecordedFact,
        None,
        body,
        &[],
        &[source],
    )
    .expect("historical controlled fact")
}
fn with_memory(entries: &[ContextMemoryEntry]) -> ContextPacket {
    let declaration = task();
    let query = MemoryQuery::new(scope(), declaration.identity(), "cup", None, Some(wall(50)))
        .expect("original query");
    let memory = ContextMemory::new(ContextMemoryData {
        charge: ContextMemoryCharge::new(1, 1).expect("charge"),
        query: &query,
        reference: ContextRecordReference::new(CorrelationId::new(9).expect("cause"), 1, [3; 32])
            .expect("record"),
        queried_at: at(10),
        loaded_generation: MemoryRevision::FIRST,
        checked_generation: MemoryRevision::new(2).expect("current"),
        entries,
        omitted: 0,
        exclusions: MemoryExclusions::default(),
    })
    .expect("memory");
    let world = [selection(5, 1, 1.0, at(10), at(30), 2)];
    let mut packet_input = input(&declaration);
    packet_input.progress = ContextTaskProgress::new(
        &declaration,
        ContextTaskPhase::Ready,
        ContextTaskUsage {
            memory_queries: 1,
            ..usage()
        },
        &[],
        1,
        None,
    )
    .expect("original use");
    packet_input.memory = memory;
    packet_input.world = &world;
    ContextPacket::new(packet_input).expect("bounded history")
}
#[test]
fn historical_and_excluded_entries_preserve_query_reference_without_resurrecting_removed_body() {
    let entries = [
        ContextMemoryEntry::Historical {
            record: Box::new(record(1, "cup original location")),
            usage: ContextMemoryUse::Contradicted(WorldEntityId::from_u128(5)),
        },
        ContextMemoryEntry::Excluded {
            id: MemoryId::new(2).expect("id"),
            revision: MemoryRevision::FIRST,
            reason: ContextMemoryExclusion::WithdrawnOrChanged,
        },
    ];
    let packet = with_memory(&entries);
    let bytes = ContextArchive::new(packet.clone())
        .encode()
        .expect("history");
    let (reopened, _) = ContextArchive::decode_with_digest(&bytes).expect("history");
    assert_eq!(reopened.recorded_packet(), &packet);
    assert_eq!(
        reopened.recorded_packet().memory().health(),
        ContextMemoryHealth::Degraded
    );
    assert_eq!(reopened.recorded_packet().memory().entries(), &entries);
    let payload: serde_json::Value = serde_json::from_slice(&bytes[48..]).expect("DTO");
    assert!(payload["history"]["entries"][1].get("record").is_none());
    assert!(payload["history"]["entries"][1].get("body").is_none());
    let forbidden = changed(&bytes, |v| {
        v["history"]["entries"][1]["body"] = "removed fact".into();
    });
    assert!(ContextArchive::decode_with_digest(&forbidden).is_err());
}
#[test]
fn maximum_legal_domain_history_can_exceed_actual_encoding_ceiling_without_partial_success() {
    let body = format!("cup{}", "\n".repeat(MAX_MEMORY_BODY_BYTES - 3));
    let tag = "t".repeat(64);
    let tags = vec![tag.as_str(); MAX_MEMORY_TAGS];
    let original_task = TaskIdentity::new(
        TaskId::from_u128(u128::MAX),
        SessionId::from_u128(u128::MAX),
        scope().principal(),
        at(0),
        at(1_000_000_000),
    )
    .expect("source task");
    let sources = (0..MAX_MEMORY_SOURCES)
        .map(|n| {
            MemorySourceReference::new(
                scope(),
                original_task,
                MemorySourceKind::Episode {
                    episode: EpisodeId::from_u128(u128::MAX - u128::try_from(n).expect("bounded")),
                    execution: ExecutionId::from_u128(u128::MAX),
                },
                [255; 32],
                StateVersion::new(u64::MAX),
                at(1),
            )
            .expect("source assertion")
        })
        .collect::<Vec<_>>();
    let entries = (1..=8)
        .map(|id| ContextMemoryEntry::Historical {
            record: Box::new(
                MemoryRecord::new(
                    MemoryId::new(id).expect("id"),
                    MemoryRevision::FIRST,
                    scope(),
                    MemoryKind::Knowledge,
                    at(2),
                    MemoryRetention::new(wall(0), wall(100)).expect("retention"),
                    MemoryEvidence::RecordedFact,
                    None,
                    &body,
                    &tags,
                    &sources,
                )
                .expect("maximum lawful record"),
            ),
            usage: ContextMemoryUse::Historical,
        })
        .collect::<Vec<_>>();
    let packet = with_memory(&entries);
    assert!(matches!(
        ContextArchive::new(packet.clone()).encode(),
        Err(ContextArchiveError::Capacity)
    ));
    assert!(matches!(
        ContextArchive::compact(packet).encode(),
        Err(ContextArchiveError::Capacity)
    ));
    let oversized = vec![0; MAX_CONTEXT_ARCHIVE_BYTES + 1];
    assert!(matches!(
        ContextArchive::decode_with_digest(&oversized),
        Err(ContextArchiveError::Capacity)
    ));
    assert!(matches!(
        ContextArchive::read_from(&mut Cursor::new(oversized)),
        Err(ContextArchiveError::Capacity)
    ));
}
#[test]
fn unknown_and_unavailable_discovery_preserves_original_reason_and_evaluation_time() {
    for status in [HealthStatus::Unhealthy, HealthStatus::Unknown] {
        let descriptor = CapabilityDescriptor::new(
            CapabilityId::from_u128(7),
            DeviceId::from_u128(99),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            false,
        );
        let evidence = CapabilityEvidence::new(
            Health::new(status, at(5)),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            None,
            at(30),
        )
        .expect("evidence");
        let a = descriptor.evaluate(evidence, at(6)).expect("evaluation");
        let capabilities = [
            ContextCapability::new(
                a,
                LifecycleState::Running,
                OperatingMode::Autonomous,
                ContextConfigurationRequirement::Optional,
            )
            .expect("view"),
            ContextCapability::new(
                CapabilityAvailability::unknown(CapabilityId::from_u128(8), at(9)),
                LifecycleState::Running,
                OperatingMode::Autonomous,
                ContextConfigurationRequirement::Required,
            )
            .expect("unknown"),
        ];
        let declaration = task();
        let mut packet_input = input(&declaration);
        packet_input.capabilities = &capabilities;
        let packet = ContextPacket::new(packet_input).expect("packet");
        let bytes = ContextArchive::new(packet.clone())
            .encode()
            .expect("record");
        assert_eq!(
            ContextArchive::decode_with_digest(&bytes)
                .expect("historical unavailable")
                .0
                .recorded_packet(),
            &packet
        );
    }
}
struct FaultStream;
impl Read for FaultStream {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("controlled read fault"))
    }
}
impl Write for FaultStream {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("controlled write fault"))
    }
    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::other("controlled flush fault"))
    }
}
#[test]
fn io_faults_remain_errors_and_never_construct_an_empty_or_committed_snapshot() {
    assert!(matches!(
        ContextArchive::read_from(&mut FaultStream),
        Err(ContextArchiveError::Io(_))
    ));
    assert!(matches!(
        ContextArchive::new(original_packet()).write_to(&mut FaultStream),
        Err(ContextArchiveError::Io(_))
    ));
    let mut stream = Cursor::new(Vec::new());
    ContextArchive::new(original_packet())
        .write_to(&mut stream)
        .expect("write and flush only");
    stream.set_position(0);
    assert_eq!(
        ContextArchive::read_from(&mut stream)
            .expect("read")
            .recorded_packet(),
        &original_packet()
    );
}
#[test]
fn explicit_unavailability_original_query_and_all_exclusion_reasons_roundtrip() {
    let declaration = task();
    let query = MemoryQuery::new(scope(), declaration.identity(), "cup", None, Some(wall(50)))
        .expect("original query");
    for reason in [
        ContextMemoryUnavailable::Storage,
        ContextMemoryUnavailable::Source,
        ContextMemoryUnavailable::Capacity,
    ] {
        for queried in [false, true] {
            let mut packet_input = input(&declaration);
            packet_input.memory = if queried {
                ContextMemory::unavailable_from_query(
                    reason,
                    &query,
                    ContextRecordReference::new(CorrelationId::new(9).expect("cause"), 1, [3; 32])
                        .expect("record"),
                    at(10),
                    ContextMemoryCharge::new(1, 1).expect("charge"),
                )
            } else {
                ContextMemory::unavailable(reason)
            };
            packet_input.progress = ContextTaskProgress::new(
                &declaration,
                ContextTaskPhase::Ready,
                ContextTaskUsage {
                    memory_queries: 1,
                    ..usage()
                },
                &[],
                1,
                None,
            )
            .expect("progress");
            let packet = ContextPacket::new(packet_input).expect("explicit failure");
            let bytes = ContextArchive::new(packet.clone())
                .encode()
                .expect("failure record");
            let (reopened, _) =
                ContextArchive::decode_with_digest(&bytes).expect("failure history");
            assert_eq!(reopened.recorded_packet(), &packet);
            assert_eq!(
                reopened.recorded_packet().memory().loaded_generation(),
                None
            );
        }
    }
    for reason in [
        ContextMemoryExclusion::WithdrawnOrChanged,
        ContextMemoryExclusion::ConditionsChanged,
        ContextMemoryExclusion::Expired,
        ContextMemoryExclusion::ClockUncertain,
        ContextMemoryExclusion::SourceMissing,
        ContextMemoryExclusion::SourceCorrupt,
        ContextMemoryExclusion::SourceUnchecked,
    ] {
        let entries = [ContextMemoryEntry::Excluded {
            id: MemoryId::new(1).expect("id"),
            revision: MemoryRevision::FIRST,
            reason,
        }];
        let packet = with_memory(&entries);
        let bytes = ContextArchive::new(packet.clone())
            .encode()
            .expect("excluded");
        assert_eq!(
            ContextArchive::decode_with_digest(&bytes)
                .expect("excluded history")
                .0
                .recorded_packet(),
            &packet
        );
        assert!(
            ContextArchive::decode_with_digest(&changed(&bytes, |v| {
                v["history"]["health"] = 0.into();
            }))
            .is_err()
        );
    }
}

#[test]
fn lawful_context_that_fits_archive_but_not_complete_response_is_refused_without_truncation() {
    use kinetra_protocol::{
        AgentContextQueryRequest, AgentContextQueryResponse, AgentContextWireError,
        encode_agent_context_response,
    };
    let mut low = 3;
    let mut high = MAX_MEMORY_BODY_BYTES;
    let mut last = None;
    while low <= high {
        let middle = low + (high - low) / 2;
        let archive = ContextArchive::new(large_history(middle));
        match archive.encode() {
            Ok(bytes) => {
                last = Some((archive, bytes));
                low = middle + 1;
            }
            Err(ContextArchiveError::Capacity) => high = middle - 1,
            Err(error) => panic!("lawful history failed unexpectedly: {error}"),
        }
    }
    let (archive, bytes) = last.expect("some lawful histories fit");
    assert!(bytes.len() > MAX_CONTEXT_ARCHIVE_BYTES - 32);
    assert_eq!(
        ContextArchive::decode_with_digest(&bytes)
            .expect("independent complete history")
            .0,
        archive
    );
    let request = AgentContextQueryRequest::new(archive.recorded_packet().id(), task(), at(1))
        .expect("original request");
    let response = AgentContextQueryResponse::new(request, 1, std::time::Duration::ZERO, archive)
        .expect("domain relationships valid");
    assert!(matches!(
        encode_agent_context_response(&response),
        Err(AgentContextWireError::Capacity)
    ));
    assert_eq!(
        response
            .archive()
            .recorded_packet()
            .memory()
            .entries()
            .len(),
        8
    );
}
fn large_history(body_len: usize) -> ContextPacket {
    let body = format!("cup{}", "\n".repeat(body_len - 3));
    let tag = "t".repeat(64);
    let tags = vec![tag.as_str(); MAX_MEMORY_TAGS];
    let origin = TaskIdentity::new(
        TaskId::from_u128(u128::MAX),
        SessionId::from_u128(u128::MAX),
        scope().principal(),
        at(0),
        at(1_000_000_000),
    )
    .expect("origin");
    let sources = (0..4)
        .map(|n| {
            MemorySourceReference::new(
                scope(),
                origin,
                MemorySourceKind::Episode {
                    episode: EpisodeId::from_u128(u128::MAX - u128::try_from(n).expect("bounded")),
                    execution: ExecutionId::from_u128(u128::MAX),
                },
                [255; 32],
                StateVersion::new(u64::MAX),
                at(1),
            )
            .expect("source")
        })
        .collect::<Vec<_>>();
    let entries = (1..=8)
        .map(|id| ContextMemoryEntry::Historical {
            record: Box::new(
                MemoryRecord::new(
                    MemoryId::new(id).expect("id"),
                    MemoryRevision::FIRST,
                    scope(),
                    MemoryKind::Knowledge,
                    at(2),
                    MemoryRetention::new(wall(0), wall(100)).expect("retention"),
                    MemoryEvidence::RecordedFact,
                    None,
                    &body,
                    &tags,
                    &sources,
                )
                .expect("lawful record"),
            ),
            usage: ContextMemoryUse::Historical,
        })
        .collect::<Vec<_>>();
    with_memory(&entries)
}

#[test]
fn compact_context_is_lossless_and_preserves_independent_original_v1_bytes() {
    let packet = original_packet();
    let original = ContextArchive::new(packet.clone())
        .encode()
        .expect("original v1");
    let compact = ContextArchive::compact(packet.clone())
        .encode()
        .expect("complete compact v2");
    assert_eq!(
        u32::from_le_bytes(compact[8..12].try_into().expect("version")),
        2
    );
    let (decoded, digest) =
        ContextArchive::decode_with_digest(&compact).expect("complete compact reopen");
    assert_eq!(decoded.recorded_packet(), &packet);
    assert_eq!(decoded.encode().expect("unchanged compact bytes"), compact);
    assert_eq!(decoded.freshness(), ContextArchiveFreshness::Historical);
    assert_eq!(digest, <[u8; 32]>::from(Sha256::digest(&compact)));
    assert_eq!(
        ContextArchive::decode_with_digest(&original)
            .expect("old read")
            .0
            .encode()
            .expect("old exact bytes"),
        original
    );
    assert!(compact.len() < original.len());
    println!(
        "context_compact complete_packet=true lossless=true v1_exact_bytes=true v2_exact_bytes=true historical_only=true original_capacity=true provider=none"
    );
}
#[test]
fn compact_context_rejects_noncanonical_dictionary_and_bounded_expansion_attacks() {
    let original = ContextArchive::compact(original_packet())
        .encode()
        .expect("compact");
    for mode in 0..10 {
        let altered = changed(&original, |v| match mode {
            0 => v["keys"].as_array_mut().expect("dictionary").reverse(),
            1 => {
                v["keys"]
                    .as_array_mut()
                    .expect("dictionary")
                    .push(serde_json::json!("unused_key"));
            }
            2 => {
                v["packet"] = serde_json::json!({"99999":null});
            }
            3 => {
                v["packet"] = serde_json::json!({"$":"FF"});
            }
            4 => {
                v["packet"] = serde_json::json!({"$":"0"});
            }
            5 => {
                v["packet"] = serde_json::json!(vec![serde_json::json!({"0":null}); 5000]);
            }
            6 => {
                v["atoms"]
                    .as_array_mut()
                    .expect("atoms")
                    .push(serde_json::Value::Null);
            }
            7 => {
                v["packet"] = serde_json::json!({"@":99999});
            }
            8 => {
                v["atoms"] = serde_json::json!([{"@":0}]);
                v["packet"] = serde_json::json!({"@":0});
            }
            _ => {
                v["atoms"] = serde_json::json!([{"$":"00".repeat(1000)}]);
                v["packet"] = serde_json::json!(vec![serde_json::json!({"@":0}); 256]);
            }
        });
        if mode == 9 {
            assert!(matches!(
                ContextArchive::decode_with_digest(&altered),
                Err(ContextArchiveError::Capacity)
            ));
        } else {
            assert!(ContextArchive::decode_with_digest(&altered).is_err());
        }
    }
    println!(
        "context_compact_fault dictionary_rewrite=refused unused_keys=refused unknown_index=refused noncanonical_bytes=refused atom_cycles=refused unused_atoms=refused expansion_bounded=true provider=none"
    );
}
