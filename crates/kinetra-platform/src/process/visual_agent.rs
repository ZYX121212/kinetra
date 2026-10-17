//! Finite public commissioning outside child control; protocol-only parent metadata.
use super::{PreparedVisualLaunch, VisualMode, VisualSimulationLaunch};
use crate::process::{SpawnError, supervisor::map_handshake_frame_error};
use kinetra_core::{ClockId, ClockKind, CorrelationId, SessionId, SkillId};
use kinetra_protocol::{
    AgentCapabilitySnapshot, AgentSessionAccepted, AgentSkillArguments, AgentWorldMotionProfile,
    CapabilityManifestSnapshot, FrameReader, FrameWriter, MessageKind, agent_wire,
    decode_agent_capability_snapshot, decode_agent_session_accepted,
};
use std::{os::unix::net::UnixStream, sync::Arc};

/// Original public commissioning and finite discovery on one supervised generation.
/// The World response is still wire metadata: decode it with the Agent SDK before
/// selecting an entity. It grants neither freshness at action time nor authority.
#[derive(Debug)]
pub struct VisualAgentDiscovery {
    accepted: AgentSessionAccepted,
    capabilities: AgentCapabilitySnapshot,
    world: agent_wire::StateResponse,
}
impl VisualAgentDiscovery {
    /// Returns the unchanged worker commissioning and original finite horizon.
    #[must_use]
    pub const fn accepted(&self) -> AgentSessionAccepted {
        self.accepted
    }
    /// Returns bounded public capability metadata checked against the private manifest.
    #[must_use]
    pub const fn capabilities(&self) -> &AgentCapabilitySnapshot {
        &self.capabilities
    }
    /// Returns the original World response for semantic validation by the Agent SDK.
    /// It has not been promoted to a domain state by the transport layer.
    #[must_use]
    pub const fn world_response(&self) -> &agent_wire::StateResponse {
        &self.world
    }
}
impl VisualSimulationLaunch {
    pub(super) const fn role(&self) -> &'static str {
        match self.mode {
            VisualMode::Internal => "visual-sim-stream-worker",
            VisualMode::Agent => "visual-agent-sim-worker",
        }
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "original codec ownership, independent launch and handshake scope remain explicit"
    )]
    pub(in crate::process) fn commission_agent(
        &self,
        prepared: &mut PreparedVisualLaunch,
        stream: &mut UnixStream,
        reader: &mut FrameReader,
        writer: &mut FrameWriter,
        session: SessionId,
        clock: ClockId,
        manifest: &CapabilityManifestSnapshot,
    ) -> Result<(), SpawnError> {
        if self.mode != VisualMode::Agent {
            return Ok(());
        }
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(1)))
            .map_err(SpawnError::Accept)?;
        let correlation = CorrelationId::new(u128::MAX).expect("original discovery correlation");
        let received = reader
            .read::<agent_wire::SessionAccepted>(stream, MessageKind::AgentSessionAccepted)
            .map_err(map_handshake_frame_error)?;
        if received.header.correlation_id() != correlation {
            return Err(SpawnError::VisualConfiguration);
        }
        let wire_accepted = received.body;
        let accepted = decode_agent_session_accepted(wire_accepted.clone())
            .map_err(|_| SpawnError::VisualConfiguration)?;
        Self::validate_commissioning(prepared, accepted, session, clock, manifest)?;
        writer
            .write(
                stream,
                MessageKind::AgentCapabilityRequest,
                correlation,
                &agent_wire::CapabilityRequest {
                    session_id: session.as_u128().to_be_bytes().to_vec(),
                },
            )
            .map_err(map_handshake_frame_error)?;
        let response = reader
            .read::<agent_wire::CapabilitySnapshot>(stream, MessageKind::AgentCapabilitySnapshot)
            .map_err(map_handshake_frame_error)?;
        let (reported_session, capabilities) = decode_agent_capability_snapshot(response.body)
            .map_err(|_| SpawnError::VisualConfiguration)?;
        let expected = AgentCapabilitySnapshot::from_manifest(manifest)
            .with_skill_arguments(&[(
                SkillId::from_u128(0xfd51),
                AgentSkillArguments::WorldMoveTo(
                    AgentWorldMotionProfile::new(
                        self.template.control_frame,
                        self.template.minimum_confidence,
                    )
                    .map_err(|_| SpawnError::VisualConfiguration)?,
                ),
            )])
            .map_err(|_| SpawnError::VisualConfiguration)?;
        if response.header.correlation_id() != correlation
            || reported_session != session
            || capabilities != expected
        {
            return Err(SpawnError::VisualConfiguration);
        }
        writer
            .write(
                stream,
                MessageKind::AgentStateRequest,
                correlation,
                &agent_wire::StateRequest {
                    session_id: session.as_u128().to_be_bytes().to_vec(),
                    query: agent_wire::StateQuery::WorldScene as i32,
                    at: wire_accepted.accepted_at.clone(),
                },
            )
            .map_err(map_handshake_frame_error)?;
        let response = reader
            .read::<agent_wire::StateResponse>(stream, MessageKind::AgentStateResponse)
            .map_err(map_handshake_frame_error)?;
        if response.header.correlation_id() != correlation
            || response.body.session_id != wire_accepted.session_id
            || response.body.at != wire_accepted.accepted_at
            || !matches!(
                response.body.state,
                Some(agent_wire::state_response::State::WorldScene(_))
            )
        {
            return Err(SpawnError::VisualConfiguration);
        }
        stream.set_read_timeout(None).map_err(SpawnError::Accept)?;
        prepared.agent = Some(Arc::new(VisualAgentDiscovery {
            accepted,
            capabilities,
            world: response.body,
        }));
        Ok(())
    }
    fn validate_commissioning(
        prepared: &PreparedVisualLaunch,
        accepted: AgentSessionAccepted,
        session: SessionId,
        clock: ClockId,
        manifest: &CapabilityManifestSnapshot,
    ) -> Result<(), SpawnError> {
        if accepted.session_id() != session
            || accepted.capability_digest() != manifest.digest()
            || accepted.accepted_at().domain().kind() != ClockKind::Monotonic
            || accepted.accepted_at().domain().id() != clock
            || accepted
                .accepted_at()
                .checked_duration_since(prepared.prepared.publication().published_at())
                .is_err()
            || accepted
                .valid_until()
                .checked_duration_since(accepted.accepted_at())
                .is_err()
            || accepted.valid_until() != prepared.semantic_until
        {
            return Err(SpawnError::VisualConfiguration);
        }
        Ok(())
    }
}
