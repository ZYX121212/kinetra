//! Independent finite session profile; every original heartbeat remains retained.
use super::{
    AdmissionEvidence, CYCLE, EVENT_BOUND, FINAL, PREFIX, RetainedExecutionEvent,
    WorldEvidenceExpectation, WorldEvidenceRejection, configured, stream_valid, world_admission,
    world_completion, world_cycle,
};
use kinetra_core::AuthorityEvaluation;
use kinetra_core::{
    ClockKind, ExecutionEventKind as Kind, ExecutionEventPayload as Payload, MotionAction,
    Timestamp,
};
use kinetra_protocol::VerifiedMotionReceipt;
use std::time::Duration;

/// Trusted pre-admission grant/lease policy plus separately validated World source.
/// Do not reconstruct the startup scope from the events being checked. This is
/// consistency validation outside control, never authentication or runtime replay.
#[derive(Debug, Clone, Copy)]
pub struct WorldSessionEvidenceExpectation {
    /// Original independent proposal, source, calibration, device and limits.
    pub world: WorldEvidenceExpectation,
    /// Original finite startup grant, before its source-validity intersection.
    pub authority: AuthorityEvaluation,
    /// Original initial session heartbeat on the worker Monotonic clock.
    pub heartbeat_at: Timestamp,
    /// Original exclusive initial lease deadline; not renewed by admission.
    pub lease_until: Timestamp,
    /// Trusted receipt-relative renewal window, bounded to 100ms through 5s.
    pub heartbeat_window: Duration,
}
impl WorldSessionEvidenceExpectation {
    pub(super) fn configured(&self) -> bool {
        let a = self.authority;
        configured(&self.world)
            && a.authority_id().as_u128() != 0
            && a.principal_id() == self.world.proposal.principal_id()
            && a.capability_id() == self.world.proposal.capability_id()
            && a.device_id() == self.world.device
            && (Duration::from_millis(100)..=Duration::from_secs(5))
                .contains(&self.heartbeat_window)
            && [
                a.evaluated_at(),
                a.valid_until(),
                self.heartbeat_at,
                self.lease_until,
            ]
            .into_iter()
            .all(|at| {
                at.domain().kind() == ClockKind::Monotonic && at.domain().id() == self.world.clock
            })
            && self
                .heartbeat_at
                .checked_duration_since(a.evaluated_at())
                .is_ok()
            && self
                .lease_until
                .checked_duration_since(self.heartbeat_at)
                .is_ok_and(|v| !v.is_zero())
            && a.valid_until()
                .checked_duration_since(self.lease_until)
                .is_ok()
    }
    pub(super) fn admission_matches(
        &self,
        retained: &[RetainedExecutionEvent],
        admission: &AdmissionEvidence,
    ) -> bool {
        let issued = admission.validity.issued_at();
        let source_until = self.world.publication.selection().record().valid_until();
        let grant_until = self.authority.valid_until();
        let until = if source_until.checked_duration_since(grant_until).is_ok() {
            grant_until
        } else {
            source_until
        };
        let Ok(wanted) = AuthorityEvaluation::new(
            self.authority.authority_id(),
            self.authority.principal_id(),
            self.authority.capability_id(),
            self.authority.device_id(),
            issued,
            until,
        ) else {
            return false;
        };
        matches!(retained[5].event.payload(), Payload::AuthorityAllowed { evaluation } if evaluation == wanted)
            && issued
                .checked_duration_since(self.authority.evaluated_at())
                .is_ok()
            && issued.checked_duration_since(self.heartbeat_at).is_ok()
            && self
                .lease_until
                .checked_duration_since(issued)
                .is_ok_and(|v| !v.is_zero())
            && admission.validity.expires_at() == until
            && matches!(retained[10].event.payload(), Payload::WatchdogArmed { session_id,heartbeat_at,valid_until,armed_at }
                if session_id == self.world.proposal.session_id() && heartbeat_at == self.heartbeat_at
                    && valid_until == self.lease_until && armed_at == issued)
    }
}
struct Lease {
    received: Timestamp,
    until: Timestamp,
}
impl Lease {
    fn live(&self, at: Timestamp) -> bool {
        at.checked_duration_since(self.received).is_ok()
            && self
                .until
                .checked_duration_since(at)
                .is_ok_and(|v| !v.is_zero())
    }
    fn heartbeat(
        &mut self,
        event: &RetainedExecutionEvent,
        expected: &WorldSessionEvidenceExpectation,
    ) -> bool {
        let Payload::WatchdogHeartbeat {
            session_id,
            received_at,
            valid_until,
            applied_at,
        } = event.event.payload()
        else {
            return false;
        };
        let Ok(proposed) = received_at.checked_add(expected.heartbeat_window) else {
            return false;
        };
        let grant = expected.authority.valid_until();
        let wanted = if grant.checked_duration_since(proposed).is_ok() {
            proposed
        } else {
            grant
        };
        if session_id != expected.world.proposal.session_id()
            || applied_at != event.event.recorded_at()
            || !self.live(received_at)
            || !self.live(applied_at)
            || !received_at
                .checked_duration_since(self.received)
                .is_ok_and(|v| !v.is_zero())
            || applied_at.checked_duration_since(received_at).is_err()
            || valid_until != wanted
            || !valid_until
                .checked_duration_since(self.until)
                .is_ok_and(|v| !v.is_zero())
        {
            return false;
        }
        self.received = received_at;
        self.until = valid_until;
        true
    }
}
fn heartbeat_at_boundary(
    retained: &[RetainedExecutionEvent],
    cursor: &mut usize,
    end: usize,
    lease: &mut Lease,
    expected: &WorldSessionEvidenceExpectation,
) -> Result<(), WorldEvidenceRejection> {
    if *cursor < end && retained[*cursor].event.kind() == Kind::WatchdogHeartbeat {
        if !lease.heartbeat(&retained[*cursor], expected) {
            return Err(WorldEvidenceRejection::Admission);
        }
        *cursor += 1;
    }
    Ok(())
}

fn read_cycle<'a>(
    retained: &'a [RetainedExecutionEvent],
    cursor: &mut usize,
    end: usize,
    lease: &mut Lease,
    expected: &WorldSessionEvidenceExpectation,
) -> Result<[&'a RetainedExecutionEvent; 9], WorldEvidenceRejection> {
    use WorldEvidenceRejection as E;
    let mut cycle = [&retained[0]; 9];
    for i in 0..8 {
        cycle[i] = &retained[*cursor];
        *cursor += 1;
        if cycle[i].event.kind() != CYCLE[i] {
            return Err(E::Shape);
        }
        if !lease.live(cycle[i].event.recorded_at()) {
            return Err(E::Admission);
        }
    }
    heartbeat_at_boundary(retained, cursor, end, lease, expected)?;
    if *cursor == end || retained[*cursor].event.kind() != Kind::Observed {
        return Err(E::Shape);
    }
    cycle[8] = &retained[*cursor];
    *cursor += 1;
    if !lease.live(cycle[8].event.recorded_at()) {
        return Err(E::Admission);
    }
    Ok(cycle)
}

/// Validates success with an independent short initial lease and receipt-relative
/// heartbeats at owner transition boundaries (before command/observation/verification).
/// Every original event/time remains retained and checked; no stripped stream or
/// resequencing is used. Bounds remain 4096 events/400 cycles. Source, calibration,
/// authority, permit and task deadlines are never renewed. Three-stream runtime
/// replay and transport/session authentication remain separate requirements.
/// # Errors
/// Rejects missing/unknown events, lease gaps, foreign/future/late/duplicate renewal,
/// changed grant/window, unsafe commands, or unverified physical completion.
pub fn validate_verified_world_session_evidence(
    retained: &[RetainedExecutionEvent],
    expected: &WorldSessionEvidenceExpectation,
    receipt: &VerifiedMotionReceipt,
) -> Result<(), WorldEvidenceRejection> {
    use WorldEvidenceRejection as E;
    if !expected.configured() {
        return Err(E::Configuration);
    }
    if retained.is_empty() || retained.len() > EVENT_BOUND {
        return Err(E::Stream);
    }
    if retained.len() < PREFIX.len() + CYCLE.len() + FINAL.len()
        || !retained[..PREFIX.len()]
            .iter()
            .zip(PREFIX)
            .all(|(e, k)| e.event.kind() == k)
        || !retained[retained.len() - FINAL.len()..]
            .iter()
            .zip(FINAL)
            .all(|(e, k)| e.event.kind() == k)
    {
        return Err(E::Shape);
    }
    if !stream_valid(
        retained,
        expected.world.proposal.execution_id(),
        expected.world.clock,
    ) {
        return Err(E::Stream);
    }
    let admission = world_admission(retained, &expected.world, Some(expected))?;
    let mut lease = Lease {
        received: expected.heartbeat_at,
        until: expected.lease_until,
    };
    let mut cursor = PREFIX.len();
    let end = retained.len() - FINAL.len();
    let mut count = 0;
    let mut remaining = expected.world.permit_use_limit.get();
    let mut previous_state = admission.state.evaluation().state_version();
    let mut last = None;
    let mut stopped = false;
    while cursor < end {
        heartbeat_at_boundary(retained, &mut cursor, end, &mut lease, expected)?;
        if cursor == end {
            break;
        }
        if stopped || count == 400 || end - cursor < 9 {
            return Err(E::Shape);
        }
        let prefix_end = cursor;
        let cycle = read_cycle(retained, &mut cursor, end, &mut lease, expected)?;
        remaining = remaining
            .checked_sub(1)
            .ok_or(E::ControlCycle { index: count })?;
        let evidence = world_cycle(
            cycle,
            &retained[..prefix_end],
            &expected.world,
            &admission,
            remaining,
            previous_state,
        )
        .ok_or(E::ControlCycle { index: count })?;
        previous_state = evidence.action.command_evaluation().state_version();
        stopped = matches!(
            cycle[5].event.payload(),
            Payload::WorldCommandPrepared {
                action: MotionAction::Stop,
                ..
            }
        );
        last = Some(evidence);
        count += 1;
    }
    if !retained[end..]
        .iter()
        .all(|e| lease.live(e.event.recorded_at()))
        || !lease.live(receipt.recorded_at())
        || receipt.recorded_at() != retained[retained.len() - 1].event.recorded_at()
    {
        return Err(E::Admission);
    }
    world_completion(
        retained,
        &expected.world,
        receipt,
        &last.ok_or(E::Shape)?,
        count,
        stopped,
    )
}

#[path = "world_terminal.rs"]
mod terminal;
pub use terminal::{WorldSessionStopCause, validate_terminal_world_session_evidence};
