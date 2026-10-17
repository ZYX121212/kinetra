use std::{error::Error, fmt, time::Duration};

use kinetra_core::{
    ActionId, DeviceDispatchAck, EmergencyStopLatch, ExecutionStage, FallbackTrigger, MotionDevice,
    StateSnapshot, TimeError, Timestamp,
};

use super::{
    CycleClock, MotionExecutionError, MotionExecutionOrchestrator, MotionFallbackTiming,
    MotionStepOutcome, PlanarPose, WatchdogStatus,
};

/// Validated maximum interval between local safety-supervisor ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MotionSupervisorCadence(Duration);

impl MotionSupervisorCadence {
    /// Creates a non-zero maximum tick interval.
    ///
    /// # Errors
    ///
    /// Returns [`MotionSupervisorCadenceError::Zero`] when `interval` cannot
    /// provide a future supervisor deadline.
    pub fn new(interval: Duration) -> Result<Self, MotionSupervisorCadenceError> {
        if interval.is_zero() {
            Err(MotionSupervisorCadenceError::Zero)
        } else {
            Ok(Self(interval))
        }
    }

    /// Returns the maximum interval between successful healthy ticks.
    #[must_use]
    pub const fn interval(self) -> Duration {
        self.0
    }
}

/// Invalid local supervisor cadence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionSupervisorCadenceError {
    /// A zero interval has no future tick deadline.
    Zero,
}

impl fmt::Display for MotionSupervisorCadenceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Zero => formatter.write_str("motion supervisor cadence is zero"),
        }
    }
}

impl Error for MotionSupervisorCadenceError {}

/// Immutable inputs for one deterministic local supervisor tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionSupervisorTick {
    checked_at: Timestamp,
    emergency_stop: Option<EmergencyStopLatch>,
    fallback_action_id: ActionId,
    fallback_timing: MotionFallbackTiming,
    watchdog_checked_at: Timestamp,
}

impl MotionSupervisorTick {
    /// Creates one local tick and its preallocated fallback identity/timing.
    #[must_use]
    pub const fn new(
        checked_at: Timestamp,
        fallback_action_id: ActionId,
        fallback_timing: MotionFallbackTiming,
        emergency_stop: Option<EmergencyStopLatch>,
    ) -> Self {
        Self::new_with_watchdog_check(
            checked_at,
            checked_at,
            fallback_action_id,
            fallback_timing,
            emergency_stop,
        )
    }

    /// Creates a tick whose watchdog and execution timelines are independent.
    ///
    /// `watchdog_checked_at` determines session-lease expiry. `checked_at`
    /// orders supervisor evidence and physical work. The clocks are never
    /// compared or offset-estimated.
    #[must_use]
    pub const fn new_with_watchdog_check(
        checked_at: Timestamp,
        watchdog_checked_at: Timestamp,
        fallback_action_id: ActionId,
        fallback_timing: MotionFallbackTiming,
        emergency_stop: Option<EmergencyStopLatch>,
    ) -> Self {
        Self {
            checked_at,
            emergency_stop,
            fallback_action_id,
            fallback_timing,
            watchdog_checked_at,
        }
    }

    /// Returns when the local supervisor evaluated its inputs.
    #[must_use]
    pub const fn checked_at(self) -> Timestamp {
        self.checked_at
    }

    /// Returns the source-clock instant used for the session lease check.
    #[must_use]
    pub const fn watchdog_checked_at(self) -> Timestamp {
        self.watchdog_checked_at
    }

    /// Returns the fallback action identity reserved for this tick.
    #[must_use]
    pub const fn fallback_action_id(self) -> ActionId {
        self.fallback_action_id
    }

    /// Returns ordered timing used only if this tick dispatches fallback.
    #[must_use]
    pub const fn fallback_timing(self) -> MotionFallbackTiming {
        self.fallback_timing
    }

    /// Returns a newly observed emergency-stop latch, when present.
    #[must_use]
    pub const fn emergency_stop(self) -> Option<EmergencyStopLatch> {
        self.emergency_stop
    }
}

/// Result of one supervisor tick that did not immediately terminate execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MotionSupervisorStatus {
    /// No local safety trigger was active and the next cadence deadline is armed.
    Healthy {
        /// Inclusive latest on-time instant for the next tick.
        next_tick_deadline: Timestamp,
        /// Exclusive owning-session heartbeat deadline.
        session_valid_until: Timestamp,
    },
    /// A declared trigger dispatched controlled-stop fallback.
    FallbackDispatched {
        /// Trigger selected by deterministic supervisor priority.
        trigger: FallbackTrigger,
        /// Device acknowledgement for the fallback stop.
        acknowledgement: DeviceDispatchAck,
    },
    /// A previously dispatched fallback remains inside its recovery cadence.
    FallbackRecovery {
        /// Inclusive latest on-time instant for observation or verification.
        next_tick_deadline: Timestamp,
    },
}

/// Deterministic local supervisor state for one motion execution.
///
/// The supervisor owns cadence state but no thread, clock, device, or async
/// runtime. A local actuator-owning loop must call [`Self::tick`]. Trigger
/// priority is emergency stop, session watchdog, then cadence overrun.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionSupervisor {
    cadence: MotionSupervisorCadence,
    last_tick_at: Timestamp,
    last_emergency_stop: Option<EmergencyStopLatch>,
    next_tick_deadline: Timestamp,
}

impl MotionSupervisor {
    /// Arms a supervisor from a known local tick time.
    ///
    /// # Errors
    ///
    /// Returns [`MotionSupervisorError::Time`] when the first cadence deadline
    /// overflows the timestamp representation.
    pub fn new(
        started_at: Timestamp,
        cadence: MotionSupervisorCadence,
    ) -> Result<Self, MotionSupervisorError> {
        let next_tick_deadline = started_at
            .checked_add(cadence.interval())
            .map_err(MotionSupervisorError::Time)?;
        Ok(Self {
            cadence,
            last_tick_at: started_at,
            last_emergency_stop: None,
            next_tick_deadline,
        })
    }

    /// Returns the most recent cadence-accepted or fallback-dispatch tick time.
    #[must_use]
    pub const fn last_tick_at(self) -> Timestamp {
        self.last_tick_at
    }

    /// Returns the inclusive latest on-time tick instant.
    #[must_use]
    pub const fn next_tick_deadline(self) -> Timestamp {
        self.next_tick_deadline
    }

    /// Evaluates local safety inputs and advances or fails the bounded cadence.
    ///
    /// Ticking exactly at `next_tick_deadline` is on time. A later normal tick
    /// records a supervisor-stage deadline miss and dispatches controlled stop.
    /// Once fallback is active, on-time ticks advance its observation and
    /// verification recovery; a late recovery tick terminates without a second
    /// fallback dispatch.
    ///
    /// # Errors
    ///
    /// Returns [`MotionSupervisorError`] for backwards or mixed-clock ticks,
    /// deadline overflow, invalid orchestration phase/timing, or recording/HAL
    /// infrastructure failure.
    pub fn tick<D: MotionDevice>(
        &mut self,
        orchestrator: &mut MotionExecutionOrchestrator,
        tick: MotionSupervisorTick,
        snapshot: &StateSnapshot<PlanarPose>,
        device: &mut D,
    ) -> Result<MotionStepOutcome<MotionSupervisorStatus>, MotionSupervisorError> {
        self.tick_timed(orchestrator, tick, snapshot, device, &mut CycleClock::Fixed)
    }

    pub(super) fn tick_timed<D: MotionDevice>(
        &mut self,
        orchestrator: &mut MotionExecutionOrchestrator,
        tick: MotionSupervisorTick,
        snapshot: &StateSnapshot<PlanarPose>,
        device: &mut D,
        clock: &mut CycleClock<'_>,
    ) -> Result<MotionStepOutcome<MotionSupervisorStatus>, MotionSupervisorError> {
        tick.checked_at()
            .checked_duration_since(self.last_tick_at)
            .map_err(MotionSupervisorError::Time)?;
        let next_tick_deadline = tick
            .checked_at()
            .checked_add(self.cadence.interval())
            .map_err(MotionSupervisorError::Time)?;

        if orchestrator.fallback_active() {
            if let Some(latch) = tick.emergency_stop() {
                if self.last_emergency_stop != Some(latch) {
                    orchestrator.record_emergency_stop_latch(latch, tick.checked_at())?;
                    self.last_emergency_stop = Some(latch);
                }
            }
            if tick.checked_at().as_nanos() > self.next_tick_deadline.as_nanos() {
                let receipt = orchestrator.terminate_fallback_recovery_deadline(
                    self.next_tick_deadline,
                    tick.checked_at(),
                )?;
                return Ok(MotionStepOutcome::Terminated(receipt));
            }
            self.advance_cadence(tick.checked_at(), next_tick_deadline);
            return Ok(MotionStepOutcome::Advanced(
                MotionSupervisorStatus::FallbackRecovery { next_tick_deadline },
            ));
        }

        if let Some(latch) = tick.emergency_stop() {
            let outcome = orchestrator.trigger_emergency_stop_timed(
                latch,
                tick.fallback_action_id(),
                snapshot,
                tick.fallback_timing(),
                device,
                clock,
            )?;
            self.last_emergency_stop = Some(latch);
            return Ok(self.finish_fallback(
                outcome,
                FallbackTrigger::EmergencyStop,
                tick.checked_at(),
                next_tick_deadline,
            ));
        }

        let watchdog = orchestrator.check_watchdog_timed(
            tick.watchdog_checked_at(),
            tick.checked_at(),
            tick.fallback_action_id(),
            snapshot,
            tick.fallback_timing(),
            device,
            clock,
        )?;
        let session_valid_until = match watchdog {
            MotionStepOutcome::Advanced(WatchdogStatus::Healthy { valid_until }) => valid_until,
            MotionStepOutcome::Advanced(WatchdogStatus::FallbackDispatched(acknowledgement)) => {
                self.advance_cadence(tick.checked_at(), next_tick_deadline);
                return Ok(MotionStepOutcome::Advanced(
                    MotionSupervisorStatus::FallbackDispatched {
                        trigger: FallbackTrigger::WatchdogExpired,
                        acknowledgement,
                    },
                ));
            }
            MotionStepOutcome::Terminated(receipt) => {
                return Ok(MotionStepOutcome::Terminated(receipt));
            }
        };

        if tick.checked_at().as_nanos() > self.next_tick_deadline.as_nanos() {
            let outcome = orchestrator.trigger_deadline_fallback_timed(
                super::MotionDeadlineTrigger::new(
                    ExecutionStage::Supervisor,
                    self.next_tick_deadline,
                    tick.checked_at(),
                ),
                tick.fallback_action_id(),
                snapshot,
                tick.fallback_timing(),
                device,
                clock,
            )?;
            return Ok(self.finish_fallback(
                outcome,
                FallbackTrigger::DeadlineExceeded,
                tick.checked_at(),
                next_tick_deadline,
            ));
        }

        self.advance_cadence(tick.checked_at(), next_tick_deadline);
        Ok(MotionStepOutcome::Advanced(
            MotionSupervisorStatus::Healthy {
                next_tick_deadline,
                session_valid_until,
            },
        ))
    }

    fn finish_fallback(
        &mut self,
        outcome: MotionStepOutcome<DeviceDispatchAck>,
        trigger: FallbackTrigger,
        checked_at: Timestamp,
        next_tick_deadline: Timestamp,
    ) -> MotionStepOutcome<MotionSupervisorStatus> {
        match outcome {
            MotionStepOutcome::Advanced(acknowledgement) => {
                self.advance_cadence(checked_at, next_tick_deadline);
                MotionStepOutcome::Advanced(MotionSupervisorStatus::FallbackDispatched {
                    trigger,
                    acknowledgement,
                })
            }
            MotionStepOutcome::Terminated(receipt) => MotionStepOutcome::Terminated(receipt),
        }
    }

    const fn advance_cadence(&mut self, checked_at: Timestamp, next_tick_deadline: Timestamp) {
        self.last_tick_at = checked_at;
        self.next_tick_deadline = next_tick_deadline;
    }

    /// Restores cadence after a healthy tick whose required operation failed.
    ///
    /// A newly mirrored emergency-stop latch is deliberately retained: cadence
    /// is transactional with the phase operation, while trusted latch evidence
    /// remains monotonic.
    pub(super) const fn restore_cadence_from(&mut self, checkpoint: Self) {
        self.last_tick_at = checkpoint.last_tick_at;
        self.next_tick_deadline = checkpoint.next_tick_deadline;
    }
}

/// Failure to advance deterministic supervisor state or orchestration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionSupervisorError {
    /// Tick time moved backwards, crossed clocks, or overflowed its next deadline.
    Time(TimeError),
    /// Trusted motion orchestration rejected the trigger or failed infrastructure.
    Orchestration(MotionExecutionError),
}

impl fmt::Display for MotionSupervisorError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Time(error) => write!(formatter, "motion supervisor time failed: {error}"),
            Self::Orchestration(error) => write!(formatter, "motion supervisor failed: {error}"),
        }
    }
}

impl Error for MotionSupervisorError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Time(error) => Some(error),
            Self::Orchestration(error) => Some(error),
        }
    }
}

impl From<MotionExecutionError> for MotionSupervisorError {
    fn from(error: MotionExecutionError) -> Self {
        Self::Orchestration(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_core::ClockDomain;

    #[test]
    fn test_cadence_rejects_zero_interval() {
        assert_eq!(
            MotionSupervisorCadence::new(Duration::ZERO),
            Err(MotionSupervisorCadenceError::Zero)
        );
    }

    #[test]
    fn test_supervisor_arming_reports_timestamp_overflow() {
        let cadence = MotionSupervisorCadence::new(Duration::from_nanos(1))
            .expect("one nanosecond is a valid cadence");
        let result = MotionSupervisor::new(
            Timestamp::from_nanos(
                ClockDomain::monotonic(1).expect("clock identity is non-zero"),
                u64::MAX,
            ),
            cadence,
        );

        assert_eq!(
            result,
            Err(MotionSupervisorError::Time(TimeError::Overflow))
        );
    }
}
