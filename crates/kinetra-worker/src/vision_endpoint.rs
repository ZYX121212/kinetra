//! Finite private World endpoint composition, outside model and control work.
use super::{
    BootstrapError, read_profile,
    task::file::{self, FileMode},
};
use crate::{
    transport::{self, EgressChannels, EgressResponse, EvidenceStatusFailureSignal},
    vision_motion::{VisionWorldOwner, WorldCallContext, WorldControlInbox, WorldSessionScope},
};
use kinetra_core::{
    AuthorityEvaluation, AuthorityId, DeviceId, ExecutionId, IntentId, InvocationId, PrincipalId,
    RuntimeGenerationId, SessionId,
};
use kinetra_platform::process::{
    LaneCapacity, LaneConsumer, LaneProducer, OsIdentitySource, WorkerEndpointConfig, bounded_lane,
    run_worker_endpoint,
};
use kinetra_protocol::{HandshakeManifest, wire};
use std::{
    fs::File,
    net::Shutdown,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

#[path = "vision_agent_endpoint.rs"]
mod agent;

const ROLE: &str = "visual-sim-worker";
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EvidenceDelivery {
    Local,
    Acknowledged,
    AgentAcknowledged,
}
impl EvidenceDelivery {
    fn role(self) -> &'static str {
        match self {
            Self::Local => ROLE,
            Self::Acknowledged => "visual-sim-stream-worker",
            Self::AgentAcknowledged => "visual-agent-sim-worker",
        }
    }
}
const CAPACITY: u16 = 4096;
fn lane<T>(capacity: usize) -> Result<(LaneProducer<T>, LaneConsumer<T>), BootstrapError> {
    Ok(bounded_lane(
        LaneCapacity::new(capacity).map_err(BootstrapError::contract)?,
    ))
}
struct Arguments {
    files: Vec<String>,
    socket: PathBuf,
    generation: RuntimeGenerationId,
}
impl Arguments {
    fn parse(arguments: impl Iterator<Item = String>) -> Result<Self, BootstrapError> {
        let mut values: Vec<_> = arguments.take(8).collect();
        if values.len() != 7
            || values[..6]
                .iter()
                .any(|value| !std::path::Path::new(value).is_absolute())
        {
            return Err(BootstrapError::SessionArguments);
        }
        let raw = values.pop().ok_or(BootstrapError::SessionArguments)?;
        if raw.len() != 32 {
            return Err(BootstrapError::SessionArguments);
        }
        let generation = RuntimeGenerationId::new(
            u128::from_str_radix(&raw, 16).map_err(|_| BootstrapError::SessionArguments)?,
        )
        .ok_or(BootstrapError::SessionArguments)?;
        let socket = PathBuf::from(values.pop().ok_or(BootstrapError::SessionArguments)?);
        Ok(Self {
            files: values,
            socket,
            generation,
        })
    }
}

fn configuration(
    arguments: &Arguments,
    template: &kinetra_protocol::VisualReplayTrustData,
    delivery: EvidenceDelivery,
) -> Result<
    (
        WorkerEndpointConfig,
        kinetra_protocol::CapabilityManifestSnapshot,
    ),
    BootstrapError,
> {
    if arguments.generation == template.generation {
        return Err(BootstrapError::Configuration);
    }
    let snapshot = crate::vision_motion::capability_snapshot()?;
    let manifest = HandshakeManifest::new(
        delivery.role(),
        env!("CARGO_PKG_VERSION"),
        1,
        CAPACITY,
        usize::from(CAPACITY),
    )
    .map_err(BootstrapError::contract)?;
    let endpoint = WorkerEndpointConfig {
        socket: arguments.socket.clone(),
        runtime_id: template.runtime,
        generation_id: arguments.generation,
        role: delivery.role().into(),
        build: env!("CARGO_PKG_VERSION").into(),
        invocation_budget: 1,
        event_capacity: CAPACITY,
        configuration_digest: manifest.digest(),
        capability_digest: snapshot.digest(),
        io_timeout: Duration::from_secs(2),
    };
    Ok((endpoint, snapshot))
}

/// File/model preparation is retired before ingress/egress and motion start.
#[expect(
    clippy::too_many_lines,
    reason = "finite endpoint ownership and stopped-only archive/delivery ordering remain visible in one transaction"
)]
pub(super) fn run(
    arguments: impl Iterator<Item = String>,
    delivery: EvidenceDelivery,
) -> Result<(), BootstrapError> {
    let arguments = Arguments::parse(arguments)?;
    let template = read_profile(&mut File::open(&arguments.files[0]).map_err(BootstrapError::Io)?)?;
    let (endpoint, snapshot) = configuration(&arguments, &template, delivery)?;
    let (mut stream, mut reader, mut writer, clocks, session) =
        run_worker_endpoint(&endpoint, &mut OsIdentitySource).map_err(BootstrapError::contract)?;
    let origin = Instant::now();
    // On startup failure, close the established endpoint without discovery/readiness.
    let prepared = file::prepare(
        arguments.files.into_iter(),
        FileMode::Session,
        Some((clocks.control, arguments.generation, origin)),
    );
    let mut prepared = match prepared {
        Ok(value) => value,
        Err(error) => {
            let _ = stream.shutdown(Shutdown::Both);
            return Err(error);
        }
    };
    prepared.world.persist_startup(&prepared.root, || {
        crate::app::control_timestamp(origin, clocks.control)
    })?;
    let mut agent_call = if delivery == EvidenceDelivery::AgentAcknowledged {
        let (call, next_reader, next_writer) = agent::prepare(
            &mut prepared.world,
            &prepared.root,
            &mut stream,
            reader,
            writer,
            &snapshot,
            session,
            origin,
            clocks.control,
        )?;
        reader = next_reader;
        writer = next_writer;
        Some(call)
    } else {
        None
    };
    let egress_stream = stream.try_clone().map_err(BootstrapError::Io)?;
    let shutdown_stream = stream.try_clone().map_err(BootstrapError::Io)?;
    let (mut critical_tx, critical_rx) = lane(2)?;
    let (mut lease_tx, lease_rx) = lane(4)?;
    let (mut world_tx, mut world_rx) = lane(1)?;
    let (mut discovery_tx, discovery_rx) = lane(1)?;
    let (mut credit_tx, credit_rx) = lane(4)?;
    let (mut response_tx, response_rx) = lane(2)?;
    let (mut evidence_tx, evidence_rx) = lane(1)?;
    let (status_tx, mut status_rx) = lane(4)?;
    let (state_tx, mut state_rx) = lane(2)?;
    let egress = transport::spawn_egress(
        egress_stream,
        writer,
        EgressChannels {
            discovery_rx,
            response_rx,
            evidence_rx,
            evidence_credit_rx: credit_rx,
            evidence_status_tx: status_tx,
            protocol_state_tx: state_tx,
            evidence_status_failure: EvidenceStatusFailureSignal::new(),
            capability_digest: snapshot.digest(),
            capability_snapshot: Some(snapshot),
        },
    )
    .map_err(BootstrapError::contract)?;
    let ingress = thread::Builder::new()
        .name("kinetra-visual-ingress".into())
        .spawn(move || {
            transport::ingress_visual_loop(
                &mut stream,
                &mut reader,
                &mut critical_tx,
                &mut lease_tx,
                &mut discovery_tx,
                &mut world_tx,
                delivery == EvidenceDelivery::AgentAcknowledged,
                &mut credit_tx,
                &mut state_rx,
                session,
                clocks.control,
                origin,
            )
        });
    let ingress = match ingress {
        Ok(value) => value,
        Err(error) => {
            drop(response_tx);
            drop(evidence_tx);
            let _ = shutdown_stream.shutdown(Shutdown::Both);
            return combine(Err(BootstrapError::Io(error)), join(egress));
        }
    };
    let mut ingress = Some(ingress);
    let mut control_input = None;
    let result = execute(
        &mut prepared.world,
        &prepared.root,
        &mut world_rx,
        agent_call.as_mut(),
        critical_rx,
        lease_rx,
        &mut response_tx,
        session,
        origin,
        clocks.control,
        &mut status_rx,
        &mut control_input,
        delivery,
        &mut evidence_tx,
        || {
            shutdown_stream
                .shutdown(Shutdown::Read)
                .map_err(BootstrapError::Io)?;
            join(ingress.take().ok_or(BootstrapError::Disconnected)?)
        },
    );
    drop(response_tx);
    drop(evidence_tx);
    // Egress drains its queued finite responses with the endpoint I/O timeout;
    // its liveness guard then closes ingress. Joining happens after control.
    let result = combine(result, join(egress));
    let _ = shutdown_stream.shutdown(Shutdown::Both);
    finish_ingress(result, ingress, control_input)
}
fn finish_ingress(
    result: Result<(), BootstrapError>,
    ingress: Option<thread::JoinHandle<Result<(), crate::app::AppError>>>,
    control_input: Option<WorldControlInbox>,
) -> Result<(), BootstrapError> {
    let result = match ingress {
        Some(handle) => combine(result, join(handle)),
        None => result,
    };
    // Keep receivers alive through the final ingress join: a command that was
    // parsed before the queued transition cannot race consumer destruction.
    drop(control_input);
    result
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "trusted finite session composition owns independent fixed ingress/output lanes"
)]
fn execute(
    world: &mut VisionWorldOwner,
    root: &std::path::Path,
    requests: &mut LaneConsumer<transport::WorldRequest>,
    mut agent_call: Option<&mut agent::PendingCall>,
    critical: LaneConsumer<transport::CriticalCommand>,
    lease: LaneConsumer<transport::LeaseHeartbeat>,
    responses: &mut LaneProducer<EgressResponse>,
    session: SessionId,
    origin: Instant,
    clock: kinetra_core::ClockId,
    statuses: &mut LaneConsumer<transport::EvidenceStatus>,
    control_input: &mut Option<WorldControlInbox>,
    delivery: EvidenceDelivery,
    evidence: &mut LaneProducer<transport::EvidenceEnvelope>,
    mut close_ingress: impl FnMut() -> Result<(), BootstrapError>,
) -> Result<(), BootstrapError> {
    let (proposal, correlation) = if let Some(call) = agent_call.as_ref() {
        (call.proposal, call.request.correlation_id())
    } else {
        let until = Instant::now() + Duration::from_secs(1);
        let received = loop {
            if let Some(value) = requests.pop() {
                break value;
            }
            if requests.is_abandoned() {
                return Err(BootstrapError::Disconnected);
            }
            if Instant::now() >= until {
                return Err(BootstrapError::Deadline);
            }
            thread::sleep(Duration::from_millis(1));
        };
        let context = WorldCallContext {
            invocation: InvocationId::from_u128(0xfd60),
            execution: ExecutionId::from_u128(0xfd61),
            intent: IntentId::from_u128(0xfd62),
            principal: PrincipalId::from_u128(0xfd63),
            session,
            at: received.received_at,
        };
        let proposal = world.propose_request(received.invocation, context)?;
        (proposal, received.correlation)
    };
    let context = proposal.proposal();
    let at = crate::app::control_timestamp(origin, clock);
    let source_until = world.selected(at)?.record().valid_until();
    let lease_until = at
        .checked_add(Duration::from_secs(1))
        .map_err(BootstrapError::contract)?;
    let authority = AuthorityEvaluation::new(
        AuthorityId::from_u128(0xfd66),
        context.principal_id(),
        kinetra_core::CapabilityId::from_u128(0xfd50),
        DeviceId::from_u128(0xfd01),
        at,
        source_until,
    )
    .map_err(BootstrapError::contract)?;
    let scope = WorldSessionScope::new(
        authority,
        kinetra_runtime::SessionLease::new(session, at, lease_until)
            .map_err(BootstrapError::contract)?,
    )?;
    if delivery != EvidenceDelivery::Local {
        let (runtime, generation) = world.preparation_identity();
        let preparation = kinetra_protocol::WorldSessionPreparation::new(
            kinetra_protocol::WorldSessionPreparationSpec {
                runtime,
                generation,
                correlation,
                proposal: proposal.proposal(),
                authority,
                heartbeat_at: at,
                lease_until,
                heartbeat_window: Duration::from_secs(1),
            },
        )
        .map_err(BootstrapError::contract)?;
        super::preparation::publish(root, &preparation)?;
    }
    *control_input = Some(WorldControlInbox::new(
        critical,
        lease,
        scope,
        Duration::from_secs(1),
    )?);
    let inbox = control_input.as_mut().ok_or(BootstrapError::Disconnected)?;
    let mut first = (delivery == EvidenceDelivery::Local).then_some(at);
    let outcome = if let Some(call) = agent_call.as_mut() {
        world.run_agent_ingress_accepted(
            &proposal,
            &mut call.service,
            inbox,
            || crate::app::control_timestamp(origin, clock),
            || thread::sleep(Duration::from_millis(10)),
            || {
                responses
                    .push(EgressResponse::AgentAccepted {
                        correlation,
                        accepted: call.accepted,
                    })
                    .is_ok()
            },
        )
    } else {
        world.run_ingress_accepted(
            &proposal,
            inbox,
            || {
                first
                    .take()
                    .unwrap_or_else(|| crate::app::control_timestamp(origin, clock))
            },
            || thread::sleep(Duration::from_millis(10)),
            || {
                responses
                    .push(EgressResponse::Accepted {
                        correlation,
                        invocation_id: context.invocation_id(),
                        execution_id: context.execution_id(),
                    })
                    .is_ok()
            },
        )
    };
    // Keep evidence ingress only after a fully proven physical stop. Unknown
    // terminal profiles retain the original close/archive/error behavior.
    let (terminal_delivery, outcome) =
        terminal_delivery_outcome(outcome, delivery, || world.terminal_delivery_receipt());
    let settlement = if outcome.is_ok() || terminal_delivery {
        let transition = settle_control(responses, statuses, correlation, context.invocation_id());
        if transition.is_err() {
            combine(transition, close_ingress())
        } else {
            transition
        }
    } else {
        close_ingress()
    };
    let archive = world.persist_execution(root);
    let delivered = if delivery != EvidenceDelivery::Local && settlement.is_ok() && archive.is_ok()
    {
        if outcome.is_ok() {
            world.transfer_success(correlation, evidence, statuses)
        } else if terminal_delivery {
            world.transfer_terminal(correlation, evidence, statuses)
        } else {
            Ok(())
        }
    } else {
        Ok(())
    };
    let public_receipt = if settlement.is_ok()
        && archive.is_ok()
        && delivered.is_ok()
        && (outcome.is_ok() || terminal_delivery)
    {
        if let Some(call) = agent_call {
            world
                .agent_receipt(&mut call.service, &proposal, correlation)
                .and_then(|receipt| {
                    agent::retain_receipt(world, root, correlation, receipt)?;
                    responses
                        .push(EgressResponse::AgentReceipt {
                            correlation,
                            receipt,
                        })
                        .map_err(|e| BootstrapError::contract(crate::app::AppError::from(e)))
                })
        } else {
            Ok(())
        }
    } else {
        Ok(())
    };
    // Once the original stop, archive and final evidence transfer are settled,
    // no further ingress is needed. Retire it while egress still owns its state
    // producer, before queuing Draining: a heartbeat already parsed by ingress
    // must not mistake normal egress retirement for an early producer failure.
    // Failed/unknown outcomes already close ingress in the settlement path.
    let ingress_retirement = if (outcome.is_ok() || terminal_delivery) && settlement.is_ok() {
        close_ingress()
    } else {
        Ok(())
    };
    let outcome = combine(combine(outcome, settlement), ingress_retirement);
    // A successful acknowledged mode requires the final exact retention credit.
    let reason = if archive.is_ok() && delivered.is_ok() {
        wire::DrainReason::BudgetExhausted
    } else {
        wire::DrainReason::EvidencePressure
    };
    let response = responses
        .push(EgressResponse::Draining {
            correlation,
            reason,
        })
        .map_err(|error| BootstrapError::contract(crate::app::AppError::from(error)));
    combine(
        combine(
            combine(combine(outcome, archive), delivered),
            public_receipt,
        ),
        response,
    )
}
/// Preserves both original execution and rejected owner proof after control ends.
/// Success and local execution never consult the terminal delivery proof.
pub(super) fn terminal_delivery_outcome(
    outcome: Result<(), BootstrapError>,
    delivery: EvidenceDelivery,
    proof: impl FnOnce() -> Result<kinetra_core::ExecutionTerminalReceipt, BootstrapError>,
) -> (bool, Result<(), BootstrapError>) {
    match (delivery, outcome) {
        (EvidenceDelivery::Acknowledged | EvidenceDelivery::AgentAcknowledged, Err(execution)) => {
            match proof() {
                Ok(_) => (true, Err(execution)),
                Err(rejection) => (
                    false,
                    Err(BootstrapError::TerminalEvidence {
                        execution: Box::new(execution),
                        rejection: Box::new(rejection),
                    }),
                ),
            }
        }
        (_, outcome) => (false, outcome),
    }
}

fn settle_control(
    responses: &mut LaneProducer<EgressResponse>,
    statuses: &mut LaneConsumer<transport::EvidenceStatus>,
    correlation: kinetra_core::CorrelationId,
    invocation: InvocationId,
) -> Result<(), BootstrapError> {
    responses
        .push(EgressResponse::ControlSettled { correlation })
        .map_err(|error| BootstrapError::contract(crate::app::AppError::from(error)))?;
    let until = Instant::now() + Duration::from_secs(1);
    loop {
        if let Some(status) = statuses.pop() {
            match status {
                transport::EvidenceStatus::InvocationAccepted { invocation_id }
                    if invocation_id == invocation => {}
                transport::EvidenceStatus::ControlSettled { correlation: found }
                    if found == correlation =>
                {
                    return Ok(());
                }
                _ => {
                    return Err(BootstrapError::contract(
                        crate::app::AppError::ProtocolState,
                    ));
                }
            }
        }
        if statuses.is_abandoned() {
            return Err(BootstrapError::Disconnected);
        }
        if Instant::now() >= until {
            return Err(BootstrapError::Deadline);
        }
        thread::sleep(Duration::from_millis(1));
    }
}

fn join(
    handle: thread::JoinHandle<Result<(), crate::app::AppError>>,
) -> Result<(), BootstrapError> {
    handle
        .join()
        .map_err(|_| BootstrapError::ThreadPanicked)?
        .map_err(BootstrapError::contract)
}
fn combine(
    primary: Result<(), BootstrapError>,
    cleanup: Result<(), BootstrapError>,
) -> Result<(), BootstrapError> {
    match (primary, cleanup) {
        (Err(primary), Err(cleanup)) => Err(BootstrapError::Cleanup {
            primary: Box::new(primary),
            cleanup: Box::new(cleanup),
        }),
        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
        (Ok(()), Ok(())) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visual_terminal_proof_rejection_preserves_execution_and_cleanup_causes() {
        use kinetra_platform::process::{WorldEvidenceRejection, WorldReceiptRejection};
        use std::error::Error;

        for delivery in [EvidenceDelivery::Local, EvidenceDelivery::Acknowledged] {
            let (eligible, outcome) = terminal_delivery_outcome(Ok(()), delivery, || {
                panic!("success must never ask for terminal delivery proof")
            });
            assert!(!eligible);
            assert!(outcome.is_ok());
        }
        let (eligible, local) = terminal_delivery_outcome(
            Err(BootstrapError::RecordingState),
            EvidenceDelivery::Local,
            || panic!("local failure must never consult acknowledged delivery proof"),
        );
        assert!(!eligible);
        assert!(matches!(local, Err(BootstrapError::RecordingState)));
        let calls = std::cell::Cell::new(0);
        let refusal = WorldEvidenceRejection::Receipt(WorldReceiptRejection::UnprovenTermination);
        let (eligible, rejected) = terminal_delivery_outcome(
            Err(BootstrapError::RecordingState),
            EvidenceDelivery::Acknowledged,
            || {
                calls.set(calls.get() + 1);
                Err(BootstrapError::contract(refusal))
            },
        );
        assert!(!eligible);
        assert_eq!(calls.get(), 1);
        let rejected = rejected.expect_err("unproven termination remains non-success");
        assert!(matches!(
            rejected
                .source()
                .and_then(|e| e.downcast_ref::<BootstrapError>()),
            Some(BootstrapError::RecordingState)
        ));
        let BootstrapError::TerminalEvidence { rejection, .. } = &rejected else {
            panic!("both original execution and proof refusal must be retained");
        };
        assert_eq!(
            rejection
                .source()
                .and_then(|e| e.downcast_ref::<WorldEvidenceRejection>()),
            Some(&refusal)
        );
        assert!(rejected.to_string().contains("terminal evidence rejected:"));
        let combined = combine(Err(rejected), Err(BootstrapError::Disconnected))
            .expect_err("cleanup cannot erase either cause");
        let BootstrapError::Cleanup { primary, cleanup } = combined else {
            panic!("cleanup must remain distinct from proof rejection");
        };
        assert!(matches!(*primary, BootstrapError::TerminalEvidence { .. }));
        assert!(matches!(*cleanup, BootstrapError::Disconnected));
    }

    #[test]
    fn visual_session_arguments_are_complete_absolute_and_nonzero_before_io() {
        for values in [
            vec![],
            vec!["/a"; 6],
            vec!["/a"; 8],
            vec![
                "relative",
                "/b",
                "/c",
                "/d",
                "/e",
                "/socket",
                "00000000000000000000000000000001",
            ],
            vec![
                "/a",
                "/b",
                "/c",
                "/d",
                "/e",
                "/socket",
                "00000000000000000000000000000000",
            ],
            vec![
                "/a",
                "/b",
                "/c",
                "/d",
                "/e",
                "/socket",
                "0000000000000000000000000000000z",
            ],
        ] {
            assert!(Arguments::parse(values.into_iter().map(str::to_owned)).is_err());
        }
        let parsed = Arguments::parse(
            [
                "/a",
                "/b",
                "/c",
                "/d",
                "/e",
                "/socket",
                "00000000000000000000000000000001",
            ]
            .into_iter()
            .map(str::to_owned),
        )
        .expect("complete startup");
        let template = read_profile(&mut &include_bytes!("../tests/vision_check_trust.pb")[..])
            .expect("independent trust");
        let reused = Arguments {
            files: parsed.files.clone(),
            socket: parsed.socket.clone(),
            generation: template.generation,
        };
        assert!(matches!(
            configuration(&reused, &template, EvidenceDelivery::Local),
            Err(BootstrapError::Configuration)
        ));
        assert_eq!(parsed.files.len(), 5);
        assert_eq!(
            parsed.generation,
            RuntimeGenerationId::new(1).expect("nonzero generation")
        );
    }
}
