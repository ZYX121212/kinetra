use std::{error::Error, fmt, io, os::unix::net::UnixStream, path::PathBuf, time::Duration};

use kinetra_core::{ClockId, RuntimeGenerationId, RuntimeId, SessionId};
use kinetra_protocol::{
    CapabilityDigest, FrameIoError, FrameReader, FrameWriter, MessageKind, wire,
};

use super::{IdentityError, IdentitySource};

/// Distinct worker-owned clock instances advertised for local scheduling and simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkerClockIds {
    /// Monotonic clock used to stamp ingress receipt and control scheduling.
    pub control: ClockId,
    /// Simulation clock used by deterministic state, actions, and execution evidence.
    pub simulation: ClockId,
}

/// Immutable worker-side endpoint settings parsed from trusted spawn arguments.
#[derive(Debug, Clone)]
pub struct WorkerEndpointConfig {
    /// Private generation socket created by the supervisor.
    pub socket: PathBuf,
    /// Stable expected runtime identity.
    pub runtime_id: RuntimeId,
    /// Exact expected generation identity.
    pub generation_id: RuntimeGenerationId,
    /// Compiled worker role.
    pub role: String,
    /// Compiled worker build identifier.
    pub build: String,
    /// Worker-advertised generation invocation budget.
    pub invocation_budget: u16,
    /// Worker-advertised per-invocation event capacity.
    pub event_capacity: u16,
    /// Expected canonical parent/worker configuration digest.
    pub configuration_digest: [u8; 32],
    /// Canonical capability snapshot digest declared during the handshake.
    pub capability_digest: CapabilityDigest,
    /// Socket read/write deadline.
    pub io_timeout: Duration,
}

/// Runs the identity handshake and returns the connected private stream.
///
/// The worker samples its own clock and session identities before declaring
/// them. The caller must still complete capability discovery before advertising
/// readiness. No device or runtime is created by this function.
///
/// # Errors
///
/// Returns a typed entropy, socket, framing, or handshake validation failure.
pub fn run_worker_endpoint(
    config: &WorkerEndpointConfig,
    identities: &mut impl IdentitySource,
) -> Result<
    (
        UnixStream,
        FrameReader,
        FrameWriter,
        WorkerClockIds,
        SessionId,
    ),
    WorkerEndpointError,
> {
    let mut identity_bytes = [0_u8; 48];
    identities.fill(&mut identity_bytes)?;
    let mut control_clock_bytes = [0_u8; 16];
    control_clock_bytes.copy_from_slice(&identity_bytes[0..16]);
    let control_clock =
        ClockId::new(u128::from_be_bytes(control_clock_bytes)).ok_or(IdentityError::ZeroClock)?;
    let mut simulation_clock_bytes = [0_u8; 16];
    simulation_clock_bytes.copy_from_slice(&identity_bytes[16..32]);
    let simulation_clock = ClockId::new(u128::from_be_bytes(simulation_clock_bytes))
        .ok_or(IdentityError::ZeroClock)?;
    if control_clock == simulation_clock {
        return Err(WorkerEndpointError::DuplicateClock);
    }
    let mut session_bytes = [0_u8; 16];
    session_bytes.copy_from_slice(&identity_bytes[32..48]);
    let session = u128::from_be_bytes(session_bytes);
    if session == 0 {
        return Err(WorkerEndpointError::ZeroSession);
    }

    let mut stream = UnixStream::connect(&config.socket)?;
    stream.set_read_timeout(Some(config.io_timeout))?;
    stream.set_write_timeout(Some(config.io_timeout))?;
    let mut reader = FrameReader::new(config.runtime_id, config.generation_id);
    let received = reader.read::<wire::Hello>(&mut stream, MessageKind::Hello)?;
    if received.body.challenge.len() != 32
        || received.body.configuration_digest.as_slice() != config.configuration_digest
        || received.body.role != config.role
    {
        return Err(WorkerEndpointError::HandshakeMismatch);
    }
    let correlation = received.header.correlation_id();
    let mut writer = FrameWriter::new(config.runtime_id, config.generation_id);
    writer.write(
        &mut stream,
        MessageKind::HelloAccepted,
        correlation,
        &wire::HelloAccepted {
            challenge: received.body.challenge,
            build: config.build.clone(),
            role: config.role.clone(),
            session_id: session.to_be_bytes().to_vec(),
            capability_digest: config.capability_digest.into_bytes().to_vec(),
            invocation_budget: u32::from(config.invocation_budget),
            event_capacity: u32::from(config.event_capacity),
            clock_ids: vec![
                control_clock.get().to_be_bytes().to_vec(),
                simulation_clock.get().to_be_bytes().to_vec(),
            ],
        },
    )?;
    Ok((
        stream,
        reader,
        writer,
        WorkerClockIds {
            control: control_clock,
            simulation: simulation_clock,
        },
        SessionId::from_u128(session),
    ))
}

/// Worker-side endpoint failure before or after readiness.
#[derive(Debug)]
pub enum WorkerEndpointError {
    /// Worker identity source failed.
    Identity(IdentityError),
    /// Worker session identity was all zero.
    ZeroSession,
    /// Control and simulation clocks were assigned the same instance identity.
    DuplicateClock,
    /// Private socket operation failed.
    Io(io::Error),
    /// Framing or concrete-body validation failed.
    Protocol(FrameIoError),
    /// Challenge, role, or canonical digest did not match worker configuration.
    HandshakeMismatch,
}

impl fmt::Display for WorkerEndpointError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "worker endpoint failed: {self:?}")
    }
}

impl Error for WorkerEndpointError {}

impl From<IdentityError> for WorkerEndpointError {
    fn from(value: IdentityError) -> Self {
        Self::Identity(value)
    }
}
impl From<io::Error> for WorkerEndpointError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}
impl From<FrameIoError> for WorkerEndpointError {
    fn from(value: FrameIoError) -> Self {
        Self::Protocol(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FailingIdentity;

    impl IdentitySource for FailingIdentity {
        fn fill(&mut self, _destination: &mut [u8]) -> Result<(), IdentityError> {
            Err(IdentityError::Entropy)
        }
    }

    struct FixedIdentity([u8; 48]);

    impl IdentitySource for FixedIdentity {
        fn fill(&mut self, destination: &mut [u8]) -> Result<(), IdentityError> {
            destination.copy_from_slice(&self.0);
            Ok(())
        }
    }

    fn config() -> WorkerEndpointConfig {
        WorkerEndpointConfig {
            socket: PathBuf::from("/tmp/kinetra-endpoint-identity-must-not-connect.sock"),
            runtime_id: RuntimeId::new(1).expect("runtime id"),
            generation_id: RuntimeGenerationId::new(2).expect("generation id"),
            role: "fixture".into(),
            build: "0.4.0".into(),
            invocation_budget: 1,
            event_capacity: 64,
            configuration_digest: [3; 32],
            capability_digest: CapabilityDigest::from_bytes([4; 32]),
            io_timeout: Duration::from_secs(1),
        }
    }

    fn endpoint_error(source: &mut impl IdentitySource) -> WorkerEndpointError {
        match run_worker_endpoint(&config(), source) {
            Ok(_) => panic!("invalid worker identity unexpectedly reached socket connection"),
            Err(error) => error,
        }
    }

    #[test]
    fn entropy_failure_is_typed_before_socket_or_runtime_creation() {
        assert!(matches!(
            endpoint_error(&mut FailingIdentity),
            WorkerEndpointError::Identity(IdentityError::Entropy)
        ));
    }

    #[test]
    fn zero_worker_clock_is_rejected_before_socket_connection() {
        let mut bytes = [1; 48];
        bytes[..16].fill(0);
        assert!(matches!(
            endpoint_error(&mut FixedIdentity(bytes)),
            WorkerEndpointError::Identity(IdentityError::ZeroClock)
        ));
    }

    #[test]
    fn duplicate_worker_clocks_are_rejected_before_socket_connection() {
        let mut bytes = [3; 48];
        bytes[..16].copy_from_slice(&2_u128.to_be_bytes());
        bytes[16..32].copy_from_slice(&2_u128.to_be_bytes());
        assert!(matches!(
            endpoint_error(&mut FixedIdentity(bytes)),
            WorkerEndpointError::DuplicateClock
        ));
    }

    #[test]
    fn zero_worker_session_is_rejected_before_socket_connection() {
        let mut bytes = [0; 48];
        bytes[..16].copy_from_slice(&2_u128.to_be_bytes());
        bytes[16..32].copy_from_slice(&3_u128.to_be_bytes());
        assert!(matches!(
            endpoint_error(&mut FixedIdentity(bytes)),
            WorkerEndpointError::ZeroSession
        ));
    }
}
