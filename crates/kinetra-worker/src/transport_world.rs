//! World-only routing through the existing ingress state machine, outside control.
use super::{
    AppError, ClockId, CorrelationId, CriticalCommand, DiscoveryRequest, EvidenceCredit,
    FrameReader, Instant, InvocationRequest, LaneConsumer, LaneProducer, LeaseHeartbeat,
    MessageKind, ProtocolState, SessionId, Timestamp, UnixStream, ingress_loop_with_lane,
};

/// Typed selector received in the trusted worker clock, never device coordinates.
/// Header runtime/generation/version/sequence have passed `FrameReader`; caller
/// identity and permission must still come from trusted endpoint composition.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WorldRequest {
    pub(crate) correlation: CorrelationId,
    pub(crate) invocation: kinetra_protocol::WorldMoveToInvocationRequest,
    pub(crate) received_at: Timestamp,
}

pub(super) enum InvocationLane<'a> {
    Coordinates(&'a mut LaneProducer<InvocationRequest>),
    World(&'a mut LaneProducer<WorldRequest>),
    PreparedAgent,
}
impl InvocationLane<'_> {
    pub(super) fn coordinates(&self) -> bool {
        matches!(self, Self::Coordinates(_))
    }
    pub(super) fn prepared_agent(&self) -> bool {
        matches!(self, Self::PreparedAgent)
    }
    pub(super) fn world(&self) -> bool {
        matches!(self, Self::World(_))
    }
    pub(super) fn kind(&self) -> MessageKind {
        match self {
            Self::Coordinates(_) => MessageKind::MoveToSkillInvocation,
            Self::World(_) => MessageKind::WorldMoveToSkillInvocation,
            Self::PreparedAgent => MessageKind::AgentInvokeSkill,
        }
    }
    pub(super) fn push_coordinates(&mut self, request: InvocationRequest) -> Result<(), AppError> {
        match self {
            Self::Coordinates(lane) => lane.push(request).map_err(AppError::from),
            Self::World(_) | Self::PreparedAgent => Err(AppError::ProtocolState),
        }
    }
    pub(super) fn push_world(&mut self, request: WorldRequest) -> Result<(), AppError> {
        match self {
            Self::World(lane) => lane.push(request).map_err(AppError::from),
            Self::Coordinates(_) | Self::PreparedAgent => Err(AppError::ProtocolState),
        }
    }
}

/// The public startup exchange has consumed its sole complete SDK request;
/// continue only scoped control and exact evidence credits on that same reader.
#[expect(
    clippy::too_many_arguments,
    reason = "existing independently bounded ingress lanes"
)]
pub(crate) fn ingress_visual_loop(
    stream: &mut UnixStream,
    reader: &mut FrameReader,
    critical_tx: &mut LaneProducer<CriticalCommand>,
    lease_tx: &mut LaneProducer<LeaseHeartbeat>,
    discovery_tx: &mut LaneProducer<DiscoveryRequest>,
    invocation_tx: &mut LaneProducer<WorldRequest>,
    prepared_agent: bool,
    evidence_credit_tx: &mut LaneProducer<EvidenceCredit>,
    protocol_state_rx: &mut LaneConsumer<ProtocolState>,
    session_id: SessionId,
    control_clock_id: ClockId,
    origin: Instant,
) -> Result<(), AppError> {
    if !prepared_agent {
        return ingress_world_loop(
            stream,
            reader,
            critical_tx,
            lease_tx,
            discovery_tx,
            invocation_tx,
            evidence_credit_tx,
            protocol_state_rx,
            session_id,
            control_clock_id,
            origin,
        );
    }
    ingress_loop_with_lane(
        stream,
        reader,
        critical_tx,
        lease_tx,
        discovery_tx,
        InvocationLane::PreparedAgent,
        evidence_credit_tx,
        protocol_state_rx,
        session_id,
        control_clock_id,
        origin,
    )
}

/// Explicit World-only adapter; never call on a coordinate worker endpoint.
/// Common discovery/single-flight/draining/cancellation/heartbeat/ACK checks and
/// bounded lane failure remain in the one existing ingress owner. No authority,
/// actuator, source publication or accepted response is created by this adapter.
#[expect(
    clippy::too_many_arguments,
    reason = "explicit independent bounded ingress lanes"
)]
pub(crate) fn ingress_world_loop(
    stream: &mut UnixStream,
    reader: &mut FrameReader,
    critical_tx: &mut LaneProducer<CriticalCommand>,
    lease_tx: &mut LaneProducer<LeaseHeartbeat>,
    discovery_tx: &mut LaneProducer<DiscoveryRequest>,
    invocation_tx: &mut LaneProducer<WorldRequest>,
    evidence_credit_tx: &mut LaneProducer<EvidenceCredit>,
    protocol_state_rx: &mut LaneConsumer<ProtocolState>,
    session_id: SessionId,
    control_clock_id: ClockId,
    origin: Instant,
) -> Result<(), AppError> {
    ingress_loop_with_lane(
        stream,
        reader,
        critical_tx,
        lease_tx,
        discovery_tx,
        InvocationLane::World(invocation_tx),
        evidence_credit_tx,
        protocol_state_rx,
        session_id,
        control_clock_id,
        origin,
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use kinetra_core::{InvocationId, RuntimeGenerationId, RuntimeId, WorldEntityId};
    use kinetra_platform::process::{LaneCapacity, bounded_lane};
    use kinetra_protocol::{
        FrameWriter, Header, ProtocolSequence, WorldMoveToInvocationRequest,
        encode_world_invocation, wire,
    };
    use std::{io::Write, net::Shutdown, thread, time::Duration};

    struct Runner {
        stream: UnixStream,
        reader: FrameReader,
        critical: LaneProducer<CriticalCommand>,
        lease: LaneProducer<LeaseHeartbeat>,
        discovery: LaneProducer<DiscoveryRequest>,
        world: LaneProducer<WorldRequest>,
        credit: LaneProducer<EvidenceCredit>,
        state: LaneConsumer<ProtocolState>,
        session: SessionId,
        clock: ClockId,
        origin: Instant,
    }
    impl Runner {
        fn run(mut self) -> Result<(), AppError> {
            ingress_world_loop(
                &mut self.stream,
                &mut self.reader,
                &mut self.critical,
                &mut self.lease,
                &mut self.discovery,
                &mut self.world,
                &mut self.credit,
                &mut self.state,
                self.session,
                self.clock,
                self.origin,
            )
        }
    }
    struct Receivers {
        critical: LaneConsumer<CriticalCommand>,
        lease: LaneConsumer<LeaseHeartbeat>,
        discovery: LaneConsumer<DiscoveryRequest>,
        world: LaneConsumer<WorldRequest>,
        credit: LaneConsumer<EvidenceCredit>,
        state: LaneProducer<ProtocolState>,
    }
    fn pair<T>(capacity: usize) -> (LaneProducer<T>, LaneConsumer<T>) {
        bounded_lane(LaneCapacity::new(capacity).expect("bounded lane"))
    }
    fn fixture(
        runtime: RuntimeId,
        generation: RuntimeGenerationId,
        clock: ClockId,
        origin: Instant,
    ) -> (Runner, UnixStream, FrameWriter, Receivers) {
        let (stream, peer) = UnixStream::pair().expect("private socket pair");
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("bounded test read");
        let (critical, critical_rx) = pair(2);
        let (lease, lease_rx) = pair(2);
        let (discovery, discovery_rx) = pair(1);
        let (world, world_rx) = pair(1);
        let (credit, credit_rx) = pair(2);
        let (state_tx, state) = pair(1);
        (
            Runner {
                stream,
                reader: FrameReader::new(runtime, generation),
                critical,
                lease,
                discovery,
                world,
                credit,
                state,
                session: SessionId::from_u128(5),
                clock,
                origin,
            },
            peer,
            FrameWriter::new(runtime, generation),
            Receivers {
                critical: critical_rx,
                lease: lease_rx,
                discovery: discovery_rx,
                world: world_rx,
                credit: credit_rx,
                state: state_tx,
            },
        )
    }
    fn basic() -> (Runner, UnixStream, FrameWriter, Receivers) {
        fixture(
            RuntimeId::new(1).expect("runtime"),
            RuntimeGenerationId::new(2).expect("generation"),
            ClockId::new(4).expect("clock"),
            Instant::now(),
        )
    }
    fn correlation() -> CorrelationId {
        CorrelationId::new(3).expect("correlation")
    }
    fn request() -> WorldMoveToInvocationRequest {
        WorldMoveToInvocationRequest::new(WorldEntityId::from_u128(42), 100_000_000)
            .expect("selector")
    }
    fn discover(writer: &mut FrameWriter, peer: &mut UnixStream) {
        writer
            .write(
                peer,
                MessageKind::DiscoveryRequest,
                correlation(),
                &wire::DiscoveryRequest {},
            )
            .expect("discovery");
    }
    fn select(
        writer: &mut FrameWriter,
        peer: &mut UnixStream,
        request: WorldMoveToInvocationRequest,
    ) {
        writer
            .write(
                peer,
                MessageKind::WorldMoveToSkillInvocation,
                correlation(),
                &encode_world_invocation(request),
            )
            .expect("entity frame");
    }
    fn await_request(lane: &mut LaneConsumer<WorldRequest>) -> WorldRequest {
        let deadline = Instant::now() + Duration::from_secs(1);
        loop {
            if let Some(value) = lane.pop() {
                return value;
            }
            assert!(Instant::now() < deadline, "ingress did not deliver request");
            thread::sleep(Duration::from_millis(1));
        }
    }
    pub(crate) fn receive_world_for_test(
        request: WorldMoveToInvocationRequest,
        runtime: RuntimeId,
        generation: RuntimeGenerationId,
        clock: ClockId,
        origin: Instant,
    ) -> WorldRequest {
        let (runner, mut peer, mut writer, mut rx) = fixture(runtime, generation, clock, origin);
        discover(&mut writer, &mut peer);
        select(&mut writer, &mut peer, request);
        peer.shutdown(Shutdown::Write).expect("finite input");
        runner.run().expect("original finite socket ingress");
        assert!(rx.discovery.pop().is_some());
        assert!(rx.critical.pop().is_none());
        let value = rx.world.pop().expect("typed selector");
        assert!(rx.world.pop().is_none());
        value
    }

    #[test]
    fn world_ingress_preserves_entity_budget_correlation_and_actual_worker_clock() {
        let origin = Instant::now();
        let clock = ClockId::new(4).expect("clock");
        let received = receive_world_for_test(
            request(),
            RuntimeId::new(1).expect("runtime"),
            RuntimeGenerationId::new(2).expect("generation"),
            clock,
            origin,
        );
        assert_eq!(received.invocation, request());
        assert_eq!(received.correlation, correlation());
        assert_eq!(received.received_at.domain().id(), clock);
        assert_eq!(
            received.received_at.domain().kind(),
            kinetra_core::ClockKind::Monotonic
        );
        assert!(
            received.received_at.as_nanos()
                <= u64::try_from(origin.elapsed().as_nanos()).expect("elapsed")
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "single-field wire/lane rejection matrix checks exact error classes and preserved queued selector"
    )]
    fn world_ingress_rejects_wrong_modes_raw_substitution_and_single_flight_without_overwrite() {
        for case in 0..10 {
            let (mut runner, mut peer, mut writer, mut rx) = basic();
            if case != 0 {
                discover(&mut writer, &mut peer);
            }
            match case {
                1 => {
                    writer
                        .write(
                            &mut peer,
                            MessageKind::MoveToSkillInvocation,
                            correlation(),
                            &wire::MoveToSkillInvocation {
                                x_meters: 1.0,
                                y_meters: 0.0,
                                yaw_radians: 0.0,
                                max_duration_nanos: 100_000_000,
                                frame_id: 1_u128.to_be_bytes().to_vec(),
                            },
                        )
                        .expect("coordinate request");
                }
                2 => {
                    writer
                        .write(
                            &mut peer,
                            MessageKind::GripperSkillInvocation,
                            correlation(),
                            &wire::DiscoveryRequest {},
                        )
                        .expect("wrong mode before body decode");
                }
                3..=6 => {
                    let mut bytes = Vec::new();
                    writer
                        .write(
                            &mut bytes,
                            MessageKind::WorldMoveToSkillInvocation,
                            correlation(),
                            &encode_world_invocation(request()),
                        )
                        .expect("encoded frame");
                    let mut body = bytes[kinetra_protocol::HEADER_LEN..].to_vec();
                    match case {
                        3 => body.extend([0x19, 0, 0, 0, 0, 0, 0, 0, 0]), // unknown coordinate field
                        4 => {
                            // Duplicate just the duration while remaining below the
                            // raw body bound: this must exercise canonical rejection.
                            let duration = body[18..].to_vec();
                            body.extend_from_slice(&duration);
                            assert!(body.len() <= kinetra_protocol::MAX_WORLD_INVOCATION_BYTES);
                        }
                        5 => {
                            body.pop();
                        } // truncation
                        _ => body = vec![0; 33], // independent body bound
                    }
                    let header = Header::new(
                        MessageKind::WorldMoveToSkillInvocation,
                        RuntimeId::new(1).expect("runtime"),
                        RuntimeGenerationId::new(2).expect("generation"),
                        correlation(),
                        ProtocolSequence::new(2).expect("after discovery"),
                        body.len(),
                    )
                    .expect("bounded header");
                    peer.write_all(&header.encode()).expect("raw header");
                    peer.write_all(&body).expect("raw body");
                }
                _ => {
                    if case == 8 {
                        runner
                            .world
                            .push(WorldRequest {
                                correlation: correlation(),
                                invocation: request(),
                                received_at: super::super::control_timestamp(
                                    runner.origin,
                                    runner.clock,
                                ),
                            })
                            .expect("occupied lane");
                    }
                    if case == 9 {
                        drop(rx.world);
                        rx.world = pair(1).1;
                    }
                    select(&mut writer, &mut peer, request());
                    if case == 7 {
                        select(&mut writer, &mut peer, request());
                    }
                }
            }
            peer.shutdown(Shutdown::Write).expect("finite input");
            let result = runner.run();
            match case {
                0 | 7 => assert!(
                    matches!(result, Err(AppError::ProtocolState)),
                    "case {case}: {result:?}"
                ),
                8 => assert!(matches!(result, Err(AppError::LaneFull))),
                9 => assert!(matches!(result, Err(AppError::LaneAbandoned))),
                _ => assert!(
                    matches!(
                        result,
                        Err(AppError::Protocol(
                            kinetra_protocol::FrameIoError::UnexpectedKind { .. }
                        ))
                    ),
                    "raw/body rejection, not a header-sequence rejection: {result:?}"
                ),
            }
            let kept = rx.world.pop();
            assert_eq!(kept.is_some(), case == 7 || case == 8, "case {case}");
            if let Some(kept) = kept {
                assert_eq!(kept.invocation, request());
            }
            assert!(rx.world.pop().is_none());
            assert!(rx.critical.pop().is_none());
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "closed socket transaction matrix keeps acceptance, scope, draining and retained control messages visible"
    )]
    fn world_ingress_control_commands_require_accepted_scope_and_survive_draining() {
        for case in 0..6 {
            let (runner, mut peer, mut writer, mut rx) = basic();
            discover(&mut writer, &mut peer);
            select(&mut writer, &mut peer, request());
            let worker = thread::spawn(move || runner.run());
            let received = await_request(&mut rx.world);
            assert_eq!(received.invocation, request());
            let invocation = InvocationId::from_u128(77);
            if case != 1 {
                assert!(
                    rx.state
                        .push(ProtocolState::Accepted {
                            correlation: correlation(),
                            invocation_id: invocation,
                        })
                        .is_ok(),
                    "simulated accepted state"
                );
            }
            let call = if case == 2 {
                CorrelationId::new(99).expect("foreign correlation")
            } else {
                correlation()
            };
            let session = if case == 3 { 99_u128 } else { 5 };
            writer
                .write(
                    &mut peer,
                    MessageKind::SessionHeartbeat,
                    call,
                    &wire::SessionHeartbeat {
                        session_id: session.to_be_bytes().to_vec(),
                    },
                )
                .expect("heartbeat");
            if case == 0 || case >= 4 {
                writer
                    .write(
                        &mut peer,
                        MessageKind::EvidenceAck,
                        correlation(),
                        &wire::EvidenceAck {
                            episode_id: 88_u128.to_be_bytes().to_vec(),
                            contiguous_sequence: 12,
                        },
                    )
                    .expect("ack");
                writer
                    .write(
                        &mut peer,
                        MessageKind::CancellationRequest,
                        correlation(),
                        &wire::CancellationRequest {
                            invocation_id: (if case == 4 { 99_u128 } else { 77 })
                                .to_be_bytes()
                                .to_vec(),
                        },
                    )
                    .expect("cancel");
                if case != 4 {
                    writer
                        .write(
                            &mut peer,
                            MessageKind::GracefulShutdown,
                            correlation(),
                            &wire::GracefulShutdown {},
                        )
                        .expect("shutdown");
                    if case == 5 {
                        select(&mut writer, &mut peer, request());
                    } else {
                        writer
                            .write(
                                &mut peer,
                                MessageKind::EvidenceAck,
                                correlation(),
                                &wire::EvidenceAck {
                                    episode_id: 88_u128.to_be_bytes().to_vec(),
                                    contiguous_sequence: 13,
                                },
                            )
                            .expect("draining ack");
                    }
                }
            }
            // Valid draining needs EOF; rejected cases must finish without it.
            let shutdown = (case == 0).then(|| peer.shutdown(Shutdown::Write));
            let result = worker.join().expect("ingress joined");
            let shutdown = shutdown.unwrap_or_else(|| peer.shutdown(Shutdown::Write));
            eprintln!("world control case={case} peer_shutdown={shutdown:?} ingress={result:?}");
            if case == 0 {
                shutdown.expect("valid draining peer remains connected until finite input");
                assert!(result.is_ok(), "valid draining case: {result:?}");
            } else {
                // A rejected command drops the runner's socket. Darwin may
                // report NotConnected when the peer then closes its write half.
                if let Err(error) = shutdown {
                    assert_eq!(error.kind(), std::io::ErrorKind::NotConnected);
                }
                assert!(
                    matches!(result, Err(AppError::ProtocolState)),
                    "case {case} must retain its protocol rejection: {result:?}"
                );
            }
            assert!(rx.world.pop().is_none());
            if case == 0 {
                assert_eq!(
                    rx.lease.pop().expect("lease").session_id,
                    SessionId::from_u128(5)
                );
                assert_eq!(
                    rx.credit
                        .pop()
                        .expect("first ack")
                        .contiguous_sequence
                        .get(),
                    12
                );
                assert_eq!(
                    rx.credit
                        .pop()
                        .expect("draining ack")
                        .contiguous_sequence
                        .get(),
                    13
                );
                assert!(
                    matches!(rx.critical.pop(),Some(CriticalCommand::Cancel{invocation_id}) if invocation_id==invocation)
                );
                assert!(matches!(
                    rx.critical.pop(),
                    Some(CriticalCommand::Shutdown { .. })
                ));
            }
        }
    }
    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one bounded socket matrix preserves accepted/settled ordering, rejected scope and retired-lane witnesses"
    )]
    fn world_settled_ingress_preserves_ack_and_rejects_scope_or_control_revival() {
        for case in 0..9 {
            let (mut runner, mut peer, mut writer, mut rx) = basic();
            let (state_tx, state_rx) = pair(2);
            rx.state = state_tx;
            runner.state = state_rx;
            discover(&mut writer, &mut peer);
            select(&mut writer, &mut peer, request());
            let worker = thread::spawn(move || runner.run());
            await_request(&mut rx.world);
            if case != 1 {
                assert!(
                    rx.state
                        .push(ProtocolState::Accepted {
                            correlation: correlation(),
                            invocation_id: InvocationId::from_u128(77)
                        })
                        .is_ok()
                );
                writer
                    .write(
                        &mut peer,
                        MessageKind::SessionHeartbeat,
                        correlation(),
                        &wire::SessionHeartbeat {
                            session_id: 5_u128.to_be_bytes().to_vec(),
                        },
                    )
                    .expect("initial scoped heartbeat");
                let until = Instant::now() + Duration::from_secs(2);
                while rx.lease.pop().is_none() {
                    assert!(Instant::now() < until, "accepted state consumed");
                    thread::sleep(Duration::from_millis(1));
                }
            }
            let call = if case == 0 {
                CorrelationId::new(99).expect("foreign transition")
            } else {
                correlation()
            };
            assert!(
                rx.state
                    .push(ProtocolState::ControlSettled { correlation: call })
                    .is_ok()
            );
            if case == 4 {
                assert!(
                    rx.state
                        .push(ProtocolState::ControlSettled { correlation: call })
                        .is_ok()
                );
            }
            // These consumers are deliberately retired: valid post-stop traffic
            // must not enqueue into them, even under sustained heartbeat traffic.
            drop(rx.lease);
            drop(rx.critical);
            if matches!(case, 3 | 6 | 7) {
                writer
                    .write(
                        &mut peer,
                        MessageKind::CancellationRequest,
                        if case == 7 {
                            CorrelationId::new(99).expect("foreign call")
                        } else {
                            correlation()
                        },
                        &wire::CancellationRequest {
                            invocation_id: (if case == 6 { 99_u128 } else { 77 })
                                .to_be_bytes()
                                .to_vec(),
                        },
                    )
                    .expect("post-stop control request");
            } else {
                if case == 8 {
                    writer
                        .write(
                            &mut peer,
                            MessageKind::GracefulShutdown,
                            CorrelationId::new(9).expect("independent management correlation"),
                            &wire::GracefulShutdown {},
                        )
                        .expect("late shutdown cannot revive retired lanes");
                }
                for _ in 0..(if case == 5 { 10 } else { 1 }) {
                    writer
                        .write(
                            &mut peer,
                            MessageKind::SessionHeartbeat,
                            correlation(),
                            &wire::SessionHeartbeat {
                                session_id: (if case == 2 { 99_u128 } else { 5 })
                                    .to_be_bytes()
                                    .to_vec(),
                            },
                        )
                        .expect("post-stop heartbeat");
                }
            }
            if matches!(case, 3 | 5 | 8) {
                writer
                    .write(
                        &mut peer,
                        MessageKind::EvidenceAck,
                        correlation(),
                        &wire::EvidenceAck {
                            episode_id: 88_u128.to_be_bytes().to_vec(),
                            contiguous_sequence: 12,
                        },
                    )
                    .expect("live retention credit");
            }
            peer.shutdown(Shutdown::Write).expect("finite parent");
            let result = worker.join().expect("ingress reaped");
            if matches!(case, 3 | 5 | 8) {
                assert!(result.is_ok(), "scoped traffic after Stop: {result:?}");
                let ack = rx
                    .credit
                    .pop()
                    .expect("ACK survived retired control consumers");
                assert_eq!(ack.contiguous_sequence.get(), 12);
                assert!(rx.credit.pop().is_none());
            } else {
                assert!(
                    matches!(result, Err(AppError::ProtocolState)),
                    "rejected revival/scope case {case}: {result:?}"
                );
                assert!(rx.credit.pop().is_none());
            }
        }
    }
}
