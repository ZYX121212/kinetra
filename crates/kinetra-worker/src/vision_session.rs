//! Trusted session scope and bounded signal application within the device owner.
use super::{MAX_CYCLES, RunFailure, VisionWorldOwner, WorldMotionSkillRequest};
use crate::vision_bootstrap::BootstrapError;
use kinetra_core::{
    ActionId, AuthorityEvaluation, CancellationReason, InvocationId, SessionId, StateVersion,
    Timestamp,
};
use kinetra_runtime::{MotionCancellationRequest, MotionFallbackTiming, SessionLease};

/// Independent finite startup grant and initial session lease; not authentication.
#[derive(Clone, Copy)]
pub(crate) struct WorldSessionScope {
    pub(super) authority: AuthorityEvaluation,
    pub(super) lease: SessionLease,
}
impl WorldSessionScope {
    pub(crate) fn new(
        authority: AuthorityEvaluation,
        lease: SessionLease,
    ) -> Result<Self, BootstrapError> {
        if authority.authority_id().as_u128() == 0
            || authority.principal_id().as_u128() == 0
            || lease.session_id().as_u128() == 0
            || authority.capability_id() != super::super::WORLD_CAPABILITY
            || authority.device_id() != kinetra_core::DeviceId::from_u128(0xfd01)
            || lease
                .heartbeat_at()
                .checked_duration_since(authority.evaluated_at())
                .is_err()
            || authority
                .valid_until()
                .checked_duration_since(lease.valid_until())
                .is_err()
        {
            return Err(BootstrapError::contract(RunFailure::Scope));
        }
        Ok(Self { authority, lease })
    }
}
/// One already routed nonblocking control signal; contains no actuator command.
#[derive(Clone, Copy)]
pub(crate) enum WorldControlSignal {
    Continue,
    Heartbeat {
        session: SessionId,
        received_at: Timestamp,
        valid_until: Timestamp,
    },
    Cancel {
        invocation: InvocationId,
    },
    Shutdown {
        session: SessionId,
    },
    IngressFault,
    AcceptanceUnavailable,
    SessionEnded {
        session: SessionId,
    },
}
#[allow(clippy::result_large_err)] // Inline control fault until bounded Stop settlement.
impl VisionWorldOwner {
    pub(super) fn apply_control(
        &mut self,
        request: &WorldMotionSkillRequest,
        scope: WorldSessionScope,
        signal: WorldControlSignal,
        at: Timestamp,
        cycles: u32,
    ) -> Result<bool, RunFailure> {
        let reason = match signal {
            WorldControlSignal::Continue => None,
            WorldControlSignal::Heartbeat {
                session,
                received_at,
                valid_until,
            } => {
                if session != scope.lease.session_id()
                    || at.checked_duration_since(received_at).is_err()
                    || scope
                        .authority
                        .valid_until()
                        .checked_duration_since(valid_until)
                        .is_err()
                {
                    return Err(RunFailure::Scope);
                }
                self.execution
                    .heartbeat_observed(session, received_at, valid_until, at)
                    .map_err(RunFailure::Runtime)?;
                None
            }
            WorldControlSignal::Cancel { invocation } => {
                if invocation != request.proposal().invocation_id() {
                    return Err(RunFailure::Scope);
                }
                Some(CancellationReason::CallerRequested)
            }
            WorldControlSignal::IngressFault => return Err(RunFailure::Scope),
            WorldControlSignal::AcceptanceUnavailable => {
                return Err(RunFailure::AcceptancePublication);
            }
            WorldControlSignal::Shutdown { session } => {
                if session != scope.lease.session_id() {
                    return Err(RunFailure::Scope);
                }
                Some(CancellationReason::Shutdown)
            }
            WorldControlSignal::SessionEnded { session } => {
                if session != scope.lease.session_id() {
                    return Err(RunFailure::Scope);
                }
                Some(CancellationReason::SessionEnded)
            }
        };
        let snapshot = self.snapshot(at, StateVersion::new(u64::from(cycles) + 2))?;
        let action = ActionId::from_u128(0x40000 + u128::from(cycles));
        let timing = MotionFallbackTiming::new(at, at, at, at).map_err(RunFailure::Timing)?;
        let stopping = if let Some(reason) = reason {
            self.execution
                .cancel(
                    MotionCancellationRequest::new(reason, at, action, timing),
                    &snapshot,
                    &mut self.device,
                )
                .map_err(RunFailure::Runtime)?;
            true
        } else {
            matches!(
                self.execution
                    .check_watchdog(at, action, &snapshot, timing, &mut self.device)
                    .map_err(RunFailure::Runtime)?,
                kinetra_runtime::MotionStepOutcome::Advanced(
                    kinetra_runtime::WatchdogStatus::FallbackDispatched(_)
                ) | kinetra_runtime::MotionStepOutcome::Terminated(_)
            )
        };
        // Action ID range is separate from normal commands, verification and error recovery.
        debug_assert!(cycles <= MAX_CYCLES);
        Ok(stopping)
    }
}

/// Exclusive consumer of the existing ingress lanes; no socket or device access.
/// Cancellation has priority over heartbeat. Either producer loss revokes the
/// session even when stale heartbeat entries remain queued. Work is one pop per
/// lane at most, with no allocation, waiting, or retry.
pub(crate) struct WorldControlInbox {
    critical: kinetra_platform::process::LaneConsumer<crate::transport::CriticalCommand>,
    lease: kinetra_platform::process::LaneConsumer<crate::transport::LeaseHeartbeat>,
    pub(super) scope: WorldSessionScope,
    pub(super) heartbeat_window: std::time::Duration,
}
impl WorldControlInbox {
    /// Window is independently configured; a peer supplies only session identity.
    pub(crate) fn new(
        critical: kinetra_platform::process::LaneConsumer<crate::transport::CriticalCommand>,
        lease: kinetra_platform::process::LaneConsumer<crate::transport::LeaseHeartbeat>,
        scope: WorldSessionScope,
        heartbeat_window: std::time::Duration,
    ) -> Result<Self, BootstrapError> {
        if !(std::time::Duration::from_millis(100)..=std::time::Duration::from_secs(5))
            .contains(&heartbeat_window)
        {
            return Err(BootstrapError::contract(RunFailure::Scope));
        }
        Ok(Self {
            critical,
            lease,
            scope,
            heartbeat_window,
        })
    }
    pub(crate) fn poll(&mut self) -> WorldControlSignal {
        if let Some(command) = self.critical.pop() {
            return match command {
                crate::transport::CriticalCommand::Cancel { invocation_id } => {
                    WorldControlSignal::Cancel {
                        invocation: invocation_id,
                    }
                }
                crate::transport::CriticalCommand::Shutdown { .. } => {
                    WorldControlSignal::Shutdown {
                        session: self.scope.lease.session_id(),
                    }
                }
            };
        }
        if self.critical.is_abandoned() || self.lease.is_abandoned() {
            return WorldControlSignal::SessionEnded {
                session: self.scope.lease.session_id(),
            };
        }
        let Some(heartbeat) = self.lease.pop() else {
            return WorldControlSignal::Continue;
        };
        let Ok(proposed_until) = heartbeat.received_at.checked_add(self.heartbeat_window) else {
            return WorldControlSignal::IngressFault;
        };
        let grant_until = self.scope.authority.valid_until();
        let valid_until = match grant_until.checked_duration_since(proposed_until) {
            Ok(_) => proposed_until,
            Err(_) if proposed_until.checked_duration_since(grant_until).is_ok() => grant_until,
            Err(_) => return WorldControlSignal::IngressFault,
        };
        WorldControlSignal::Heartbeat {
            session: heartbeat.session_id,
            received_at: heartbeat.received_at,
            valid_until,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{CriticalCommand, LeaseHeartbeat};
    use kinetra_core::{AuthorityId, ClockDomain, ClockId, ClockKind, CorrelationId, PrincipalId};
    use kinetra_platform::process::{LaneCapacity, bounded_lane};
    use std::time::Duration;

    fn at(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::new(ClockKind::Monotonic, ClockId::new(1).expect("clock")),
            nanos,
        )
    }
    fn scope() -> WorldSessionScope {
        WorldSessionScope::new(
            AuthorityEvaluation::new(
                AuthorityId::from_u128(1),
                PrincipalId::from_u128(2),
                super::super::super::WORLD_CAPABILITY,
                kinetra_core::DeviceId::from_u128(0xfd01),
                at(0),
                at(2_000_000_000),
            )
            .expect("grant"),
            SessionLease::new(SessionId::from_u128(3), at(0), at(500_000_000)).expect("lease"),
        )
        .expect("independent scope")
    }
    #[test]
    fn visual_ingress_inbox_prioritizes_critical_without_rewriting_original_heartbeat() {
        let (mut critical, critical_rx) = bounded_lane(LaneCapacity::new(1).expect("capacity"));
        let (mut lease, lease_rx) = bounded_lane(LaneCapacity::new(1).expect("capacity"));
        let mut inbox =
            WorldControlInbox::new(critical_rx, lease_rx, scope(), Duration::from_secs(1))
                .expect("window");
        assert!(
            lease
                .push(LeaseHeartbeat {
                    session_id: SessionId::from_u128(3),
                    received_at: at(600_000_000)
                })
                .is_ok()
        );
        assert!(
            critical
                .push(CriticalCommand::Cancel {
                    invocation_id: InvocationId::from_u128(4)
                })
                .is_ok()
        );
        assert!(
            matches!(inbox.poll(), WorldControlSignal::Cancel { invocation } if invocation == InvocationId::from_u128(4))
        );
        assert!(
            matches!(inbox.poll(), WorldControlSignal::Heartbeat { session, received_at, valid_until }
            if session == SessionId::from_u128(3) && received_at == at(600_000_000) && valid_until == at(1_600_000_000))
        );
        assert!(matches!(inbox.poll(), WorldControlSignal::Continue));
        assert!(
            critical
                .push(CriticalCommand::Shutdown {
                    correlation: CorrelationId::new(5).expect("correlation")
                })
                .is_ok()
        );
        assert!(
            matches!(inbox.poll(), WorldControlSignal::Shutdown { session } if session == SessionId::from_u128(3))
        );
        assert!(
            lease
                .push(LeaseHeartbeat {
                    session_id: SessionId::from_u128(3),
                    received_at: at(1_500_000_000)
                })
                .is_ok()
        );
        assert!(
            matches!(inbox.poll(), WorldControlSignal::Heartbeat { received_at, valid_until, .. }
            if received_at == at(1_500_000_000) && valid_until == at(2_000_000_000))
        );
    }
    #[test]
    fn visual_ingress_inbox_loss_overflow_and_window_bounds_fail_closed() {
        for case in 0..5 {
            let (critical, critical_rx) =
                bounded_lane::<CriticalCommand>(LaneCapacity::new(1).expect("capacity"));
            let (mut lease, lease_rx) = bounded_lane(LaneCapacity::new(1).expect("capacity"));
            let window = match case {
                3 => Duration::from_millis(99),
                4 => Duration::from_secs(6),
                _ => Duration::from_secs(1),
            };
            let result = WorldControlInbox::new(critical_rx, lease_rx, scope(), window);
            if case >= 3 {
                assert!(result.is_err());
                continue;
            }
            let mut inbox = result.expect("finite window");
            assert!(
                lease
                    .push(LeaseHeartbeat {
                        session_id: SessionId::from_u128(3),
                        received_at: at(if case == 2 { u64::MAX } else { 600_000_000 })
                    })
                    .is_ok()
            );
            match case {
                0 => {
                    drop(critical);
                    assert!(matches!(
                        inbox.poll(),
                        WorldControlSignal::SessionEnded { .. }
                    ));
                }
                1 => {
                    drop(lease);
                    assert!(matches!(
                        inbox.poll(),
                        WorldControlSignal::SessionEnded { .. }
                    ));
                }
                _ => assert!(matches!(inbox.poll(), WorldControlSignal::IngressFault)),
            }
        }
    }
}
