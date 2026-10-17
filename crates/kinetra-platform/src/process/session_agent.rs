//! Bounded public World invocation token; no socket, device or backend ownership.
use super::{
    CancellationSignal, InvocationError, MonitorCommand, MoveCancellationHandle, PendingMove,
    PendingWorld, WorkerSession,
};
use crate::process::{SupervisedInvocationOutcome, VisualAgentDiscovery};
use kinetra_core::{CorrelationId, InvocationId};
use kinetra_protocol::{
    AgentInvocationAccepted, AgentInvocationArguments, AgentInvocationReceipt,
    AgentInvocationRequest,
};
use std::{
    sync::{
        Arc,
        atomic::AtomicBool,
        mpsc::{self, Receiver},
    },
    time::Duration,
};

/// Joint original public metadata and independently verified physical outcome.
#[derive(Debug)]
pub struct SupervisedAgentWorldOutcome {
    /// Original complete public request, with no time or selection replacement.
    pub request: AgentInvocationRequest,
    /// Actual SDK acceptance bound to the original request and commissioned IDs.
    pub accepted: AgentInvocationAccepted,
    /// Actual public receipt received after the exact complete physical ACK.
    pub receipt: AgentInvocationReceipt,
    /// Original full independently validated physical result; never inferred from the public receipt.
    pub physical: SupervisedInvocationOutcome,
}
/// One public World call using the generation's existing bounded invocation slot.
pub struct PendingAgentWorld {
    pending: PendingWorld,
    public: Receiver<(AgentInvocationAccepted, AgentInvocationReceipt)>,
    request: AgentInvocationRequest,
}
impl PendingAgentWorld {
    /// Returns a bounded cancellation handle, never evidence of actual stopping.
    #[must_use]
    pub fn cancellation_handle(&self) -> MoveCancellationHandle {
        self.pending.cancellation_handle()
    }
    /// Waits outside control for both original physical and matching public results.
    /// # Errors
    /// Rejects incomplete evidence, missing/mismatched public receipt or monitor loss.
    /// Terminal physical outcomes remain terminal even when metadata was delivered.
    pub fn wait_outcome(self) -> Result<SupervisedAgentWorldOutcome, InvocationError> {
        let physical = self.pending.wait_outcome()?;
        let (accepted, receipt) = self
            .public
            .recv_timeout(Duration::from_secs(1))
            .map_err(|_| InvocationError::MonitorDisconnected)?;
        Ok(SupervisedAgentWorldOutcome {
            request: self.request,
            accepted,
            receipt,
            physical,
        })
    }
}
impl WorkerSession {
    /// Returns original bounded public discovery when commissioned in Agent mode.
    /// Decode `world_response` with the Agent SDK before forming a full selection.
    #[must_use]
    pub fn visual_agent_discovery(&self) -> Option<&VisualAgentDiscovery> {
        self.visual_agent.as_deref()
    }
    /// Queues the original complete World request on the single invocation slot.
    /// The independent monitor rechecks its full selection before writing it, then
    /// validates original preparation and all physical evidence before final ACK.
    /// # Errors
    /// Rejects other modes, identities, request times, families, budgets or queues.
    /// Queue admission does not confirm SDK/owner acceptance or physical success.
    pub fn start_agent_world(
        &self,
        request: &AgentInvocationRequest,
    ) -> Result<PendingAgentWorld, InvocationError> {
        let discovery = self
            .visual_agent_discovery()
            .ok_or(InvocationError::InvalidRequest)?;
        if request.session_id() != discovery.accepted().session_id()
            || request.invocation_id() != InvocationId::from_u128(0xfd60)
            || Some(request.correlation_id()) != CorrelationId::new(2)
            || request.requested_at() != discovery.accepted().accepted_at()
            || !matches!(
                request.arguments(),
                AgentInvocationArguments::WorldMoveTo(_)
            )
            || discovery
                .accepted()
                .valid_until()
                .checked_duration_since(request.deadline())
                .is_err()
        {
            return Err(InvocationError::InvalidRequest);
        }
        self.invocation_slot.claim()?;
        let (reply, response) = mpsc::sync_channel(1);
        let (public, public_response) = mpsc::sync_channel(1);
        let (sender, cancellation): (_, Receiver<CancellationSignal>) = mpsc::sync_channel(1);
        let handle = MoveCancellationHandle {
            requested: Arc::new(AtomicBool::new(false)),
            sender,
        };
        let Some(commands) = self.commands.as_ref() else {
            self.invocation_slot.release_unqueued();
            return Err(InvocationError::MonitorDisconnected);
        };
        if let Err(error) = commands.try_send(MonitorCommand::InvokeAgentWorld {
            request: Box::new(*request),
            cancellation,
            reply,
            public,
        }) {
            self.invocation_slot.release_unqueued();
            return Err(match error {
                mpsc::TrySendError::Full(_) => InvocationError::Busy,
                mpsc::TrySendError::Disconnected(_) => InvocationError::MonitorDisconnected,
            });
        }
        Ok(PendingAgentWorld {
            pending: PendingWorld(PendingMove {
                cancellation: handle,
                response,
                timeout: Duration::from_secs(12),
            }),
            public: public_response,
            request: *request,
        })
    }
    /// Invokes one full public World selection and waits outside control.
    /// # Errors
    /// Uses the exact bounded admission and joint evidence contract of `start_agent_world`.
    pub fn invoke_agent_world(
        &self,
        request: &AgentInvocationRequest,
    ) -> Result<SupervisedAgentWorldOutcome, InvocationError> {
        self.start_agent_world(request)?.wait_outcome()
    }
}
