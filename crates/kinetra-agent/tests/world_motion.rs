//! Actual bounded Agent frames -> retained World request -> simulated device -> sealed replay.
use kinetra_agent::*;
use kinetra_core::*;
use kinetra_protocol::{AgentCapabilitySnapshot as PublicSnapshot, *};
use kinetra_runtime::*;
use kinetra_sim::SimMobileBase;
use std::{convert::Infallible, io::Cursor, time::Duration};

const MAP: FrameId = FrameId::from_u128(2);
const BODY: FrameId = FrameId::from_u128(3);
const DEVICE: DeviceId = DeviceId::from_u128(4);
const CAP: CapabilityId = CapabilityId::from_u128(5);
const SKILL: SkillId = SkillId::from_u128(6);
const SESSION: SessionId = SessionId::from_u128(7);
const PRINCIPAL: PrincipalId = PrincipalId::from_u128(8);
const INVOCATION: InvocationId = InvocationId::from_u128(9);
const ENTITY: WorldEntityId = WorldEntityId::from_u128(10);
const SOURCE: StateSourceId = StateSourceId::from_u128(11);
const MOVE: ActionId = ActionId::from_u128(12);
const STOP: ActionId = ActionId::from_u128(13);
const FALLBACK: ActionId = ActionId::from_u128(14);
fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), n)
}
fn runtime() -> RuntimeId {
    RuntimeId::new(20).expect("runtime")
}
fn generation() -> RuntimeGenerationId {
    RuntimeGenerationId::new(21).expect("generation")
}
fn pose(x: f64) -> PlanarPose {
    PlanarPose::new(MAP, x, 0.0, 0.0).expect("pose")
}
fn verifier() -> MotionVerifier {
    MotionVerifier::new(MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01).expect("limits"))
}
fn frame_round_trip(frame: &AgentFrame, correlation: CorrelationId) -> AgentFrameEnvelope {
    let mut bytes = Vec::new();
    AgentFrameWriter::new(runtime(), generation())
        .write(&mut bytes, correlation, frame)
        .expect("encode bounded frame");
    AgentFrameReader::new(runtime(), generation())
        .read(&mut Cursor::new(bytes))
        .expect("decode bounded frame")
}
// A synthetic observation binding and model output, not a native camera or
// learned detector. Exercise the same publication lineage contract used by adapters.
#[derive(Clone, Copy)]
struct ObservationPayload(StateViewBinding<1>);
impl ModelStatePayload<1> for ObservationPayload {
    fn state_binding(&self) -> StateViewBinding<1> {
        self.0
    }
}
fn publish_synthetic_model_result(
    record: WorldEntityRecord,
    catalog: &mut WorldEntityCatalog<1>,
) -> (BoundedEventRecorder, WorldModelPublication) {
    let binding = StateViewBinding::new(StateViewLineage::new(
        time(1_000_000),
        [StateFieldLineage::new(
            StateFieldId::from_u128(70),
            StateSourceId::from_u128(71),
            StateVersion::new(1),
            time(0),
            time(3_000_000_000),
        )],
    ))
    .expect("accepted synthetic observation lineage");
    let input = ModelStateInput::new(
        ModelId::from_u128(72),
        ModelRevision::new(1).expect("revision"),
        InferenceId::from_u128(73),
        ExecutionId::from_u128(74),
        time(1_000_000),
        time(8_000_000),
        binding,
    )
    .expect("model input");
    let bound = BoundModelStateInput::new(input, ObservationPayload(binding)).expect("bound input");
    let result = BoundModelStateOutput::new(bound, [record], time(5_000_000))
        .expect("synthetic model output");
    let mut recorder = BoundedEventRecorder::new(
        EpisodeId::from_u128(75),
        EventBufferCapacity::new(8).expect("capacity"),
    );
    let [publication] = catalog
        .publish_model_frame_with_full_recording(
            &result,
            SOURCE,
            [EventId::from_u128(76)],
            EventId::from_u128(77),
            &mut recorder,
            time(5_000_000),
        )
        .expect("model-bound accepted World publication");
    (recorder, publication)
}

#[derive(Debug)]
struct Evidence;
impl CapabilityEvidenceSource for Evidence {
    type Error = Infallible;
    fn evidence(
        &mut self,
        _: CapabilityId,
        _: Timestamp,
    ) -> Result<CapabilityEvidence, Self::Error> {
        Ok(CapabilityEvidence::new(
            Health::new(HealthStatus::Healthy, time(0)),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            None,
            time(3_000_000_000),
        )
        .expect("evidence"))
    }
}
struct Fixture {
    service: LocalAgentService<Evidence>,
    owner: WorldMotionExecutionOrchestrator,
    catalog: WorldEntityCatalog<1>,
    publication: BoundedEventRecorder,
    origin: WorldModelPublication,
    profile: WorldMotionProfile,
}
fn fixture(expiry: u64) -> Fixture {
    fixture_with_publication(expiry, 64, |publication| publication)
}
fn fixture_with_publication(
    expiry: u64,
    capacity: usize,
    transform: impl FnOnce(WorldModelPublication) -> WorldModelPublication,
) -> Fixture {
    let capability = CapabilityDescriptor::new(
        CAP,
        DEVICE,
        LifecycleState::Running,
        OperatingMode::Autonomous,
        false,
    );
    let descriptor = SkillDescriptor::new(
        SKILL,
        SkillRevision::new(1).expect("revision"),
        &[CAP],
        SkillRequirementLimit::new(1).expect("limit"),
        CancellationSupport::Supported,
    )
    .expect("descriptor");
    let mut caps = CapabilityRegistry::new(RegistryCapacity::new(1).expect("capacity"));
    caps.register(capability).expect("capability");
    let mut skills = SkillRegistry::new(
        RegistryCapacity::new(1).expect("capacity"),
        SkillRequirementLimit::new(1).expect("limit"),
    );
    skills.register(descriptor.clone(), &caps).expect("skill");
    let edge =
        AgentEdge::new(caps, skills, RegistryCapacity::new(1).expect("capacity")).expect("edge");
    let session = AgentSession::new(
        edge,
        PRINCIPAL,
        SessionLease::new(SESSION, time(0), time(2_500_000_000)).expect("lease"),
    );
    let profile =
        WorldMotionProfile::new(MAP, WorldEntityConfidence::new(0.8).expect("confidence"));
    let mut routes = SkillRouteTable::new(1).expect("capacity");
    routes
        .register(SkillRoute::world_motion(SKILL, profile))
        .expect("route");
    let adapter = LocalAgentAdapter::new(session, Evidence, routes);
    let manifest = CapabilityManifestSnapshot::new(&[capability], &[descriptor]).expect("manifest");
    let service =
        LocalAgentService::try_new(adapter, PublicSnapshot::from_manifest(&manifest), SESSION)
            .expect("service");
    let record = WorldEntityRecord::new(
        ENTITY,
        WorldEntityClass::Landmark,
        WorldEntityGeometry::point(pose(0.25)),
        WorldEntityConfidence::new(0.9).expect("confidence"),
        StateVersion::new(1),
        SOURCE,
        time(0),
        time(expiry),
    )
    .expect("record");
    let mut catalog = WorldEntityCatalog::<1>::new().expect("catalog");
    let (publication, origin) = publish_synthetic_model_result(record, &mut catalog);
    let mut owner = WorldMotionExecutionOrchestrator::new(
        EpisodeId::from_u128(30),
        EventBufferCapacity::new(capacity).expect("capacity"),
        EventId::from_u128(1),
        MoveToPolicy::new(
            PolicyId::from_u128(31),
            BODY,
            LinearControllerConfig::new(1.0, 1.0, 0.01).expect("linear"),
            AngularControllerConfig::new(1.0, 1.0, 0.01).expect("angular"),
        ),
        MotionSafetyRuntime::new(
            SafetyRuleId::from_u128(32),
            WorkspaceLimitRule::new(SafetyRuleId::from_u128(33), MAP, -5.0, 5.0, -5.0, 5.0)
                .expect("workspace"),
            VelocityLimitRule::new(SafetyRuleId::from_u128(34), BODY, 0.25, 0.25, 0.25)
                .expect("velocity"),
        ),
        verifier(),
        profile,
    );
    owner
        .bind_model_publication(transform(origin))
        .expect("bind accepted model publication");
    Fixture {
        service,
        owner,
        catalog,
        publication,
        origin,
        profile,
    }
}
fn original_world_selection(response: &AgentStateResponse) -> WorldEntitySelection {
    let AgentState::WorldScene(scene) = response.state() else {
        panic!("World scene");
    };
    let version = scene
        .entity(ENTITY)
        .expect("original read entity")
        .version();
    response
        .select_world_entity_at(
            SESSION,
            scene.scene_revision(),
            ENTITY,
            version,
            time(20_000_000),
        )
        .expect("original World selection remains fresh at invocation time")
}
fn read_and_invoke(fixture: &mut Fixture, deadline: u64) -> AgentInvocationAccepted {
    assert_eq!(fixture.publication.events().count(), 2);
    let _ = verify_source_frames(fixture);
    assert_eq!(fixture.publication.loss(), None);
    let discovery_correlation = CorrelationId::new(39).expect("discovery correlation");
    let discovery = fixture
        .service
        .handle(frame_round_trip(
            &AgentFrame::CapabilityRequest(AgentCapabilityRequest::new(SESSION).expect("request")),
            discovery_correlation,
        ))
        .expect("discovery")
        .expect("snapshot");
    let AgentFrame::CapabilitySnapshot {
        session_id,
        snapshot,
    } = frame_round_trip(discovery.frame(), discovery_correlation).into_frame()
    else {
        panic!("discovery response");
    };
    assert_eq!(session_id, SESSION);
    let (skill, profile) = snapshot
        .skills()
        .iter()
        .find_map(|skill| match snapshot.arguments_for(skill.skill_id()) {
            Some(AgentSkillArguments::WorldMoveTo(profile)) => Some((skill, profile)),
            _ => None,
        })
        .expect("discoverable World skill");
    assert_eq!(profile.control_frame(), MAP);
    assert_eq!(
        profile.minimum_confidence(),
        kinetra_core::WorldEntityConfidence::new(0.8).expect("confidence")
    );
    let pose_store = RobotStateStore::<PlanarPose, 1>::new().expect("pose store");
    let velocity_store = RobotStateStore::<PlanarVelocity, 1>::new().expect("velocity store");
    let mut source = RuntimeStateSource::new(
        &pose_store,
        StateFieldId::from_u128(40),
        &velocity_store,
        StateFieldId::from_u128(41),
        &fixture.catalog,
    );
    let correlation = CorrelationId::new(42).expect("correlation");
    let envelope = frame_round_trip(
        &AgentFrame::StateRequest(
            AgentStateRequest::new(SESSION, AgentStateQuery::WorldScene, time(10_000_000))
                .expect("read request"),
        ),
        correlation,
    );
    let response = fixture
        .service
        .handle_state(envelope, &mut source)
        .expect("read accepted local catalog")
        .expect("response");
    let AgentFrame::StateResponse(response) =
        frame_round_trip(response.frame(), correlation).into_frame()
    else {
        panic!("state response");
    };
    let selection = original_world_selection(&response);
    assert!(selection.record().confidence().get() >= profile.minimum_confidence().get());
    let request = AgentInvocationRequest::new(
        SESSION,
        INVOCATION,
        correlation,
        skill.skill_id(),
        skill.revision(),
        time(20_000_000),
        time(deadline),
        AgentInvocationArguments::WorldMoveTo(selection),
    )
    .expect("invocation");
    let response = fixture
        .service
        .handle(frame_round_trip(
            &AgentFrame::InvokeSkill(request),
            correlation,
        ))
        .expect("semantic admission")
        .expect("acceptance");
    let AgentFrame::InvocationAccepted(accepted) =
        frame_round_trip(response.frame(), correlation).into_frame()
    else {
        panic!("acceptance");
    };
    assert_eq!(accepted.execution_id(), ExecutionId::from_u128(1));
    accepted
}
fn admission() -> (
    AuthorityDecision,
    MotionAdmissionConfig,
    StateSnapshot<PlanarPose>,
) {
    (
        AuthorityDecision::Allow {
            evaluation: AuthorityEvaluation::new(
                AuthorityId::from_u128(50),
                PRINCIPAL,
                CAP,
                DEVICE,
                time(50_000_000),
                time(3_000_000_000),
            )
            .expect("authority"),
        },
        MotionAdmissionConfig::new(
            time(100_000_000),
            PermitValidity::new(
                time(125_000_000),
                time(3_000_000_000),
                PermitUseLimit::new(3).expect("movement, arrival Stop, fault Stop"),
            )
            .expect("validity"),
            OrphanBehavior::ControlledStop,
            SessionLease::new(SESSION, time(0), time(2_500_000_000)).expect("lease"),
        ),
        StateSnapshot::with_ttl(
            pose(0.0),
            StateVersion::new(1),
            SOURCE,
            time(0),
            Duration::from_secs(2),
        )
        .expect("state"),
    )
}
fn change_scene(fixture: &mut Fixture, at: u64) {
    let old = fixture.catalog.get(ENTITY).expect("record");
    let replacement = WorldEntityRecord::new(
        ENTITY,
        old.class(),
        old.geometry(),
        old.confidence(),
        StateVersion::new(2),
        SOURCE,
        time(at),
        time(3_000_000_000),
    )
    .expect("replacement");
    fixture
        .catalog
        .publish_frame_with_full_recording(
            [replacement],
            [EventId::from_u128(78)],
            EventId::from_u128(79),
            &mut fixture.publication,
            ExecutionId::from_u128(74),
            time(at),
        )
        .expect("recorded update");
}
fn verify_source_frames(fixture: &Fixture) -> Vec<ExecutionEvent> {
    let mut bytes = Vec::new();
    {
        let mut writer = EpisodeStreamWriter::<_, 8>::new(
            &mut bytes,
            runtime(),
            generation(),
            fixture.publication.episode_id(),
            ExecutionId::from_u128(74),
        )
        .expect("source stream");
        for (index, event) in fixture.publication.events().enumerate() {
            writer
                .append(event, index as u64 + 1)
                .expect("complete frame entry/commit");
        }
    }
    let recovered = EpisodeStreamRecovery::<8>::read_from(&mut bytes.as_slice())
        .expect("recover source prefix");
    assert_eq!(recovered.status(), EpisodeStreamStatus::Unfinished);
    let replay = CausalReplay::replay_world_catalog::<1, _>(
        recovered.events().iter(),
        fixture.publication.loss(),
    )
    .expect("reconstruct committed source scene");
    assert_eq!(
        replay.catalog().scene_revision(),
        fixture.catalog.scene_revision()
    );
    assert_eq!(replay.catalog().get(ENTITY), fixture.catalog.get(ENTITY));
    assert_eq!(replay.events_replayed(), fixture.publication.len());
    assert_eq!(
        replay.frames_committed(),
        usize::try_from(fixture.catalog.scene_revision().get()).expect("small fixture revision")
    );
    recovered.events().to_vec()
}

fn seal_replay(
    owner: &WorldMotionExecutionOrchestrator,
    profile: WorldMotionProfile,
    source_events: &[ExecutionEvent],
    source_count: u64,
    source_loss: Option<EventLoss>,
) -> ReplaySummary {
    let events: Vec<_> = owner.events().copied().collect();
    let ExecutionEventPayload::WorldModelPublicationBound { publication } = events[0].payload()
    else {
        panic!("complete publication precedes admission in the owner Episode");
    };
    assert_eq!(
        publication.input().execution_id(),
        ExecutionId::from_u128(74)
    );
    assert_eq!(events[0].execution_id(), ExecutionId::from_u128(1));
    let count = events.len() as u64;
    let archive = EpisodeArchive::<64, 1>::new(runtime(), generation(), events, count, None)
        .expect("complete archive");
    WorldSourceHistory::new(source_events, source_count, source_loss)
        .expect("loss-free producer-bound prefix before sealing");
    let source = WorldSourceArchive::<8>::new(
        runtime(),
        generation(),
        source_events.to_vec(),
        source_count,
    )
    .expect("structural source prefix");
    let bundle = WorldEpisodeArchive::<64, 8, 1>::new(archive, source)
        .expect("separate source and consumer Episodes in one generation");
    let bytes = bundle.encode().expect("seal both members");
    let reopened = WorldEpisodeArchive::<64, 8, 1>::read_from(&mut Cursor::new(&bytes))
        .expect("reopen complete bounded bundle");
    assert_eq!(reopened.encode().expect("canonical re-encode"), bytes);
    assert_eq!(reopened.source().events(), source_events);
    let decoded = reopened.execution();
    let config = WorldReplayConfig::new(profile, verifier()).with_model_publication();
    let replay = CausalReplay::replay_world(
        ExecutionId::from_u128(1),
        decoded.events().iter(),
        owner.event_loss(),
        config,
    )
    .expect("geometry-complete physical replay");
    let source = WorldSourceHistory::new(reopened.source().events(), source_count, source_loss)
        .expect("decoded producer-bound source prefix");
    let joined = CausalReplay::replay_world_with_source::<1>(
        ExecutionId::from_u128(1),
        decoded.events(),
        owner.event_loss(),
        source,
        config,
    )
    .expect("source-linked selection and every actual World check");
    assert_eq!(joined.phase(), replay.phase());
    verify_linked_source_mutations(decoded.events(), source_events, &publication, &config);
    verify_publication_mutations(decoded.events(), &publication, &config);
    replay
}
fn initial_source_with(
    source: &[ExecutionEvent],
    record: WorldEntityRecord,
    published_at: Timestamp,
    execution: ExecutionId,
) -> Vec<ExecutionEvent> {
    let payload = source[0].payload();
    let ExecutionEventPayload::WorldFrameEntity { entry } = payload else {
        panic!("initial source entry");
    };
    let original = entry.frame();
    let frame = WorldFrameMetadata::new(
        original.commit_id(),
        original.previous_revision(),
        original.revision(),
        1,
        published_at,
    )
    .expect("boundary");
    vec![
        ExecutionEvent::new(
            source[0].event_id(),
            source[0].episode_id(),
            execution,
            EventSequence::FIRST,
            published_at,
            ExecutionEventPayload::WorldFrameEntity {
                entry: WorldFrameEntity::new(frame, 0, record).expect("entry"),
            },
        )
        .expect("event"),
        ExecutionEvent::new(
            frame.commit_id(),
            source[0].episode_id(),
            execution,
            EventSequence::new(1),
            published_at,
            ExecutionEventPayload::WorldFrameCommitted { frame },
        )
        .expect("commit"),
    ]
}
fn verify_linked_source_mutations(
    owner: &[ExecutionEvent],
    source: &[ExecutionEvent],
    publication: &WorldModelPublication,
    config: &WorldReplayConfig,
) {
    let run = |events: &[ExecutionEvent]| {
        CausalReplay::replay_world_with_source::<1>(
            ExecutionId::from_u128(1),
            owner,
            None,
            WorldSourceHistory::new(events, events.len() as u64, None).expect("bounded source"),
            *config,
        )
    };
    let record = publication.selection().record();
    let changed = WorldEntityRecord::new(
        record.entity_id(),
        record.class(),
        WorldEntityGeometry::point(pose(0.5)),
        record.confidence(),
        record.version(),
        record.source(),
        record.observed_at(),
        record.valid_until(),
    )
    .expect("valid geometry substitution");
    let substituted = initial_source_with(
        source,
        changed,
        publication.published_at(),
        publication.input().execution_id(),
    );
    assert!(CausalReplay::replay_world_catalog::<1, _>(substituted.iter(), None).is_ok());
    assert!(matches!(
        run(&substituted),
        Err(WorldHistoryReplayError::Selection)
    ));
    let foreign = initial_source_with(
        source,
        record,
        publication.published_at(),
        ExecutionId::from_u128(99),
    );
    assert!(matches!(
        run(&foreign),
        Err(WorldHistoryReplayError::SourceIdentity)
    ));
    let wrong_publication = initial_source_with(
        source,
        record,
        time(3_000_000),
        publication.input().execution_id(),
    );
    assert!(matches!(
        run(&wrong_publication),
        Err(WorldHistoryReplayError::Selection)
    ));
    let foreign_time = |at: Timestamp| {
        Timestamp::from_nanos(ClockDomain::simulation(2).expect("clock"), at.as_nanos())
    };
    let foreign_record = WorldEntityRecord::new(
        record.entity_id(),
        record.class(),
        record.geometry(),
        record.confidence(),
        record.version(),
        record.source(),
        foreign_time(record.observed_at()),
        foreign_time(record.valid_until()),
    )
    .expect("coherent foreign source");
    let foreign_clock = initial_source_with(
        source,
        foreign_record,
        foreign_time(publication.published_at()),
        publication.input().execution_id(),
    );
    assert!(CausalReplay::replay_world_catalog::<1, _>(foreign_clock.iter(), None).is_ok());
    assert!(matches!(
        run(&foreign_clock),
        Err(WorldHistoryReplayError::Time(_))
    ));

    assert!(matches!(
        WorldSourceHistory::new(&source[..source.len() - 1], source.len() as u64, None),
        Err(WorldHistoryReplayError::SourceCount)
    ));
    assert!(matches!(
        run(&source[..source.len() - 1]),
        Err(WorldHistoryReplayError::Source(
            WorldCatalogReplayError::IncompleteFrame
        ))
    ));
    if source.len() > 2 {
        // An independently valid initial prefix omits a recorded scene replacement;
        // the owner's claimed changed-scene projection must contradict it.
        assert!(CausalReplay::replay_world_catalog::<1, _>(source[..2].iter(), None).is_ok());
        assert!(matches!(
            run(&source[..2]),
            Err(WorldHistoryReplayError::Projection)
        ));
    }
}

fn verify_publication_mutations(
    events: &[ExecutionEvent],
    publication: &WorldModelPublication,
    config: &WorldReplayConfig,
) {
    let first = events[0];
    let changed_record = WorldEntityRecord::new(
        publication.selection().record().entity_id(),
        WorldEntityClass::Object,
        publication.selection().record().geometry(),
        publication.selection().record().confidence(),
        publication.selection().record().version(),
        publication.selection().record().source(),
        publication.selection().record().observed_at(),
        publication.selection().record().valid_until(),
    )
    .expect("different valid record");
    let changed = WorldModelPublication::new(
        WorldEntitySelection::new(changed_record, publication.selection().scene_revision()),
        publication.input(),
        publication.completed_at(),
        publication.published_at(),
        publication.payload_valid_until(),
    )
    .expect("structurally coherent substitution");
    let mut altered = events.to_vec();
    altered[0] = ExecutionEvent::new(
        first.event_id(),
        first.episode_id(),
        first.execution_id(),
        first.sequence(),
        first.recorded_at(),
        ExecutionEventPayload::WorldModelPublicationBound {
            publication: changed,
        },
    )
    .expect("changed event");
    assert!(matches!(
        CausalReplay::replay_world(ExecutionId::from_u128(1), altered.iter(), None, *config),
        Err(ReplayError::WorldEvidence(
            WorldReplayViolation::PublicationContract
        ))
    ));
    let omitted: Vec<_> = events
        .iter()
        .skip(1)
        .enumerate()
        .map(|(index, event)| {
            ExecutionEvent::new(
                event.event_id(),
                event.episode_id(),
                event.execution_id(),
                EventSequence::new(index as u64),
                event.recorded_at(),
                event.payload(),
            )
            .expect("renumber")
        })
        .collect();
    assert!(matches!(
        CausalReplay::replay_world(ExecutionId::from_u128(1), omitted.iter(), None, *config),
        Err(ReplayError::WorldEvidence(
            WorldReplayViolation::PublicationContract
        ))
    ));
    let mut duplicate = events.to_vec();
    duplicate.insert(
        1,
        ExecutionEvent::new(
            EventId::from_u128(999),
            first.episode_id(),
            first.execution_id(),
            EventSequence::new(1),
            first.recorded_at(),
            first.payload(),
        )
        .expect("duplicate witness"),
    );
    let duplicate: Vec<_> = duplicate
        .iter()
        .enumerate()
        .map(|(index, event)| {
            ExecutionEvent::new(
                event.event_id(),
                event.episode_id(),
                event.execution_id(),
                EventSequence::new(index as u64),
                event.recorded_at(),
                event.payload(),
            )
            .expect("renumber")
        })
        .collect();
    assert!(matches!(
        CausalReplay::replay_world(ExecutionId::from_u128(1), duplicate.iter(), None, *config),
        Err(ReplayError::WorldEvidence(
            WorldReplayViolation::PublicationContract
        ))
    ));
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scenario {
    Normal,
    SceneChanged,
    Expired,
}
fn execute(scenario: Scenario) {
    let _ = execute_fixture(scenario);
}
#[allow(clippy::too_many_lines)] // One measured flight from actual public reads through physical outcome and receipt frames.
fn execute_fixture(scenario: Scenario) -> Fixture {
    let expiry = if scenario == Scenario::Expired {
        1_200_000_000
    } else {
        3_000_000_000
    };
    let deadline = expiry.min(2_400_000_000);
    let mut fixture = fixture(expiry);
    let accepted = read_and_invoke(&mut fixture, deadline);
    let (authority, config, initial) = admission();
    let current = WorldMotionProjection::from_catalog(&fixture.catalog, ENTITY);
    assert!(matches!(
        fixture.service.begin_world_owner(
            INVOCATION,
            &mut fixture.owner,
            authority,
            &initial,
            config,
            current
        ),
        Ok(MotionStepOutcome::Advanced(()))
    ));
    let mut device = SimMobileBase::new(DEVICE, MAP, BODY, pose(0.0), time(0)).expect("simulation");
    fixture
        .owner
        .dispatch(
            MOVE,
            FALLBACK,
            &initial,
            MotionPolicyDeadline::new(time(2_400_000_000)),
            MotionCycleTiming::new(
                time(150_000_000),
                time(175_000_000),
                time(190_000_000),
                time(200_000_000),
            )
            .expect("cycle"),
            current,
            &mut device,
        )
        .expect("move");
    let arrival_at = time(1_200_000_000);
    device.advance_to(arrival_at).expect("simulate motion");
    let MotionStepOutcome::Advanced(MotionObservationProgress::Continue(moving)) = fixture
        .owner
        .observe(&device, arrival_at)
        .expect("feedback")
    else {
        panic!("moving observation");
    };
    assert!((moving.pose().x_meters() - 0.25).abs() < 1.0e-12);
    assert!(!moving.velocity().is_stationary());
    let arrived = StateSnapshot::with_ttl(
        moving.pose(),
        StateVersion::new(2),
        SOURCE,
        arrival_at,
        Duration::from_secs(1),
    )
    .expect("arrival state");
    if scenario == Scenario::SceneChanged {
        change_scene(&mut fixture, 1_200_000_000);
    }
    let current = WorldMotionProjection::from_catalog(&fixture.catalog, ENTITY);
    fixture
        .owner
        .dispatch(
            STOP,
            FALLBACK,
            &arrived,
            MotionPolicyDeadline::new(time(2_400_000_000)),
            MotionCycleTiming::new(arrival_at, arrival_at, arrival_at, arrival_at)
                .expect("stop timing"),
            current,
            &mut device,
        )
        .expect("stop");
    let feedback = device.observe().expect("simulated physical feedback");
    assert!(feedback.velocity().is_stationary());
    fixture
        .owner
        .observe(&device, arrival_at)
        .expect("record Stop feedback");
    let result = fixture
        .owner
        .verify(
            current,
            MotionVerificationTiming::new(time(1_210_000_000), time(1_220_000_000))
                .expect("verification time"),
            ActionId::from_u128(60),
            &arrived,
            MotionFallbackTiming::new(
                time(1_210_000_000),
                time(1_210_000_000),
                time(1_210_000_000),
                time(1_210_000_000),
            )
            .expect("fallback timing"),
            &mut device,
        )
        .expect("verification");
    let sources = verify_source_frames(&fixture);
    let replay = seal_replay(
        &fixture.owner,
        fixture.profile,
        &sources,
        fixture.publication.len() as u64,
        fixture.publication.loss(),
    );
    let (outcome, status, completed) = if scenario == Scenario::Normal {
        assert!(matches!(
            result,
            MotionStepOutcome::Advanced(WorldMotionVerificationProgress::Completed)
        ));
        assert_eq!(
            fixture
                .owner
                .completed_receipt()
                .expect("measured receipt")
                .conclusion(),
            VerificationConclusion::Verified
        );
        assert_eq!(replay.phase(), ReplayPhase::Completed);
        (SkillRunOutcome::Succeeded, ChildStatus::Succeeded, 1)
    } else {
        assert!(matches!(result, MotionStepOutcome::Terminated(_)));
        assert!(fixture.owner.completed_receipt().is_none());
        assert_eq!(
            replay.termination(),
            fixture
                .owner
                .terminal_receipt()
                .map(ExecutionTerminalReceipt::termination)
        );
        assert!(fixture.owner.events().any(|e| matches!(
            e.payload(),
            ExecutionEventPayload::FallbackVerified {
                conclusion: VerificationConclusion::Verified,
                ..
            }
        )));
        (SkillRunOutcome::Failed, ChildStatus::Failed, 0)
    };
    // One direct World Skill effect: publish only the physical outcome already
    // assessed above and independently validated from the sealed Episode.
    let ledger = ChildLedgerEntry::new(
        ChildIdentityReservation::new(
            PlanStepIndex::new(0),
            ChildRole::Primary,
            accepted.execution_id(),
            IntentId::from_u128(1),
        ),
        status,
    );
    fixture
        .service
        .settle(
            INVOCATION,
            SkillRunReceipt::new(
                accepted.execution_id(),
                INVOCATION,
                outcome,
                time(1_220_000_000),
                PlanStepCount::new(completed),
                vec![ledger].into_boxed_slice(),
            ),
        )
        .expect("publish measured outcome");
    let correlation = CorrelationId::new(61).expect("correlation");
    let response = fixture
        .service
        .poll(INVOCATION, correlation)
        .expect("poll")
        .expect("terminal response");
    let AgentFrame::InvocationReceipt(receipt) =
        frame_round_trip(response.frame(), correlation).into_frame()
    else {
        panic!("receipt frame");
    };
    assert_eq!(receipt.outcome(), outcome);
    assert_eq!(receipt.execution_id(), accepted.execution_id());
    fixture
}
#[test]
fn framed_world_skill_moves_stops_verifies_seals_replays_and_returns_receipt() {
    execute(Scenario::Normal);
}
#[test]
fn framed_world_skill_scene_change_after_movement_stops_and_returns_failure() {
    execute(Scenario::SceneChanged);
}
#[test]
fn framed_world_skill_exclusive_expiry_after_movement_stops_and_returns_failure() {
    execute(Scenario::Expired);
}
#[test]
fn framed_world_skill_changed_selection_before_activation_never_issues_a_permit() {
    let mut fixture = fixture(3_000_000_000);
    read_and_invoke(&mut fixture, 2_400_000_000);
    // Accepted replacement is newer even before the owner starts; its changed
    // revision invalidates the Agent's retained read selection.
    change_scene(&mut fixture, 30_000_000);
    let sources = verify_source_frames(&fixture);
    let (authority, config, initial) = admission();
    assert!(matches!(
        fixture.service.begin_world_owner(
            INVOCATION,
            &mut fixture.owner,
            authority,
            &initial,
            config,
            WorldMotionProjection::from_catalog(&fixture.catalog, ENTITY)
        ),
        Ok(MotionStepOutcome::Terminated(_))
    ));
    assert!(!fixture.owner.events().any(|e| matches!(
        e.payload(),
        ExecutionEventPayload::PermitIssued { .. } | ExecutionEventPayload::Dispatched { .. }
    )));
    seal_replay(
        &fixture.owner,
        fixture.profile,
        &sources,
        fixture.publication.len() as u64,
        fixture.publication.loss(),
    );
}

#[test]
fn publication_binding_is_immutable_before_admission_and_preserves_original_inference() {
    let mut fixture = fixture(3_000_000_000);
    assert!(matches!(
        fixture.owner.bind_model_publication(fixture.origin),
        Err(MotionExecutionError::WorldPublicationMismatch)
    ));
    assert_eq!(fixture.owner.events().count(), 0);
    assert_eq!(
        fixture.origin.input().inference_id(),
        InferenceId::from_u128(73)
    );
    assert_eq!(
        fixture.origin.input().execution_id(),
        ExecutionId::from_u128(74)
    );
}

#[test]
fn publication_wire_preserves_geometry_lineage_and_rejects_corruption() {
    let fixture = fixture(3_000_000_000);
    let event = ExecutionEvent::new(
        EventId::from_u128(1),
        EpisodeId::from_u128(30),
        ExecutionId::from_u128(1),
        EventSequence::FIRST,
        time(20_000_000),
        ExecutionEventPayload::WorldModelPublicationBound {
            publication: fixture.origin,
        },
    )
    .expect("event");
    let wire = encode_execution_event(&event).expect("encode");
    assert_eq!(decode_execution_event(wire.clone()).expect("decode"), event);
    for mutation in 0..6 {
        let mut malformed = wire.clone();
        let Some(wire::execution_event::Payload::WorldModelPublicationBound(value)) =
            malformed.payload.as_mut()
        else {
            panic!("publication");
        };
        match mutation {
            0 => value.input = None,
            1 => {
                value.published_at = value.completed_at.as_ref().map(|at| wire::Timestamp {
                    nanos: at.nanos - 1,
                    ..at.clone()
                });
            }
            2 => {
                value.completed_at = value
                    .input
                    .as_ref()
                    .and_then(|input| input.deadline.clone());
            }
            3 => value.selection.as_mut().expect("selection").scene_revision = 0,
            4 => {
                value.payload_valid_until = Some(wire::Timestamp {
                    nanos: 2_000_000_000,
                    ..value.published_at.clone().expect("time")
                });
            }
            _ => value.input.as_mut().expect("input").inference_id = vec![0; 16],
        }
        assert!(decode_execution_event(malformed).is_err());
    }
}

#[test]
fn mismatched_publication_and_insufficient_journal_do_not_claim_agent_invocation() {
    let replace_scene = |publication: WorldModelPublication| {
        WorldModelPublication::new(
            WorldEntitySelection::new(
                publication.selection().record(),
                WorldSceneRevision::new(99),
            ),
            publication.input(),
            publication.completed_at(),
            publication.published_at(),
            publication.payload_valid_until(),
        )
        .expect("structurally valid different scene")
    };
    for mismatch in [true, false] {
        let mut fixture = if mismatch {
            fixture_with_publication(3_000_000_000, 64, replace_scene)
        } else {
            fixture_with_publication(3_000_000_000, 19, |p| p)
        };
        read_and_invoke(&mut fixture, 2_400_000_000);
        let (authority, config, initial) = admission();
        let current = WorldMotionProjection::from_catalog(&fixture.catalog, ENTITY);
        let result = fixture.service.begin_world_owner(
            INVOCATION,
            &mut fixture.owner,
            authority,
            &initial,
            config,
            current,
        );
        assert!(matches!(
            result,
            Err(AgentServiceError::Adapter(AgentAdapterError::Owner(
                MotionExecutionError::WorldPublicationMismatch | MotionExecutionError::Recording(_)
            )))
        ));
        assert_eq!(fixture.owner.events().count(), 0);
        assert_eq!(fixture.owner.event_loss(), None);
        let mut replacement = fixture_with_publication(3_000_000_000, 64, |p| p).owner;
        assert!(matches!(
            fixture.service.begin_world_owner(
                INVOCATION,
                &mut replacement,
                authority,
                &initial,
                config,
                current
            ),
            Ok(MotionStepOutcome::Advanced(()))
        ));
    }
}

#[test]
fn full_source_frame_wire_rejects_malformed_boundary_ordinal_geometry_and_commit() {
    let fixture = fixture(3_000_000_000);
    let events: Vec<_> = fixture.publication.events().copied().collect();
    for event in &events {
        assert_eq!(
            decode_execution_event(encode_execution_event(event).expect("encode")).expect("decode"),
            *event
        );
    }
    let encoded = encode_execution_event(&events[0]).expect("entry");
    for mutation in 0..5 {
        let mut changed = encoded.clone();
        let Some(wire::execution_event::Payload::WorldFrameEntity(entry)) =
            changed.payload.as_mut()
        else {
            panic!("entry");
        };
        match mutation {
            0 => entry.frame.as_mut().expect("frame").entity_count = 65,
            1 => entry.frame.as_mut().expect("frame").revision = 3,
            2 => entry.index = 1,
            3 => entry.record.as_mut().expect("record").geometry = None,
            _ => entry.frame.as_mut().expect("frame").commit_event_id = vec![0; 16],
        }
        assert!(decode_execution_event(changed).is_err());
    }
    let mut commit = encode_execution_event(&events[1]).expect("commit");
    commit.event_id = vec![99; 16];
    assert!(decode_execution_event(commit).is_err());
}

#[test]
fn source_history_requires_actual_producer_count_loss_free_prefix_and_bounded_storage() {
    let fixture = fixture(3_000_000_000);
    let source = verify_source_frames(&fixture);
    assert!(matches!(
        WorldSourceHistory::new(&[], 0, None),
        Err(WorldHistoryReplayError::Bound)
    ));
    assert!(matches!(
        WorldSourceHistory::new(&source, 99, None),
        Err(WorldHistoryReplayError::SourceCount)
    ));
    let mut lossy = BoundedEventRecorder::new(
        fixture.publication.episode_id(),
        EventBufferCapacity::new(1).expect("capacity"),
    );
    for event in &source {
        lossy
            .record(
                event.event_id(),
                event.execution_id(),
                event.recorded_at(),
                event.payload(),
            )
            .expect("explicit overwrite produces loss evidence");
    }
    assert!(lossy.loss().is_some());
    assert!(matches!(
        WorldSourceHistory::new(&source, source.len() as u64, lossy.loss()),
        Err(WorldHistoryReplayError::Source(_))
    ));
    let oversized = vec![source[0]; MAX_WORLD_CATALOG_REPLAY_EVENTS + 1];
    assert!(matches!(
        WorldSourceHistory::new(&oversized, oversized.len() as u64, None),
        Err(WorldHistoryReplayError::Bound)
    ));
}

#[test]
fn independently_valid_source_change_at_decision_time_rejects_old_execution_projection() {
    let mut fixture = execute_fixture(Scenario::Normal);
    let owner: Vec<_> = fixture.owner.events().copied().collect();
    assert_eq!(
        CausalReplay::replay_world(
            ExecutionId::from_u128(1),
            owner.iter(),
            None,
            WorldReplayConfig::new(fixture.profile, verifier()).with_model_publication()
        )
        .expect("independently valid measured execution")
        .phase(),
        ReplayPhase::Completed
    );
    // Deliberately contradictory independent history: a replacement committed
    // at the owner's arrival decision, while that owner retained the old scene.
    change_scene(&mut fixture, 1_200_000_000);
    let source = verify_source_frames(&fixture);
    assert!(matches!(
        CausalReplay::replay_world_with_source::<1>(
            ExecutionId::from_u128(1),
            &owner,
            None,
            WorldSourceHistory::new(&source, fixture.publication.len() as u64, None)
                .expect("valid independent source"),
            WorldReplayConfig::new(fixture.profile, verifier()).with_model_publication()
        ),
        Err(WorldHistoryReplayError::Projection)
    ));
}

#[test]
fn future_source_update_does_not_retroactively_change_verified_execution() {
    let mut fixture = execute_fixture(Scenario::Normal);
    let owner: Vec<_> = fixture.owner.events().copied().collect();
    change_scene(&mut fixture, 2_000_000_000);
    let source = verify_source_frames(&fixture);
    assert_eq!(fixture.catalog.scene_revision(), WorldSceneRevision::new(2));
    let summary = CausalReplay::replay_world_with_source::<1>(
        ExecutionId::from_u128(1),
        &owner,
        None,
        WorldSourceHistory::new(
            &source,
            fixture.publication.len() as u64,
            fixture.publication.loss(),
        )
        .expect("complete later source history"),
        WorldReplayConfig::new(fixture.profile, verifier()).with_model_publication(),
    )
    .expect("past execution uses its actual past scene");
    assert_eq!(summary.phase(), ReplayPhase::Completed);
}

#[test]
fn saved_world_bundle_reopens_and_replays_both_actual_evidence_members() {
    let fixture = execute_fixture(Scenario::Normal);
    let events: Vec<_> = fixture.owner.events().copied().collect();
    let count = events.len() as u64;
    let source = verify_source_frames(&fixture);
    let bundle = WorldEpisodeArchive::<64, 8, 1>::new(
        EpisodeArchive::new(runtime(), generation(), events, count, None)
            .expect("physical evidence"),
        WorldSourceArchive::new(
            runtime(),
            generation(),
            source,
            fixture.publication.len() as u64,
        )
        .expect("complete source"),
    )
    .expect("bundle");
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("host time")
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "kinetra-world-bundle-{}-{unique}.pb",
        std::process::id()
    ));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .expect("owned temporary file");
    bundle.write_to(&mut file).expect("write complete bundle");
    file.sync_all().expect("synchronize owned file");
    drop(file);
    let reopened = WorldEpisodeArchive::<64, 8, 1>::read_from(
        &mut std::fs::File::open(&path).expect("independent file reader"),
    )
    .expect("decode stored members");
    std::fs::remove_file(path).expect("remove owned temporary file");
    assert_eq!(
        reopened.source().episode_id(),
        fixture.publication.episode_id()
    );
    assert_eq!(reopened.source().execution_id(), ExecutionId::from_u128(74));
    let summary = CausalReplay::replay_world_with_source::<1>(
        reopened.execution().execution_id(),
        reopened.execution().events(),
        None,
        WorldSourceHistory::new(
            reopened.source().events(),
            fixture.publication.len() as u64,
            None,
        )
        .expect("decoded source"),
        WorldReplayConfig::new(fixture.profile, verifier()).with_model_publication(),
    )
    .expect("actual measured physical and source join after file reopening");
    assert_eq!(summary.phase(), ReplayPhase::Completed);
    let bytes = bundle.encode().expect("sealed bundle");
    for cut in [0, 1, bytes.len() / 2, bytes.len() - 1] {
        assert!(WorldEpisodeArchive::<64, 8, 1>::decode(&bytes[..cut]).is_err());
    }
    let mut corrupted = bytes;
    let last = corrupted.len() - 1;
    corrupted[last] ^= 1;
    assert!(matches!(
        WorldEpisodeArchive::<64, 8, 1>::decode(&corrupted),
        Err(EpisodeArchiveError::Checksum)
    ));
}
