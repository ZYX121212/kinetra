use std::{error::Error, fmt};

use kinetra_core::{
    ActionId, CancellationReason, DeviceDispatchAck, DeviceId, FallbackTrigger, InferenceId,
    ModelDescriptor, ModelInferenceOutcome, MotionDevice, MotionModelInput, MotionModelReceipt,
    PlanarPose, SessionId, StateSnapshot, StateViewLineage, TimeError, Timestamp,
    VerificationConclusion,
};

use super::{
    CycleClock, MotionCancellationRequest, MotionCancellationStatus, MotionCycleTiming,
    MotionExecutionError, MotionExecutionOrchestrator, MotionExecutionPhase,
    MotionObservationProgress, MotionPolicyDeadline, MotionStepOutcome, MotionSupervisor,
    MotionSupervisorError, MotionSupervisorStatus, MotionSupervisorTick, MotionVerificationTiming,
};

/// One required phase operation after a healthy local supervisor tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MotionControlOperation {
    /// Cancel the execution, dispatching or adopting a controlled stop when needed.
    Cancel {
        /// Stable reason retained in the terminal receipt and replay evidence.
        reason: CancellationReason,
        /// Time at which the local runtime accepted the cancellation request.
        occurred_at: Timestamp,
    },
    /// Enter bounded fallback because local evidence retention is degraded.
    RecordingDegraded {
        /// Time at which the normal-progress watermark was crossed.
        detected_at: Timestamp,
    },
    /// Run policy, command safety, permit authorization, and HAL dispatch.
    Dispatch {
        /// Stable identity for the ordinary policy-produced action.
        action_id: ActionId,
        /// Exclusive policy deadline that preserves the fallback window.
        policy_deadline: MotionPolicyDeadline,
        /// Ordered policy-to-HAL timestamps for this control operation.
        timing: MotionCycleTiming,
    },
    /// Acquire and record physical state for the pending dispatch.
    Observe {
        /// Time at which the local runtime records the acquired observation.
        recorded_at: Timestamp,
    },
    /// Verify the pending stopped observation and form its receipt.
    Verify {
        /// Ordered verification and receipt timestamps.
        timing: MotionVerificationTiming,
    },
}

impl MotionControlOperation {
    /// Returns the stable category used for phase validation and diagnostics.
    #[must_use]
    pub const fn kind(self) -> MotionControlOperationKind {
        match self {
            Self::Cancel { .. } => MotionControlOperationKind::Cancel,
            Self::RecordingDegraded { .. } => MotionControlOperationKind::RecordingDegraded,
            Self::Dispatch { .. } => MotionControlOperationKind::Dispatch,
            Self::Observe { .. } => MotionControlOperationKind::Observe,
            Self::Verify { .. } => MotionControlOperationKind::Verify,
        }
    }

    const fn starts_at(self) -> Timestamp {
        match self {
            Self::Cancel { occurred_at, .. } => occurred_at,
            Self::RecordingDegraded { detected_at } => detected_at,
            Self::Dispatch { timing, .. } => timing.policy_produced_at(),
            Self::Observe { recorded_at } => recorded_at,
            Self::Verify { timing } => timing.verified_at(),
        }
    }

    const fn completes_at(self) -> Timestamp {
        match self {
            Self::Cancel { occurred_at, .. } => occurred_at,
            Self::RecordingDegraded { detected_at } => detected_at,
            Self::Dispatch { timing, .. } => timing.dispatched_at(),
            Self::Observe { recorded_at } => recorded_at,
            Self::Verify { timing } => timing.receipt_recorded_at(),
        }
    }
}

/// Stable category of one control-loop phase operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MotionControlOperationKind {
    /// Execution cancellation with motion-safe stop semantics.
    Cancel,
    /// Evidence-pressure fallback.
    RecordingDegraded,
    /// Policy-to-device dispatch.
    Dispatch,
    /// Physical observation acquisition.
    Observe,
    /// Outcome verification and receipt formation.
    Verify,
}

/// Complete caller-supplied input for one synchronous control-loop cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionControlCycle {
    operation: MotionControlOperation,
    supervisor_tick: MotionSupervisorTick,
}

impl MotionControlCycle {
    /// Couples the mandatory supervisor tick with the current phase operation.
    #[must_use]
    pub const fn new(
        supervisor_tick: MotionSupervisorTick,
        operation: MotionControlOperation,
    ) -> Self {
        Self {
            operation,
            supervisor_tick,
        }
    }

    /// Returns the safety-supervisor input evaluated before normal work.
    #[must_use]
    pub const fn supervisor_tick(self) -> MotionSupervisorTick {
        self.supervisor_tick
    }

    /// Returns the operation that must match the runtime-owned phase.
    #[must_use]
    pub const fn operation(self) -> MotionControlOperation {
        self.operation
    }
}

/// Phase-specific progress made after a healthy supervisor tick.
#[derive(Debug, Clone, PartialEq)]
pub enum MotionControlProgress {
    /// Cancellation either dispatched, adopted, or deferred to a stronger stop.
    Cancellation(MotionCancellationStatus),
    /// An ordinary action or an orchestration-selected fallback reached the HAL.
    ActionDispatched(DeviceDispatchAck),
    /// Physical state was acquired and the orchestrator selected the next phase.
    ObservationRecorded(MotionObservationProgress),
    /// A stopped outcome was verified and its receipt is retained by the orchestrator.
    ExecutionVerified {
        /// Stable verified or coherently mismatched conclusion.
        conclusion: VerificationConclusion,
    },
}

/// Non-terminal result of one synchronous actuator-owning cycle.
#[derive(Debug, Clone, PartialEq)]
pub enum MotionControlCycleStatus {
    /// Supervisor inputs were healthy, then the required phase operation advanced.
    SupervisorHealthy {
        /// Inclusive latest on-time instant for the next control-loop tick.
        next_tick_deadline: Timestamp,
        /// Exclusive owning-session heartbeat deadline.
        session_valid_until: Timestamp,
        /// Phase-specific execution progress completed by this cycle.
        progress: MotionControlProgress,
    },
    /// A supervisor trigger preempted the requested phase operation.
    SupervisorFallbackDispatched {
        /// Trigger selected by emergency-stop/watchdog/cadence priority.
        trigger: FallbackTrigger,
        /// Device acknowledgement for the controlled-stop action.
        acknowledgement: DeviceDispatchAck,
    },
    /// A previously dispatched fallback advanced observation or verification.
    FallbackRecovery {
        /// Inclusive latest on-time instant for the next recovery tick.
        next_tick_deadline: Timestamp,
        /// Recovery progress completed by this cycle.
        progress: MotionControlProgress,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SupervisorCycleMode {
    Normal {
        next_tick_deadline: Timestamp,
        session_valid_until: Timestamp,
    },
    FallbackRecovery {
        next_tick_deadline: Timestamp,
    },
}

#[derive(Clone, Copy)]
enum ModelCycleSelection<'a> {
    Receipt {
        descriptor: &'a ModelDescriptor,
        receipt: &'a MotionModelReceipt,
    },
    CancelPending {
        descriptor: &'a ModelDescriptor,
    },
}

/// Synchronous local control loop that exclusively owns one motion HAL handle.
///
/// Construction consumes the device, orchestrator, and supervisor so ordinary
/// callers cannot dispatch around this loop while it exists. The loop owns no
/// thread, clock source, async runtime, network client, or sleep mechanism. Its
/// platform owner supplies timestamped cycles from a bounded local scheduler.
#[derive(Debug)]
pub struct MotionControlLoop<D> {
    device: D,
    last_local_event_at: Option<Timestamp>,
    orchestrator: MotionExecutionOrchestrator,
    supervisor: MotionSupervisor,
}

impl<D> MotionControlLoop<D>
where
    D: MotionDevice,
{
    /// Takes exclusive ownership of an admitted execution and its motion HAL.
    ///
    /// # Errors
    ///
    /// Returns [`MotionControlLoopError::InactivePhase`] when `orchestrator`
    /// has no admitted execution that can be supervised locally, or
    /// [`MotionControlLoopError::Timing`] when supervisor cadence and execution
    /// evidence use different clock domains.
    pub fn new(
        orchestrator: MotionExecutionOrchestrator,
        supervisor: MotionSupervisor,
        device: D,
    ) -> Result<Self, MotionControlLoopError> {
        require_controllable_phase(orchestrator.phase())?;
        let last_local_event_at = orchestrator.latest_recorded_at();
        if let Some(latest_evidence_at) = last_local_event_at {
            check_control_clock_domain(
                supervisor.last_tick_at(),
                latest_evidence_at,
                MotionControlTimingRelation::SupervisorMatchesExecutionClock,
            )?;
        }
        Ok(Self {
            device,
            last_local_event_at,
            orchestrator,
            supervisor,
        })
    }

    /// Returns the runtime-owned execution phase.
    #[must_use]
    pub const fn phase(&self) -> MotionExecutionPhase {
        self.orchestrator.phase()
    }

    /// Returns the stable identity of the exclusively owned device.
    #[must_use]
    pub fn device_id(&self) -> DeviceId {
        self.device.id()
    }

    /// Borrows the orchestrator for read-only phase, event, and receipt access.
    #[must_use]
    pub const fn orchestrator(&self) -> &MotionExecutionOrchestrator {
        &self.orchestrator
    }

    /// Borrows deterministic supervisor state without exposing mutation.
    #[must_use]
    pub const fn supervisor(&self) -> &MotionSupervisor {
        &self.supervisor
    }

    /// Returns the latest local event or completed operation time known here.
    #[must_use]
    pub const fn last_local_event_at(&self) -> Option<Timestamp> {
        self.last_local_event_at
    }

    /// Records a local owning-session heartbeat without exposing the orchestrator.
    ///
    /// This method performs no remote wait; platform code must deliver an
    /// already-received heartbeat to the actuator-owning thread.
    ///
    /// # Errors
    ///
    /// Returns [`MotionControlLoopError`] for regressed local time, an expired or
    /// mismatched lease, an inactive phase, or evidence-recording failure.
    pub fn heartbeat(
        &mut self,
        session_id: SessionId,
        received_at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<(), MotionControlLoopError> {
        self.heartbeat_observed(session_id, received_at, valid_until, received_at)
    }

    /// Applies a source-clock heartbeat at an execution-clock instant.
    ///
    /// The source receipt/deadline timestamps remain unchanged; only
    /// `applied_at` participates in execution-event ordering.
    ///
    /// # Errors
    ///
    /// Returns [`MotionControlLoopError`] for regressed execution time, an
    /// expired or mismatched source lease, an inactive phase, or
    /// evidence-recording failure.
    pub fn heartbeat_observed(
        &mut self,
        session_id: SessionId,
        received_at: Timestamp,
        valid_until: Timestamp,
        applied_at: Timestamp,
    ) -> Result<(), MotionControlLoopError> {
        if let Some(previous) = self.last_local_event_at {
            check_control_time(
                applied_at,
                previous,
                MotionControlTimingRelation::HeartbeatAfterPreviousLocalEvent,
            )?;
        }
        self.orchestrator
            .heartbeat_observed(session_id, received_at, valid_until, applied_at)?;
        self.last_local_event_at = Some(applied_at);
        Ok(())
    }

    /// Executes one mandatory supervisor tick and one phase-matched operation.
    ///
    /// Supervisor triggers preempt operation phase and timing validation. When
    /// no new trigger terminates or dispatches fallback, cancellation may preempt
    /// any controllable phase. Otherwise, `Active` requires `Dispatch`,
    /// `AwaitingObservation` requires `Observe`, and `AwaitingVerification`
    /// requires `Verify`; there is deliberately no idle operation.
    ///
    /// # Errors
    ///
    /// Returns [`MotionControlLoopError`] for inactive or mismatched phases,
    /// incoherent local time, supervisor failure, or orchestration
    /// infrastructure/caller-contract failure. Expected physical-domain
    /// failures remain typed terminal receipts in the returned outcome.
    pub fn cycle(
        &mut self,
        cycle: MotionControlCycle,
        snapshot: &StateSnapshot<PlanarPose>,
    ) -> Result<MotionStepOutcome<MotionControlCycleStatus>, MotionControlLoopError> {
        self.cycle_inner(&cycle, snapshot, None, None, &mut CycleClock::Fixed)
    }

    /// Supervises, acquires device state, then records it at an actual clock sample.
    ///
    /// `now` must be bounded, nonblocking and monotonic in the execution clock
    /// domain. Supervisor emergency/watchdog/cadence triggers retain priority
    /// and can preempt acquisition without calling this clock or the observer.
    /// Fallback stage times come from the tick; its dispatch time is a lower
    /// bound for the adapter's dispatch-boundary clock sample.
    ///
    /// If a prior read awaits clock recovery, this cycle finalizes the cached
    /// success/failure without reading again. Original device observation time
    /// is never replaced. Completion advances the local time fence, but not the
    /// supervisor tick time; an overlong read is detected at the next tick.
    /// No blocking device is made safe merely by using this method.
    ///
    /// # Errors
    /// Returns ordinary loop errors and observed-acquisition clock/recording
    /// errors. A failed cycle does not feed cadence. Clock errors retain the
    /// acquired read; recorder failure instead halts execution under its existing
    /// loss contract and is not recoverable through another acquisition.
    pub fn cycle_with_observed_observation(
        &mut self,
        tick: MotionSupervisorTick,
        snapshot: &StateSnapshot<PlanarPose>,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<MotionStepOutcome<MotionControlCycleStatus>, MotionControlLoopError> {
        let cycle = MotionControlCycle::new(
            tick,
            MotionControlOperation::Observe {
                recorded_at: tick.checked_at(),
            },
        );
        self.cycle_inner(
            &cycle,
            snapshot,
            None,
            Some(&mut now),
            &mut CycleClock::Fixed,
        )
    }

    /// Records one bounded request without exposing this loop's actuator owner.
    ///
    /// The returned value may be submitted to an external model worker. This
    /// method calls no backend and does not feed supervisor cadence. The owner
    /// must still execute its next supervised cycle; it may select an available
    /// result or use [`Self::cycle_without_model_result`] instead of waiting.
    /// An optional state-view lineage is validated against the exact snapshot.
    ///
    /// # Errors
    /// Rejects non-active phases, pending requests, incoherent provenance, stale
    /// or regressed time, mismatched fallback and recording failures.
    pub fn request_model_inference(
        &mut self,
        inference_id: InferenceId,
        descriptor: &ModelDescriptor,
        snapshot: &StateSnapshot<PlanarPose>,
        requested_at: Timestamp,
        deadline: Timestamp,
        lineage: Option<StateViewLineage<1>>,
    ) -> Result<MotionModelInput, MotionControlLoopError> {
        if let Some(previous) = self.last_local_event_at {
            check_control_time(
                requested_at,
                previous,
                MotionControlTimingRelation::ModelRequestAfterPreviousLocalEvent,
            )?;
        }
        let result = self.orchestrator.request_model_inference_inner(
            inference_id,
            descriptor,
            snapshot,
            requested_at,
            deadline,
            lineage,
        );
        self.sync_latest_local_event();
        result.map_err(Into::into)
    }

    /// Consumes an already available receipt through the supervised dispatch path.
    ///
    /// No backend, queue, thread, allocation or wait is introduced here. The
    /// mandatory supervisor tick takes priority over model selection, and the
    /// existing command safety, permit and HAL rules still check model output.
    /// Cancellation and recording-degraded operations ignore the supplied result.
    ///
    /// # Errors
    /// Returns the ordinary loop errors or a typed error when a model receipt
    /// accompanies an observation/verification operation. Unusable receipts
    /// select the declared rule fallback through the existing orchestrator.
    pub fn cycle_with_model_result(
        &mut self,
        cycle: MotionControlCycle,
        descriptor: &ModelDescriptor,
        receipt: &MotionModelReceipt,
        snapshot: &StateSnapshot<PlanarPose>,
    ) -> Result<MotionStepOutcome<MotionControlCycleStatus>, MotionControlLoopError> {
        self.cycle_inner(
            &cycle,
            snapshot,
            Some(ModelCycleSelection::Receipt {
                descriptor,
                receipt,
            }),
            None,
            &mut CycleClock::Fixed,
        )
    }

    /// Abandons selection of the pending request and dispatches its rule fallback.
    ///
    /// Use when no result is available at this control-side decision. This is
    /// an explicit local cancellation, not an invented backend failure/deadline
    /// miss. It prohibits later selection of this pending result; it does not
    /// claim that native work has stopped, send backend cancellation or wait.
    /// The request owner must separately retire any outstanding worker result.
    /// Supervision, cancellation and recording-failure priorities are unchanged.
    ///
    /// # Errors
    /// Returns ordinary loop/dispatch errors, including no pending request.
    pub fn cycle_without_model_result(
        &mut self,
        cycle: MotionControlCycle,
        descriptor: &ModelDescriptor,
        snapshot: &StateSnapshot<PlanarPose>,
    ) -> Result<MotionStepOutcome<MotionControlCycleStatus>, MotionControlLoopError> {
        self.cycle_inner(
            &cycle,
            snapshot,
            Some(ModelCycleSelection::CancelPending { descriptor }),
            None,
            &mut CycleClock::Fixed,
        )
    }

    /// Supervises and dispatches a rule action with observed stage-entry times.
    ///
    /// `now` follows [`MotionExecutionOrchestrator::dispatch_observed`]. The
    /// supplied tick remains the cadence anchor; longer stage work never feeds
    /// the watchdog or extends cadence. Supervisor-triggered stops also sample
    /// their safety and permit times, preserving emergency/watchdog/cadence
    /// priority. Only the fallback start lower bound is used from the tick's
    /// fixed schedule; later fallback times are sampled, not predicted.
    ///
    /// # Errors
    /// Returns ordinary control errors. Execution and watchdog must share a
    /// clock domain. Clock faults can produce terminal receipts without a
    /// dispatch; this API does not assert a verified physical stop on failure.
    pub fn cycle_with_observed_dispatch(
        &mut self,
        tick: MotionSupervisorTick,
        action_id: ActionId,
        deadline: MotionPolicyDeadline,
        snapshot: &StateSnapshot<PlanarPose>,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<MotionStepOutcome<MotionControlCycleStatus>, MotionControlLoopError> {
        self.observed_dispatch_cycle(tick, action_id, deadline, snapshot, None, &mut now)
    }

    /// Supervises and selects a completed model receipt with observed stage times.
    ///
    /// Shares the priority and clock contract of [`Self::cycle_with_observed_dispatch`].
    /// The receipt is already available; no inference or backend wait occurs.
    ///
    /// # Errors
    /// Returns ordinary model-selection, clock and control-loop errors.
    #[allow(clippy::too_many_arguments)]
    pub fn cycle_with_observed_model_result(
        &mut self,
        tick: MotionSupervisorTick,
        action_id: ActionId,
        deadline: MotionPolicyDeadline,
        descriptor: &ModelDescriptor,
        receipt: &MotionModelReceipt,
        snapshot: &StateSnapshot<PlanarPose>,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<MotionStepOutcome<MotionControlCycleStatus>, MotionControlLoopError> {
        self.observed_dispatch_cycle(
            tick,
            action_id,
            deadline,
            snapshot,
            Some(ModelCycleSelection::Receipt {
                descriptor,
                receipt,
            }),
            &mut now,
        )
    }

    /// Abandons pending model selection locally and evaluates an observed rule.
    ///
    /// Abandonment is accepted at the supplied tick. Later policy/safety/use
    /// times are sampled separately. This does not cancel native work; the
    /// external single-flight owner must retire its late response separately.
    /// Supervisor priority is the same as [`Self::cycle_with_observed_dispatch`].
    ///
    /// # Errors
    /// Returns ordinary pending-model, clock and control-loop errors.
    #[allow(clippy::too_many_arguments)]
    pub fn cycle_observed_without_model_result(
        &mut self,
        tick: MotionSupervisorTick,
        action_id: ActionId,
        deadline: MotionPolicyDeadline,
        descriptor: &ModelDescriptor,
        snapshot: &StateSnapshot<PlanarPose>,
        mut now: impl FnMut() -> Timestamp,
    ) -> Result<MotionStepOutcome<MotionControlCycleStatus>, MotionControlLoopError> {
        self.observed_dispatch_cycle(
            tick,
            action_id,
            deadline,
            snapshot,
            Some(ModelCycleSelection::CancelPending { descriptor }),
            &mut now,
        )
    }

    fn observed_dispatch_cycle(
        &mut self,
        tick: MotionSupervisorTick,
        action_id: ActionId,
        deadline: MotionPolicyDeadline,
        snapshot: &StateSnapshot<PlanarPose>,
        model: Option<ModelCycleSelection<'_>>,
        now: &mut dyn FnMut() -> Timestamp,
    ) -> Result<MotionStepOutcome<MotionControlCycleStatus>, MotionControlLoopError> {
        let at = tick.checked_at();
        let timing = MotionCycleTiming::new(at, at, at, at).map_err(MotionExecutionError::from)?;
        let cycle = MotionControlCycle::new(
            tick,
            MotionControlOperation::Dispatch {
                action_id,
                policy_deadline: deadline,
                timing,
            },
        );
        self.cycle_inner(
            &cycle,
            snapshot,
            model,
            None,
            &mut CycleClock::Observed(now),
        )
    }

    fn cycle_inner(
        &mut self,
        cycle: &MotionControlCycle,
        snapshot: &StateSnapshot<PlanarPose>,
        model: Option<ModelCycleSelection<'_>>,
        observation_clock: Option<&mut dyn FnMut() -> Timestamp>,
        clock: &mut CycleClock<'_>,
    ) -> Result<MotionStepOutcome<MotionControlCycleStatus>, MotionControlLoopError> {
        require_controllable_phase(self.orchestrator.phase())?;
        let tick = cycle.supervisor_tick();
        if clock.is_observed()
            && (self.orchestrator.active()?.lease.heartbeat_at().domain()
                != tick.checked_at().domain()
                || tick.watchdog_checked_at().domain() != tick.checked_at().domain())
        {
            return Err(MotionExecutionError::ExternalWatchdogCheckRequired.into());
        }
        if let Some(previous) = self.last_local_event_at {
            check_control_time(
                tick.checked_at(),
                previous,
                MotionControlTimingRelation::TickAfterPreviousLocalEvent,
            )?;
        }

        let operation = cycle.operation();
        let operation_validation =
            validate_operation(self.orchestrator.phase(), operation, tick.checked_at())
                .and_then(|()| validate_model_operation(model, operation));
        let supervisor_checkpoint = self.supervisor;

        let supervisor_outcome = match self.supervisor.tick_timed(
            &mut self.orchestrator,
            tick,
            snapshot,
            &mut self.device,
            clock,
        ) {
            Ok(outcome) => outcome,
            Err(error) => {
                self.sync_latest_local_event();
                return Err(error.into());
            }
        };
        let supervisor_mode = match supervisor_outcome {
            MotionStepOutcome::Advanced(MotionSupervisorStatus::Healthy {
                next_tick_deadline,
                session_valid_until,
            }) => SupervisorCycleMode::Normal {
                next_tick_deadline,
                session_valid_until,
            },
            MotionStepOutcome::Advanced(MotionSupervisorStatus::FallbackDispatched {
                trigger,
                acknowledgement,
            }) => {
                self.last_local_event_at = Some(acknowledgement.acknowledged_at());
                return Ok(MotionStepOutcome::Advanced(
                    MotionControlCycleStatus::SupervisorFallbackDispatched {
                        trigger,
                        acknowledgement,
                    },
                ));
            }
            MotionStepOutcome::Advanced(MotionSupervisorStatus::FallbackRecovery {
                next_tick_deadline,
            }) => SupervisorCycleMode::FallbackRecovery { next_tick_deadline },
            MotionStepOutcome::Terminated(receipt) => {
                self.last_local_event_at = Some(receipt.recorded_at());
                return Ok(MotionStepOutcome::Terminated(receipt));
            }
        };

        if let Err(error) = operation_validation {
            self.supervisor.restore_cadence_from(supervisor_checkpoint);
            self.sync_latest_local_event();
            return Err(error);
        }
        let operation_outcome =
            match self.run_operation(operation, tick, snapshot, model, observation_clock, clock) {
                Ok(outcome) => outcome,
                Err(error) => {
                    self.supervisor.restore_cadence_from(supervisor_checkpoint);
                    self.sync_latest_local_event();
                    return Err(error.into());
                }
            };
        self.last_local_event_at = Some(operation_outcome_time(&operation_outcome, operation));
        self.sync_latest_local_event();
        Ok(match operation_outcome {
            MotionStepOutcome::Advanced(progress) => {
                MotionStepOutcome::Advanced(match supervisor_mode {
                    SupervisorCycleMode::Normal {
                        next_tick_deadline,
                        session_valid_until,
                    } => MotionControlCycleStatus::SupervisorHealthy {
                        next_tick_deadline,
                        session_valid_until,
                        progress,
                    },
                    SupervisorCycleMode::FallbackRecovery { next_tick_deadline } => {
                        MotionControlCycleStatus::FallbackRecovery {
                            next_tick_deadline,
                            progress,
                        }
                    }
                })
            }
            MotionStepOutcome::Terminated(receipt) => MotionStepOutcome::Terminated(receipt),
        })
    }

    /// Ends loop ownership and returns the trusted components to platform code.
    ///
    /// After this transfer the caller again owns the actuator handle and must
    /// preserve the single-writer and trusted-dispatch invariants.
    #[must_use]
    pub fn into_parts(self) -> (MotionExecutionOrchestrator, MotionSupervisor, D) {
        (self.orchestrator, self.supervisor, self.device)
    }

    fn sync_latest_local_event(&mut self) {
        for latest in [
            self.orchestrator.latest_recorded_at(),
            self.orchestrator.pending_observation_started_at(),
        ]
        .into_iter()
        .flatten()
        {
            if self
                .last_local_event_at
                .is_none_or(|previous| latest.checked_duration_since(previous).is_ok())
            {
                self.last_local_event_at = Some(latest);
            }
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one phase dispatcher keeps supervisor/model/observed-read priority explicit"
    )]
    fn run_operation(
        &mut self,
        operation: MotionControlOperation,
        supervisor_tick: MotionSupervisorTick,
        snapshot: &StateSnapshot<PlanarPose>,
        model: Option<ModelCycleSelection<'_>>,
        observation_clock: Option<&mut dyn FnMut() -> Timestamp>,
        clock: &mut CycleClock<'_>,
    ) -> Result<MotionStepOutcome<MotionControlProgress>, MotionExecutionError> {
        match operation {
            MotionControlOperation::Cancel {
                reason,
                occurred_at,
            } => Ok(map_progress(
                self.orchestrator.cancel(
                    MotionCancellationRequest::new(
                        reason,
                        occurred_at,
                        supervisor_tick.fallback_action_id(),
                        supervisor_tick.fallback_timing(),
                    ),
                    snapshot,
                    &mut self.device,
                )?,
                MotionControlProgress::Cancellation,
            )),
            MotionControlOperation::RecordingDegraded { detected_at } => self
                .orchestrator
                .trigger_recording_degraded(
                    detected_at,
                    supervisor_tick.fallback_action_id(),
                    snapshot,
                    supervisor_tick.fallback_timing(),
                    &mut self.device,
                )
                .map(|outcome| map_progress(outcome, MotionControlProgress::ActionDispatched)),
            MotionControlOperation::Dispatch {
                action_id,
                policy_deadline,
                timing,
            } => {
                let outcome = match model {
                    Some(ModelCycleSelection::Receipt {
                        descriptor,
                        receipt,
                    }) => self.orchestrator.dispatch_model_timed(
                        descriptor,
                        receipt,
                        action_id,
                        supervisor_tick.fallback_action_id(),
                        snapshot,
                        policy_deadline,
                        timing,
                        &mut self.device,
                        clock,
                    ),
                    Some(ModelCycleSelection::CancelPending { descriptor }) => {
                        let input = self
                            .orchestrator
                            .pending_model_input
                            .ok_or(MotionExecutionError::NoModelInferencePending)?;
                        let receipt = MotionModelReceipt::new(
                            input,
                            ModelInferenceOutcome::Cancelled {
                                cancelled_at: timing.policy_produced_at(),
                            },
                        );
                        self.orchestrator.dispatch_model_timed(
                            descriptor,
                            &receipt,
                            action_id,
                            supervisor_tick.fallback_action_id(),
                            snapshot,
                            policy_deadline,
                            timing,
                            &mut self.device,
                            clock,
                        )
                    }
                    None => self.orchestrator.dispatch_timed(
                        action_id,
                        supervisor_tick.fallback_action_id(),
                        snapshot,
                        policy_deadline,
                        timing,
                        &mut self.device,
                        clock,
                    ),
                }?;
                Ok(map_progress(
                    outcome,
                    MotionControlProgress::ActionDispatched,
                ))
            }
            MotionControlOperation::Observe { recorded_at } => {
                let outcome = self.run_observation(
                    recorded_at,
                    supervisor_tick.checked_at(),
                    observation_clock,
                )?;
                Ok(map_progress(
                    outcome,
                    MotionControlProgress::ObservationRecorded,
                ))
            }
            MotionControlOperation::Verify { timing } => {
                Ok(map_progress(self.orchestrator.verify(timing)?, |receipt| {
                    MotionControlProgress::ExecutionVerified {
                        conclusion: receipt.conclusion(),
                    }
                }))
            }
        }
    }

    fn run_observation(
        &mut self,
        recorded_at: Timestamp,
        boundary: Timestamp,
        clock: Option<&mut dyn FnMut() -> Timestamp>,
    ) -> Result<MotionStepOutcome<MotionObservationProgress>, MotionExecutionError> {
        match clock {
            Some(now) if self.orchestrator.pending_observation_started_at().is_some() => self
                .orchestrator
                .finish_observation_observed_after(boundary, now),
            Some(now) => self
                .orchestrator
                .observe_observed_after(&self.device, boundary, now),
            None => self.orchestrator.observe(&self.device, recorded_at),
        }
    }
}

fn map_progress<T>(
    outcome: MotionStepOutcome<T>,
    map: impl FnOnce(T) -> MotionControlProgress,
) -> MotionStepOutcome<MotionControlProgress> {
    match outcome {
        MotionStepOutcome::Advanced(value) => MotionStepOutcome::Advanced(map(value)),
        MotionStepOutcome::Terminated(receipt) => MotionStepOutcome::Terminated(receipt),
    }
}

fn validate_model_operation(
    model: Option<ModelCycleSelection<'_>>,
    operation: MotionControlOperation,
) -> Result<(), MotionControlLoopError> {
    if model.is_some()
        && matches!(
            operation,
            MotionControlOperation::Observe { .. } | MotionControlOperation::Verify { .. }
        )
    {
        Err(MotionControlLoopError::ModelResultOperationMismatch(
            operation.kind(),
        ))
    } else {
        Ok(())
    }
}

fn operation_outcome_time(
    outcome: &MotionStepOutcome<MotionControlProgress>,
    operation: MotionControlOperation,
) -> Timestamp {
    match outcome {
        MotionStepOutcome::Advanced(MotionControlProgress::ActionDispatched(acknowledgement)) => {
            acknowledgement.acknowledged_at()
        }
        MotionStepOutcome::Advanced(MotionControlProgress::Cancellation(
            MotionCancellationStatus::FallbackDispatched(acknowledgement),
        )) => acknowledgement.acknowledged_at(),
        MotionStepOutcome::Advanced(
            MotionControlProgress::Cancellation(
                MotionCancellationStatus::ExistingStopAdopted { .. }
                | MotionCancellationStatus::AlreadyStopping,
            )
            | MotionControlProgress::ExecutionVerified { .. }
            | MotionControlProgress::ObservationRecorded(_),
        ) => operation.completes_at(),
        MotionStepOutcome::Terminated(receipt) => receipt.recorded_at(),
    }
}

fn require_controllable_phase(phase: MotionExecutionPhase) -> Result<(), MotionControlLoopError> {
    if matches!(
        phase,
        MotionExecutionPhase::Active
            | MotionExecutionPhase::AwaitingObservation
            | MotionExecutionPhase::AwaitingVerification
    ) {
        Ok(())
    } else {
        Err(MotionControlLoopError::InactivePhase(phase))
    }
}

fn require_operation(
    phase: MotionExecutionPhase,
    operation: MotionControlOperationKind,
) -> Result<(), MotionControlLoopError> {
    if matches!(
        operation,
        MotionControlOperationKind::Cancel | MotionControlOperationKind::RecordingDegraded
    ) {
        return require_controllable_phase(phase);
    }
    let expected = match phase {
        MotionExecutionPhase::Active => MotionControlOperationKind::Dispatch,
        MotionExecutionPhase::AwaitingObservation => MotionControlOperationKind::Observe,
        MotionExecutionPhase::AwaitingVerification => MotionControlOperationKind::Verify,
        _ => return Err(MotionControlLoopError::InactivePhase(phase)),
    };
    if operation == expected {
        Ok(())
    } else {
        Err(MotionControlLoopError::OperationPhaseMismatch {
            phase,
            expected,
            actual: operation,
        })
    }
}

fn validate_operation(
    phase: MotionExecutionPhase,
    operation: MotionControlOperation,
    tick_at: Timestamp,
) -> Result<(), MotionControlLoopError> {
    require_operation(phase, operation.kind())?;
    check_control_time(
        operation.starts_at(),
        tick_at,
        MotionControlTimingRelation::OperationAfterTick,
    )?;
    Ok(())
}

fn check_control_time(
    later: Timestamp,
    earlier: Timestamp,
    relation: MotionControlTimingRelation,
) -> Result<(), MotionControlTimingError> {
    later
        .checked_duration_since(earlier)
        .map(|_| ())
        .map_err(|error| MotionControlTimingError { error, relation })
}

fn check_control_clock_domain(
    timestamp: Timestamp,
    reference: Timestamp,
    relation: MotionControlTimingRelation,
) -> Result<(), MotionControlTimingError> {
    if timestamp.domain() == reference.domain() {
        Ok(())
    } else {
        Err(MotionControlTimingError {
            error: TimeError::ClockDomainMismatch {
                start: reference.domain(),
                end: timestamp.domain(),
            },
            relation,
        })
    }
}

/// Causal relation enforced between control-loop timestamps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MotionControlTimingRelation {
    /// A captured model request cannot predate a completed local control event.
    ModelRequestAfterPreviousLocalEvent,
    /// Supervisor cadence and execution evidence must use the same clock.
    SupervisorMatchesExecutionClock,
    /// A cycle tick cannot predate the previous completed local event.
    TickAfterPreviousLocalEvent,
    /// A phase operation cannot begin before its mandatory supervisor tick.
    OperationAfterTick,
    /// A heartbeat cannot predate the previous completed local event.
    HeartbeatAfterPreviousLocalEvent,
}

/// Invalid causal time relation at the actuator-owning loop boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionControlTimingError {
    error: TimeError,
    relation: MotionControlTimingRelation,
}

impl MotionControlTimingError {
    /// Returns the failed loop-level causal relation.
    #[must_use]
    pub const fn relation(self) -> MotionControlTimingRelation {
        self.relation
    }

    /// Returns the underlying clock-domain, order, or overflow failure.
    #[must_use]
    pub const fn time_error(self) -> TimeError {
        self.error
    }
}

impl fmt::Display for MotionControlTimingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "cannot prove control-loop timing relation {:?}: {}",
            self.relation, self.error
        )
    }
}

impl Error for MotionControlTimingError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.error)
    }
}

/// Construction, timing, phase, or infrastructure failure in the local loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionControlLoopError {
    /// Model result handling cannot accompany observation or verification work.
    ModelResultOperationMismatch(MotionControlOperationKind),
    /// The orchestrator has no execution that can be controlled locally.
    InactivePhase(MotionExecutionPhase),
    /// The requested operation did not match the runtime-owned phase.
    OperationPhaseMismatch {
        /// Current runtime-owned execution phase.
        phase: MotionExecutionPhase,
        /// Required operation for that phase.
        expected: MotionControlOperationKind,
        /// Operation supplied by platform code.
        actual: MotionControlOperationKind,
    },
    /// Loop-level timestamps were causally incoherent.
    Timing(MotionControlTimingError),
    /// Mandatory supervisor evaluation failed.
    Supervisor(MotionSupervisorError),
    /// Phase orchestration failed after a healthy supervisor tick.
    Orchestration(MotionExecutionError),
}

impl fmt::Display for MotionControlLoopError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ModelResultOperationMismatch(kind) => {
                write!(formatter, "model result cannot accompany {kind:?}")
            }
            Self::InactivePhase(phase) => {
                write!(formatter, "motion control loop cannot own phase {phase:?}")
            }
            Self::OperationPhaseMismatch {
                phase,
                expected,
                actual,
            } => write!(
                formatter,
                "motion phase {phase:?} requires {expected:?}, not {actual:?}"
            ),
            Self::Timing(error) => error.fmt(formatter),
            Self::Supervisor(error) => write!(formatter, "control-loop supervisor failed: {error}"),
            Self::Orchestration(error) => {
                write!(formatter, "control-loop orchestration failed: {error}")
            }
        }
    }
}

impl Error for MotionControlLoopError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Timing(error) => Some(error),
            Self::Supervisor(error) => Some(error),
            Self::Orchestration(error) => Some(error),
            Self::InactivePhase(_)
            | Self::OperationPhaseMismatch { .. }
            | Self::ModelResultOperationMismatch(_) => None,
        }
    }
}

impl From<MotionControlTimingError> for MotionControlLoopError {
    fn from(error: MotionControlTimingError) -> Self {
        Self::Timing(error)
    }
}

impl From<MotionSupervisorError> for MotionControlLoopError {
    fn from(error: MotionSupervisorError) -> Self {
        Self::Supervisor(error)
    }
}

impl From<MotionExecutionError> for MotionControlLoopError {
    fn from(error: MotionExecutionError) -> Self {
        Self::Orchestration(error)
    }
}
