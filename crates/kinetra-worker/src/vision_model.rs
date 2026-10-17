//! Model-thread-only deployment ownership and original raw-output retention.
//! Input preparation and recording share only the bounded reader on this thread;
//! neither the backend nor its managed lifecycle escapes to a control owner.
use super::{BootstrapError, STARTUP_TIMEOUT};
use kinetra_core::{
    BoundModelStateInput, BoundModelStateOutput, BulkDataTransportReference, ClockId,
    CorrelationId, EpisodeId, ExecutionId, InferenceId, ModelBackendFailure,
    ModelBackendFailureCode, ModelDeploymentFailureReason, ModelDeploymentOutcome, ModelDescriptor,
    ModelHealth, ModelInferenceBackend, ModelResourceLeaseSet, ModelResourceRequirement,
    ModelStateInferenceBackend, ModelValidationEvidence, MotionAction, MotionModelInput,
    ResourceCapacity, ResourceDescriptor, ResourceGeneration, ResourceId, ResourceKind,
    ResourceOwnerId, ResourceShareMode, RuntimeGenerationId, Timestamp,
};
use kinetra_onnx::{
    OnnxVisionBackend, OnnxVisionPayload, OnnxVisionProbabilities, OnnxVisionReader,
};
use kinetra_platform::process::{
    DeploymentRecordingStatus, DeploymentRecordingTask, LaneCapacity, spawn_deployment_recorder,
};
use kinetra_runtime::{ModelDeploymentManager, ModelDeploymentManagerError, ResourceRegistry};
use std::{
    cell::{Cell, RefCell, RefMut},
    fs::File,
    path::Path,
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

const RECORDING_TIMEOUT: Duration = Duration::from_secs(2);
type RawResult = Option<(
    Timestamp,
    Result<OnnxVisionProbabilities, ModelBackendFailure>,
)>;
type Output = BoundModelStateOutput<OnnxVisionPayload, OnnxVisionProbabilities, 2>;

struct Reader<R>(Rc<RefCell<R>>);
impl<R: OnnxVisionReader> OnnxVisionReader for Reader<R> {
    fn read_into(
        &mut self,
        reference: BulkDataTransportReference,
        destination: &mut [u8],
    ) -> Result<usize, ModelBackendFailure> {
        self.0
            .try_borrow_mut()
            .map_err(|_| ModelBackendFailure::new(ModelBackendFailureCode::InvalidOutput))?
            .read_into(reference, destination)
    }
}
struct Backend<R> {
    native: OnnxVisionBackend<Reader<R>>,
    raw: Rc<Cell<RawResult>>,
    origin: Instant,
    clock: ClockId,
}
impl<R> ModelInferenceBackend for Backend<R> {
    fn load(&mut self, descriptor: ModelDescriptor) -> Result<(), ModelBackendFailure> {
        self.native.load(descriptor)
    }
    fn validate(
        &mut self,
        descriptor: ModelDescriptor,
        at: Timestamp,
        until: Timestamp,
    ) -> Result<ModelValidationEvidence, ModelBackendFailure> {
        self.native.validate(descriptor, at, until)
    }
    fn infer(&mut self, input: &MotionModelInput) -> Result<MotionAction, ModelBackendFailure> {
        self.native.infer(input)
    }
    fn cancel(&mut self, id: InferenceId) -> Result<(), ModelBackendFailure> {
        self.native.cancel(id)
    }
    fn unload(&mut self) -> Result<(), ModelBackendFailure> {
        self.native.unload()
    }
    fn health(&self) -> ModelHealth {
        self.native.health()
    }
}
impl<R: OnnxVisionReader> ModelStateInferenceBackend<OnnxVisionPayload, 2> for Backend<R> {
    type Output = OnnxVisionProbabilities;
    fn infer_state(
        &mut self,
        input: &BoundModelStateInput<OnnxVisionPayload, 2>,
    ) -> Result<Self::Output, ModelBackendFailure> {
        let started = crate::app::control_timestamp(self.origin, self.clock);
        let result = self.native.infer_at(input, started);
        let completed = crate::app::control_timestamp(self.origin, self.clock);
        // One fixed raw slot survives the managed runner's late-output refusal.
        // It is evidence only: the checked output still gates publication.
        self.raw.set(Some((completed, result.clone())));
        result
    }
}

pub(super) struct Inference {
    pub(super) raw: RawResult,
    pub(super) checked: Result<Output, ModelDeploymentManagerError>,
}

pub(super) struct VisionModel<R> {
    manager: ModelDeploymentManager<Backend<R>, 1, 4>,
    registry: ResourceRegistry<1>,
    reader: Rc<RefCell<R>>,
    raw: Rc<Cell<RawResult>>,
    recording: Option<DeploymentRecordingTask>,
    origin: Instant,
    clock: ClockId,
}
impl<R: OnnxVisionReader> VisionModel<R> {
    pub(super) fn start(
        config: kinetra_onnx::OnnxVisionConfig,
        reader: R,
        model: &ModelDescriptor,
        generation: RuntimeGenerationId,
        recording_directory: Option<&Path>,
        origin: Instant,
        clock: ClockId,
    ) -> Result<Self, BootstrapError> {
        let now = || crate::app::control_timestamp(origin, clock);
        let until = now()
            .checked_add(STARTUP_TIMEOUT)
            .map_err(BootstrapError::contract)?;
        let reader = Rc::new(RefCell::new(reader));
        let raw = Rc::new(Cell::new(None));
        let native = OnnxVisionBackend::new(config, Reader(Rc::clone(&reader)), now(), until)
            .map_err(BootstrapError::Native)?;
        let resource = ModelResourceRequirement::new(
            ResourceId::from_u128(0xfb10),
            ResourceGeneration::new(1).expect("fixed generation"),
            ResourceCapacity::new(1).expect("one coordinator"),
        );
        let mut registry = ResourceRegistry::<1>::new().map_err(BootstrapError::contract)?;
        registry
            .register(ResourceDescriptor::new(
                resource.resource_id(),
                ResourceOwnerId::from_u128(0xfb11),
                ResourceKind::Compute,
                resource.units(),
                resource.generation(),
                ResourceShareMode::Exclusive,
            ))
            .map_err(BootstrapError::contract)?;
        let (manager, recording) = if let Some(directory) = recording_directory {
            let file = File::create_new(directory.join("deployment.stream"))
                .map_err(BootstrapError::Io)?;
            // Persist the newly created name before relying on synced receipts.
            File::open(directory)
                .and_then(|parent| parent.sync_all())
                .map_err(BootstrapError::Io)?;
            let (sink, task) = spawn_deployment_recorder::<4>(
                file,
                LaneCapacity::new(4).map_err(BootstrapError::contract)?,
                EpisodeId::from_u128(0xfb12),
                generation,
                model.model_id(),
                resource,
            )
            .map_err(BootstrapError::contract)?;
            (
                ModelDeploymentManager::new_recorded(model.model_id(), resource, Box::new(sink))
                    .map_err(BootstrapError::contract)?,
                Some(task),
            )
        } else {
            (
                ModelDeploymentManager::new(model.model_id(), resource)
                    .map_err(BootstrapError::contract)?,
                None,
            )
        };
        let mut owner = Self {
            manager,
            registry,
            reader,
            raw,
            recording,
            origin,
            clock,
        };
        let loaded = owner
            .manager
            .load_initial_observed(
                &mut owner.registry,
                correlation(0xfb13),
                ExecutionId::from_u128(0xfb14),
                1,
                *model,
                Backend {
                    native,
                    raw: Rc::clone(&owner.raw),
                    origin,
                    clock,
                },
                until,
                until,
                now,
            )
            .map_err(BootstrapError::contract)
            .and_then(|receipt| require_commit(receipt.outcome()))
            .and_then(|()| owner.await_load_record());
        if let Err(primary) = loaded {
            return match owner.finish() {
                Ok(()) => Err(primary),
                Err(cleanup) => Err(BootstrapError::Cleanup {
                    primary: Box::new(primary),
                    cleanup: Box::new(cleanup),
                }),
            };
        }
        Ok(owner)
    }
    fn await_load_record(&self) -> Result<(), BootstrapError> {
        if let Some(recording) = &self.recording {
            let until = Instant::now() + RECORDING_TIMEOUT;
            while recording.persisted_receipts() < 1 {
                if recording.status() == DeploymentRecordingStatus::Failed {
                    return Err(BootstrapError::FileEvidence);
                }
                if Instant::now() >= until {
                    return Err(BootstrapError::FileTimeout);
                }
                thread::sleep(Duration::from_millis(1));
            }
        }
        if !self.manager.active_runner().is_some_and(|runner| {
            runner.is_ready_at(crate::app::control_timestamp(self.origin, self.clock))
        }) {
            return Err(BootstrapError::Deadline);
        }
        Ok(())
    }
    pub(super) fn reader_mut(&self) -> Result<RefMut<'_, R>, BootstrapError> {
        self.reader
            .try_borrow_mut()
            .map_err(|_| BootstrapError::FileEvidence)
    }
    pub(super) fn infer(
        &mut self,
        input: BoundModelStateInput<OnnxVisionPayload, 2>,
        leases: &ModelResourceLeaseSet,
    ) -> Inference {
        self.raw.set(None);
        let origin = self.origin;
        let clock = self.clock;
        let checked = self.manager.run_state_observed(input, leases, || {
            crate::app::control_timestamp(origin, clock)
        });
        Inference {
            raw: self.raw.take(),
            checked,
        }
    }
    pub(super) fn finish(mut self) -> Result<(), BootstrapError> {
        let origin = self.origin;
        let clock = self.clock;
        let now = || crate::app::control_timestamp(origin, clock);
        let until = now()
            .checked_add(STARTUP_TIMEOUT)
            .map_err(BootstrapError::contract)?;
        if self.manager.active_descriptor().is_some() {
            let receipt = self
                .manager
                .unload_active_observed(
                    &mut self.registry,
                    correlation(0xfb15),
                    ExecutionId::from_u128(0xfb16),
                    1,
                    until,
                    now,
                )
                .map_err(BootstrapError::contract)?;
            require_commit(receipt.outcome())?;
        }
        if self.manager.pending_candidate_descriptor().is_some() {
            let receipt = self
                .manager
                .retry_candidate_cleanup_observed(
                    &mut self.registry,
                    correlation(0xfb17),
                    ExecutionId::from_u128(0xfb18),
                    1,
                    until,
                    now,
                )
                .map_err(BootstrapError::contract)?;
            require_commit(receipt.outcome())?;
        }
        if let Some(recording) = &mut self.recording {
            self.manager
                .finish_recording()
                .map_err(BootstrapError::contract)?;
            let until = Instant::now() + RECORDING_TIMEOUT;
            while recording
                .try_join()
                .map_err(BootstrapError::contract)?
                .is_none()
            {
                if Instant::now() >= until {
                    return Err(BootstrapError::FileTimeout);
                }
                thread::sleep(Duration::from_millis(1));
            }
        }
        // All native owners and their shared reader storage die before the
        // caller releases its original retained CPU/memory reservation.
        drop(self);
        Ok(())
    }
}
fn correlation(value: u128) -> CorrelationId {
    CorrelationId::new(value).expect("fixed nonzero lifecycle cause")
}
fn require_commit(outcome: ModelDeploymentOutcome) -> Result<(), BootstrapError> {
    match outcome {
        ModelDeploymentOutcome::Committed => Ok(()),
        ModelDeploymentOutcome::Rejected(
            ModelDeploymentFailureReason::CandidateBackend(code)
            | ModelDeploymentFailureReason::UnloadBackend(code),
        ) => Err(BootstrapError::Native(ModelBackendFailure::new(code))),
        ModelDeploymentOutcome::Rejected(reason) => Err(BootstrapError::DeploymentRejected(reason)),
    }
}
