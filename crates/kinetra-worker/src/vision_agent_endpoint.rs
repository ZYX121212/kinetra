//! Finite public SDK startup exchange outside control, on the commissioned socket.
use super::BootstrapError;
use crate::vision_motion::{VisionWorldOwner, WorldAgentEvidence};
use kinetra_agent::{
    AgentFrame, AgentFrameReader, AgentFrameWriter, AgentState, AgentStateQuery, AgentStateSource,
    AgentWorldScene, LocalAgentService,
};
use kinetra_core::{ClockId, CorrelationId, SessionId, Timestamp, WorldEntitySelection};
use kinetra_protocol::{
    AgentInvocationAccepted, AgentInvocationRequest, CapabilityManifestSnapshot, FrameReader,
    FrameWriter, MessageKind, encode_discovery_snapshot, wire,
};
use std::{fs::File, os::unix::net::UnixStream, path::Path, time::Instant};

pub(super) struct PendingCall {
    pub(super) service: LocalAgentService<WorldAgentEvidence>,
    pub(super) request: AgentInvocationRequest,
    pub(super) accepted: AgentInvocationAccepted,
    pub(super) proposal: kinetra_runtime::WorldMotionSkillRequest,
}
struct SceneSource {
    selection: WorldEntitySelection,
    current: Timestamp,
}
impl AgentStateSource for SceneSource {
    type Error = BootstrapError;
    fn read_state(
        &mut self,
        query: AgentStateQuery,
        at: Timestamp,
    ) -> Result<AgentState, Self::Error> {
        if query != AgentStateQuery::WorldScene {
            return Err(BootstrapError::Configuration);
        }
        self.current
            .checked_duration_since(at)
            .map_err(BootstrapError::contract)?;
        AgentWorldScene::new(
            self.selection.scene_revision(),
            at,
            &[self.selection.record()],
        )
        .map(AgentState::WorldScene)
        .map_err(BootstrapError::contract)
    }
}

/// Exactly one private manifest barrier, one public discovery, one World read,
/// and one public invocation. Every I/O has the commissioned socket timeout.
#[expect(
    clippy::too_many_arguments,
    reason = "explicit existing endpoint identity, codecs and independent manifest"
)]
pub(super) fn prepare(
    world: &mut VisionWorldOwner,
    root: &Path,
    stream: &mut UnixStream,
    mut reader: FrameReader,
    mut writer: FrameWriter,
    snapshot: &CapabilityManifestSnapshot,
    session: SessionId,
    origin: Instant,
    clock: ClockId,
) -> Result<(PendingCall, FrameReader, FrameWriter), BootstrapError> {
    let private = reader
        .read::<wire::DiscoveryRequest>(stream, MessageKind::DiscoveryRequest)
        .map_err(BootstrapError::contract)?;
    writer
        .write(
            stream,
            MessageKind::DiscoverySnapshot,
            private.header.correlation_id(),
            &encode_discovery_snapshot(snapshot),
        )
        .map_err(BootstrapError::contract)?;
    let now = || crate::app::control_timestamp(origin, clock);
    let (mut service, session_accepted) = world.agent_service(session, now())?;
    let mut reader = AgentFrameReader::from_protocol_reader(reader);
    let mut writer = AgentFrameWriter::from_protocol_writer(writer);
    writer
        .write(
            stream,
            private.header.correlation_id(),
            &AgentFrame::SessionAccepted(session_accepted),
        )
        .map_err(BootstrapError::contract)?;
    let discovery = reader.read(stream).map_err(BootstrapError::contract)?;
    if !matches!(discovery.frame(), AgentFrame::CapabilityRequest(_)) {
        return Err(BootstrapError::Configuration);
    }
    let response = service
        .handle(discovery)
        .map_err(BootstrapError::contract)?
        .ok_or(BootstrapError::Disconnected)?;
    writer
        .write(stream, response.correlation_id(), response.frame())
        .map_err(BootstrapError::contract)?;
    let state = reader.read(stream).map_err(BootstrapError::contract)?;
    if !matches!(state.frame(), AgentFrame::StateRequest(_)) {
        return Err(BootstrapError::Configuration);
    }
    let current = now();
    let mut source = SceneSource {
        selection: world.selected(current)?,
        current,
    };
    let response = service
        .handle_state(state, &mut source)
        .map_err(BootstrapError::contract)?
        .ok_or(BootstrapError::Disconnected)?;
    writer
        .write(stream, response.correlation_id(), response.frame())
        .map_err(BootstrapError::contract)?;
    let invoke = reader.read(stream).map_err(BootstrapError::contract)?;
    let AgentFrame::InvokeSkill(request) = invoke.frame() else {
        return Err(BootstrapError::Configuration);
    };
    let request = *request;
    now()
        .checked_duration_since(request.requested_at())
        .map_err(BootstrapError::contract)?;
    let response = service
        .handle(invoke)
        .map_err(BootstrapError::contract)?
        .ok_or(BootstrapError::Disconnected)?;
    let AgentFrame::InvocationAccepted(accepted) = response.into_frame() else {
        return Err(BootstrapError::Configuration);
    };
    let proposal = service
        .pending_world_request(request.invocation_id(), now())
        .map_err(BootstrapError::contract)?;
    retain_call(world, root, &request, accepted)?;
    Ok((
        PendingCall {
            service,
            request,
            accepted,
            proposal,
        },
        reader.into_protocol_reader(),
        writer.into_protocol_writer(),
    ))
}

// This is a separate canonical semantic archive, not a recording of socket
// frame sequence. Original identity/selection/time are retained without renewal.
fn retain_call(
    world: &VisionWorldOwner,
    root: &Path,
    request: &AgentInvocationRequest,
    accepted: AgentInvocationAccepted,
) -> Result<(), BootstrapError> {
    let (runtime, generation) = world.preparation_identity();
    let path = root.join("public-agent-call.frames");
    let mut file = File::create_new(&path).map_err(BootstrapError::Io)?;
    let mut writer = AgentFrameWriter::new(runtime, generation);
    writer
        .write(
            &mut file,
            request.correlation_id(),
            &AgentFrame::InvokeSkill(*request),
        )
        .map_err(BootstrapError::contract)?;
    writer
        .write(
            &mut file,
            request.correlation_id(),
            &AgentFrame::InvocationAccepted(accepted),
        )
        .map_err(BootstrapError::contract)?;
    file.sync_all().map_err(BootstrapError::Io)?;
    drop(file);
    let mut file = File::open(path).map_err(BootstrapError::Io)?;
    let mut reader = AgentFrameReader::new(runtime, generation);
    for expected in [
        AgentFrame::InvokeSkill(*request),
        AgentFrame::InvocationAccepted(accepted),
    ] {
        let actual = reader.read(&mut file).map_err(BootstrapError::contract)?;
        if actual.correlation_id() != request.correlation_id() || actual.into_frame() != expected {
            return Err(BootstrapError::FileEvidence);
        }
    }
    File::open(root)
        .and_then(|f| f.sync_all())
        .map_err(BootstrapError::Io)
}

pub(super) fn retain_receipt(
    world: &VisionWorldOwner,
    root: &Path,
    correlation: CorrelationId,
    receipt: kinetra_protocol::AgentInvocationReceipt,
) -> Result<(), BootstrapError> {
    let (runtime, generation) = world.preparation_identity();
    let path = root.join("public-agent-receipt.frame");
    let mut file = File::create_new(&path).map_err(BootstrapError::Io)?;
    let frame = AgentFrame::InvocationReceipt(receipt);
    AgentFrameWriter::new(runtime, generation)
        .write(&mut file, correlation, &frame)
        .map_err(BootstrapError::contract)?;
    file.sync_all().map_err(BootstrapError::Io)?;
    drop(file);
    let reopened = AgentFrameReader::new(runtime, generation)
        .read(&mut File::open(path).map_err(BootstrapError::Io)?)
        .map_err(BootstrapError::contract)?;
    if reopened.correlation_id() != correlation || reopened.into_frame() != frame {
        return Err(BootstrapError::FileEvidence);
    }
    File::open(root)
        .and_then(|f| f.sync_all())
        .map_err(BootstrapError::Io)
}
