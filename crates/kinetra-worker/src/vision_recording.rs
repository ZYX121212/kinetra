//! Finite model-thread retention, including failed and unpublished requests.
//!
//! Optional explicit storage retains immutable stages before responding.
//! Neither a synced candidate nor queue delivery grants World/actuator authority.
use super::{VisionSession, task::VisionRequest};
use kinetra_core::{
    BoundModelStateOutput, BulkDataDigest, ModelBackendFailure, ModelResourceEligibilityError,
    TimeError, Timestamp, VisualProjectionEvidence,
};
use kinetra_onnx::{
    OnnxVisionDecodeError, OnnxVisionProbabilities, OnnxVisionReader, OnnxVisionRecording,
    OnnxVisionRecordingError,
};
use std::sync::atomic::{AtomicBool, Ordering};

// Three work slots plus one reserved capacity-failure metadata record.
const WORK_RECORDS: usize = 3;
const TOTAL_RECORDS: usize = WORK_RECORDS + 1;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VisionRunFailure {
    Capacity,
    Persistence,
    Cancelled,
    Profile,
    Request,
    DuplicateInference,
    Time(TimeError),
    Deadline,
    Resource(ModelResourceEligibilityError),
    Residency,
    Retention,
    Backend(ModelBackendFailure),
    Decode(OnnxVisionDecodeError),
    Managed(kinetra_runtime::ModelDeploymentManagerError),
}
/// Model-thread deadline location; diagnostic only, never execution evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum VisionDeadlineStage {
    Admission,
    AfterRetention,
    ManagedCompletion,
    NativeLatency,
    AfterDecode,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct VisionDeadlineEvidence {
    pub(super) stage: VisionDeadlineStage,
    pub(super) checked_at: Timestamp,
}
/// Storage stage observed before queue delivery; no publication authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum VisionPersistence {
    MemoryOnly,
    Confirmed,
    Failed,
}
/// A paired response reports retention, never durable World publication.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct VisionResponse {
    pub(super) original: kinetra_core::ModelStateTransportInput,
    pub(super) leases: kinetra_core::ModelResourceLeaseSet,
    pub(super) captured_at: Option<Timestamp>,
    pub(super) native_completed_at: Option<Timestamp>,
    pub(super) persistence: VisionPersistence,
    pub(super) observed_at: Timestamp,
    pub(super) outcome: Result<VisualProjectionEvidence, VisionRunFailure>,
    pub(super) output_digest: Option<BulkDataDigest>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum VisionHandoff {
    Pending,
    Queued,
    ClientLost,
    Failed,
}
/// Owned only by the model thread and then by the non-control cleanup caller.
#[derive(Debug)]
pub(super) struct VisionRecord {
    pub(super) attempted_at: Timestamp,
    pub(super) directory: Option<std::path::PathBuf>,
    pub(super) persistence_error: Option<super::BootstrapError>,
    pub(super) request: VisionRequest,
    pub(super) handoff: VisionHandoff,
    pub(super) raw: Option<OnnxVisionRecording>,
    pub(super) probabilities: Option<OnnxVisionProbabilities>,
    pub(super) native_completed_at: Option<Timestamp>,
    pub(super) native_error: Option<ModelBackendFailure>,
    pub(super) retention_error: Option<OnnxVisionRecordingError>,
    pub(super) deadline_evidence: Option<VisionDeadlineEvidence>,
    pub(super) native_started_at: Option<Timestamp>,
    pub(super) native_returned_at: Option<Timestamp>,
    pub(super) response: VisionResponse,
}
#[derive(Debug)]
pub(super) struct VisionJournal {
    records: Vec<VisionRecord>,
}
impl VisionJournal {
    pub(super) fn new() -> Self {
        Self {
            records: Vec::with_capacity(TOTAL_RECORDS),
        }
    }
    pub(super) fn records(&self) -> &[VisionRecord] {
        &self.records
    }
    pub(super) fn persistence_failed(&self) -> bool {
        self.records
            .last()
            .is_some_and(|r| r.persistence_error.is_some())
    }
    pub(super) fn exhausted(&self) -> bool {
        self.records.len() >= TOTAL_RECORDS
    }

    pub(super) fn mark_handoff(
        &mut self,
        status: VisionHandoff,
    ) -> Result<(), super::BootstrapError> {
        let record = self
            .records
            .last_mut()
            .filter(|r| r.handoff == VisionHandoff::Pending)
            .ok_or(super::BootstrapError::RecordingState)?;
        if let Some(directory) = &record.directory {
            let value = match status {
                VisionHandoff::Queued => b"queued".as_slice(),
                VisionHandoff::ClientLost => b"client-lost".as_slice(),
                VisionHandoff::Failed => b"failed".as_slice(),
                VisionHandoff::Pending => return Err(super::BootstrapError::RecordingState),
            };
            if let Err(error) = VisionStore::write(directory, "handoff", value) {
                if record.persistence_error.is_none() {
                    record.persistence_error = Some(error);
                }
            }
        }
        record.handoff = status;
        Ok(())
    }

    pub(super) fn run<R: OnnxVisionReader>(
        &mut self,
        owner: &mut VisionSession<R>,
        request: &VisionRequest,
        cancelled: &AtomicBool,
    ) -> Result<VisionResponse, super::BootstrapError> {
        if self.exhausted() {
            return Err(super::BootstrapError::RecordingCapacity);
        }
        let mut record = VisionRecord {
            attempted_at: owner.now(),
            directory: None,
            persistence_error: None,
            request: *request,
            handoff: VisionHandoff::Pending,
            raw: None,
            probabilities: None,
            native_completed_at: None,
            native_error: None,
            retention_error: None,
            deadline_evidence: None,
            native_started_at: None,
            native_returned_at: None,
            response: VisionResponse {
                original: request
                    .metadata()
                    .map_err(super::BootstrapError::contract)?,
                leases: request.leases(),
                captured_at: None,
                native_completed_at: None,
                persistence: VisionPersistence::MemoryOnly,
                observed_at: owner.now(),
                outcome: Err(VisionRunFailure::Request),
                output_digest: None,
            },
        };
        let initial = if let Some(store) = &owner.recording {
            store
                .begin(
                    self.records.len(),
                    request.attempt(&owner.trust, record.attempted_at)?,
                )
                .map(|directory| record.directory = Some(directory))
        } else {
            Ok(())
        };
        record.response.outcome = if let Err(error) = initial {
            record.persistence_error = Some(error);
            Err(VisionRunFailure::Persistence)
        } else if self.records.len() >= WORK_RECORDS {
            Err(VisionRunFailure::Capacity)
        } else if self
            .records
            .iter()
            .any(|r| r.request.envelope_id() == request.envelope_id())
        {
            Err(VisionRunFailure::DuplicateInference)
        } else {
            record.infer(owner, cancelled)
        };
        record.response.observed_at = owner.now();
        // Cancellation after inference/decoding remains explicit; never return a
        // candidate just because a native call raced the local cancellation latch.
        if cancelled.load(Ordering::Acquire) && record.response.outcome.is_ok() {
            record.response.outcome = Err(VisionRunFailure::Cancelled);
        }
        if record.persistence_error.is_none() {
            if let Some(directory) = &record.directory {
                if let Err(error) = record.persist_result(&owner.trust, directory) {
                    record.persistence_error = Some(error);
                }
            }
        }
        record.response.persistence = if record.persistence_error.is_some() {
            record.response.outcome = Err(VisionRunFailure::Persistence);
            VisionPersistence::Failed
        } else if record.directory.is_some() {
            VisionPersistence::Confirmed
        } else {
            VisionPersistence::MemoryOnly
        };
        // Disk completion does not renew the request or any sensor/calibration TTL.
        record
            .response
            .check_delivery(request, owner.now(), cancelled.load(Ordering::Acquire));
        if record.response.persistence == VisionPersistence::Confirmed
            && record.response.outcome.is_ok()
        {
            if let Err(reason) = record.response.bind_world_result(
                request,
                &owner.trust.visual,
                record.response.observed_at,
                cancelled.load(Ordering::Acquire),
            ) {
                record.response.outcome = Err(reason);
            }
        }
        if record.response.outcome.is_ok() && owner.residency.authorize(owner.now()).is_err() {
            record.response.outcome = Err(VisionRunFailure::Residency);
        }
        let response = record.response;
        // The serving loop exits on the reserved failure record. No ring overwrite.
        self.records.push(record);
        Ok(response)
    }
}
impl VisionRecord {
    fn admitted_input<R>(
        &mut self,
        owner: &VisionSession<R>,
    ) -> Result<
        kinetra_core::BoundModelStateInput<kinetra_onnx::OnnxVisionPayload, 2>,
        VisionRunFailure,
    > {
        let bound = self
            .request
            .bound()
            .map_err(|_| VisionRunFailure::Request)?;
        if bound.input().inference_id().as_u128() == 0
            || bound.input().execution_id().as_u128() == 0
        {
            return Err(VisionRunFailure::Request);
        }
        if bound.input().model_id() != owner.model.model_id()
            || bound.input().model_revision() != owner.model.revision()
            || bound.payload().roles() != owner.roles
            || bound.payload().calibration() != owner.calibration
        {
            return Err(VisionRunFailure::Profile);
        }
        bound
            .input()
            .requested_at()
            .checked_duration_since(owner.ready_at)
            .map_err(VisionRunFailure::Time)?;
        let started = owner.now();
        started
            .checked_duration_since(bound.input().requested_at())
            .map_err(VisionRunFailure::Time)?;
        if started.domain() != bound.input().deadline().domain() {
            return Err(VisionRunFailure::Time(TimeError::ClockDomainMismatch {
                start: started.domain(),
                end: bound.input().deadline().domain(),
            }));
        }
        if started.as_nanos() >= bound.input().deadline().as_nanos() {
            return Err(self.deadline_failure(VisionDeadlineStage::Admission, started));
        }
        owner
            .model
            .requirements()
            .validate_resource_leases(
                bound.input().execution_id(),
                bound.input().requested_at(),
                bound.input().deadline(),
                &self.request.leases(),
            )
            .map_err(VisionRunFailure::Resource)?;
        owner
            .residency
            .authorize(owner.now())
            .map_err(|_| VisionRunFailure::Residency)?;
        Ok(bound)
    }

    fn infer<R: OnnxVisionReader>(
        &mut self,
        owner: &mut VisionSession<R>,
        cancelled: &AtomicBool,
    ) -> Result<VisualProjectionEvidence, VisionRunFailure> {
        if cancelled.load(Ordering::Acquire) {
            return Err(VisionRunFailure::Cancelled);
        }
        let bound = self.admitted_input(owner)?;
        let captured_at = owner.now();
        match OnnxVisionRecording::capture(
            &bound,
            &mut *owner
                .native
                .reader_mut()
                .map_err(|_| VisionRunFailure::Retention)?,
            captured_at,
        ) {
            Ok(raw) => {
                self.response.captured_at = Some(raw.captured_at());
                self.raw = Some(raw);
            }
            Err(error) => {
                self.retention_error = Some(error);
                return Err(VisionRunFailure::Retention);
            }
        }
        self.retain_input(owner)?;
        if cancelled.load(Ordering::Acquire) {
            return Err(VisionRunFailure::Cancelled);
        }
        // Recheck after file sync; persistence work must never extend freshness.
        let retained_at = owner.now();
        if retained_at.as_nanos() >= bound.input().deadline().as_nanos() {
            return Err(self.deadline_failure(VisionDeadlineStage::AfterRetention, retained_at));
        }
        self.infer_native(owner, bound, cancelled)
    }

    fn infer_native<R: OnnxVisionReader>(
        &mut self,
        owner: &mut VisionSession<R>,
        bound: kinetra_core::BoundModelStateInput<kinetra_onnx::OnnxVisionPayload, 2>,
        cancelled: &AtomicBool,
    ) -> Result<VisualProjectionEvidence, VisionRunFailure> {
        let native_started = owner.now();
        self.native_started_at = Some(native_started);
        let inference = owner.native.infer(bound, &self.request.leases());
        let completed = owner.now();
        self.native_returned_at = Some(completed);
        if let Some((native_completed, result)) = inference.raw {
            self.native_completed_at = Some(native_completed);
            self.response.native_completed_at = Some(native_completed);
            match result {
                Ok(probabilities) => {
                    self.response.output_digest = Some(probabilities.digest());
                    self.probabilities = Some(probabilities);
                }
                Err(error) => {
                    self.native_error = Some(error);
                    return Err(VisionRunFailure::Backend(error));
                }
            }
        }
        let output = inference.checked.map_err(|error| match error {
            kinetra_runtime::ModelDeploymentManagerError::Inference(
                kinetra_runtime::HeterogeneousModelRunError::DeadlineMissed,
            ) => self.deadline_failure(VisionDeadlineStage::ManagedCompletion, completed),
            other => VisionRunFailure::Managed(other),
        })?;
        owner
            .residency
            .authorize(completed)
            .map_err(|_| VisionRunFailure::Residency)?;
        let elapsed = completed
            .checked_duration_since(native_started)
            .map_err(VisionRunFailure::Time)?;
        if elapsed > owner.model.latency().maximum_inference_duration() {
            return Err(self.deadline_failure(VisionDeadlineStage::NativeLatency, completed));
        }
        if cancelled.load(Ordering::Acquire) {
            return Err(VisionRunFailure::Cancelled);
        }
        let candidate = owner
            .decoder
            .decode(output, owner.now())
            .map_err(VisionRunFailure::Decode)?;
        let decoded_at = owner.now();
        if decoded_at.as_nanos() >= candidate.input().input().deadline().as_nanos() {
            return Err(self.deadline_failure(VisionDeadlineStage::AfterDecode, decoded_at));
        }
        Ok(*candidate.output())
    }
    fn deadline_failure(
        &mut self,
        stage: VisionDeadlineStage,
        checked_at: Timestamp,
    ) -> VisionRunFailure {
        self.deadline_evidence = Some(VisionDeadlineEvidence { stage, checked_at });
        VisionRunFailure::Deadline
    }
}

/// Explicitly owned finite attempt directory. All I/O runs on the model thread.
#[derive(Debug)]
pub(super) struct VisionStore(std::path::PathBuf);
impl VisionStore {
    pub(super) fn directory(&self) -> &std::path::Path {
        &self.0
    }

    pub(super) fn create(
        path: Option<&std::path::Path>,
    ) -> Result<Option<Self>, super::BootstrapError> {
        let Some(path) = path else {
            return Ok(None);
        };
        if !path.is_absolute() {
            return Err(super::BootstrapError::Configuration);
        }
        std::fs::create_dir(path).map_err(super::BootstrapError::Io)?;
        Self::sync(path)?;
        Self::sync(path.parent().ok_or(super::BootstrapError::Configuration)?)?;
        Ok(Some(Self(path.to_owned())))
    }
    fn sync(path: &std::path::Path) -> Result<(), super::BootstrapError> {
        std::fs::File::open(path)
            .and_then(|file| file.sync_all())
            .map_err(super::BootstrapError::Io)
    }
    fn write(
        directory: &std::path::Path,
        name: &str,
        bytes: &[u8],
    ) -> Result<(), super::BootstrapError> {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(directory.join(name))
            .map_err(super::BootstrapError::Io)?;
        file.write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(super::BootstrapError::Io)?;
        drop(file);
        Self::sync(directory)
    }
    fn archive(
        directory: &std::path::Path,
        name: &str,
        spec: kinetra_protocol::VisualAttemptSpec,
    ) -> Result<(), super::BootstrapError> {
        let bytes = kinetra_protocol::VisualAttemptArchive::new(spec)
            .and_then(|a| a.encode())
            .map_err(super::BootstrapError::contract)?;
        Self::write(directory, name, &bytes)
    }
    fn begin(
        &self,
        index: usize,
        spec: kinetra_protocol::VisualAttemptSpec,
    ) -> Result<std::path::PathBuf, super::BootstrapError> {
        if index >= TOTAL_RECORDS {
            return Err(super::BootstrapError::RecordingCapacity);
        }
        let directory = self.0.join(format!("attempt-{index}"));
        std::fs::create_dir(&directory).map_err(super::BootstrapError::Io)?;
        Self::sync(&self.0)?;
        Self::archive(&directory, "request.pb", spec)?;
        Ok(directory)
    }
}
impl VisionRecord {
    fn spec(
        &self,
        trust: &kinetra_protocol::VisualReplayTrustData,
    ) -> Result<kinetra_protocol::VisualAttemptSpec, super::BootstrapError> {
        let mut spec = self.request.attempt(trust, self.attempted_at)?;
        spec.captured_at = self.raw.as_ref().map(OnnxVisionRecording::captured_at);
        spec.native_completed_at = self.native_completed_at;
        spec.output_digest = self.response.output_digest;
        Ok(spec)
    }
    fn persist_input(
        &self,
        trust: &kinetra_protocol::VisualReplayTrustData,
        directory: &std::path::Path,
    ) -> Result<(), super::BootstrapError> {
        self.raw
            .as_ref()
            .ok_or(super::BootstrapError::RecordingState)?
            .write_files_in(directory)
            .map_err(super::BootstrapError::contract)?;
        VisionStore::sync(directory)?;
        VisionStore::archive(directory, "input.pb", self.spec(trust)?)
    }
    fn persist_result(
        &self,
        trust: &kinetra_protocol::VisualReplayTrustData,
        directory: &std::path::Path,
    ) -> Result<(), super::BootstrapError> {
        if let Some(output) = &self.probabilities {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(directory.join("output.f32le"))
                .map_err(super::BootstrapError::Io)?;
            output
                .write_to(&mut file)
                .map_err(super::BootstrapError::contract)?;
            file.sync_all().map_err(super::BootstrapError::Io)?;
            drop(file);
            VisionStore::sync(directory)?;
        }
        let mut spec = self.spec(trust)?;
        spec.outcome = match self.response.outcome {
            Ok(candidate) => kinetra_protocol::VisualAttemptOutcome::Candidate(Box::new(candidate)),
            Err(reason) => kinetra_protocol::VisualAttemptOutcome::Rejected(reason.into()),
        };
        if let Err(reason) = self.response.outcome {
            let detail = if let Some(error) = &self.retention_error {
                error.to_string()
            } else if let Some(error) = &self.native_error {
                error.to_string()
            } else if let Some(deadline) = self.deadline_evidence {
                format!(
                    "Deadline deadline-stage-v1 stage={:?} checked_at_nanos={} original_deadline_nanos={} native_started_at_nanos={:?} native_returned_at_nanos={:?} native_latency_limit_nanos={}",
                    deadline.stage,
                    deadline.checked_at.as_nanos(),
                    self.request
                        .metadata()
                        .map_err(super::BootstrapError::contract)?
                        .deadline()
                        .as_nanos(),
                    self.native_started_at.map(Timestamp::as_nanos),
                    self.native_returned_at.map(Timestamp::as_nanos),
                    trust
                        .visual
                        .model
                        .latency()
                        .maximum_inference_duration()
                        .as_nanos()
                )
            } else {
                format!("{reason:?}")
            };
            let mut end = detail.len().min(512);
            while !detail.is_char_boundary(end) {
                end -= 1;
            }
            spec.diagnostic.push_str(&detail[..end]);
        }
        VisionStore::archive(directory, "result.pb", spec)
    }
}
impl From<VisionRunFailure> for kinetra_protocol::VisualAttemptRejection {
    fn from(value: VisionRunFailure) -> Self {
        match value {
            VisionRunFailure::Capacity => Self::Capacity,
            VisionRunFailure::Persistence => Self::Persistence,
            VisionRunFailure::Cancelled => Self::Cancelled,
            VisionRunFailure::Profile => Self::Profile,
            VisionRunFailure::Request => Self::Request,
            VisionRunFailure::DuplicateInference => Self::DuplicateInference,
            VisionRunFailure::Time(_) => Self::Time,
            VisionRunFailure::Deadline => Self::Deadline,
            VisionRunFailure::Resource(_) | VisionRunFailure::Residency => Self::Resource,
            VisionRunFailure::Retention => Self::Retention,
            VisionRunFailure::Backend(_) | VisionRunFailure::Managed(_) => Self::Backend,
            VisionRunFailure::Decode(_) => Self::Decode,
        }
    }
}

impl VisionRecord {
    fn retain_input<R>(&mut self, owner: &VisionSession<R>) -> Result<(), VisionRunFailure> {
        if let Some(directory) = &self.directory {
            if let Err(error) = self.persist_input(&owner.trust, directory) {
                self.persistence_error = Some(error);
                return Err(VisionRunFailure::Persistence);
            }
        }
        Ok(())
    }
}

impl VisionResponse {
    pub(super) fn check_delivery(
        &mut self,
        request: &VisionRequest,
        at: Timestamp,
        cancelled: bool,
    ) {
        self.observed_at = at;
        let Ok(candidate) = self.outcome else {
            return;
        };
        if cancelled {
            self.outcome = Err(VisionRunFailure::Cancelled);
            return;
        }
        let fresh = request.bound().is_ok_and(|bound| {
            at.domain() == bound.input().deadline().domain()
                && at.as_nanos() < bound.input().deadline().as_nanos()
                && at
                    .checked_duration_since(bound.input().requested_at())
                    .is_ok()
                && kinetra_core::StateViewLineage::new(at, bound.input().state().lineage().fields())
                    .validate_at(at)
                    .is_ok()
                && bound
                    .payload()
                    .preparation()
                    .tensor()
                    .descriptor()
                    .is_fresh_at(at)
                    .is_ok_and(|fresh| fresh)
                && at.domain() == candidate.record().valid_until().domain()
                && at.as_nanos() < candidate.record().valid_until().as_nanos()
        });
        if !fresh {
            self.outcome = Err(VisionRunFailure::Deadline);
        }
    }
}

impl VisionResponse {
    /// Rebinds a durably retained response at the consumer's actual decision time.
    /// This creates no World publication, authority, device or physical receipt.
    pub(crate) fn bind_world_result(
        &self,
        request: &VisionRequest,
        profile: &kinetra_core::VisualPublicationProfile,
        at: Timestamp,
        cancelled: bool,
    ) -> Result<
        BoundModelStateOutput<kinetra_onnx::OnnxVisionPayload, VisualProjectionEvidence, 2>,
        VisionRunFailure,
    > {
        if self.persistence != VisionPersistence::Confirmed {
            return Err(VisionRunFailure::Persistence);
        }
        if self.original.inference_id().as_u128() == 0
            || self.original.execution_id().as_u128() == 0
            || request.metadata().map_err(|_| VisionRunFailure::Request)? != self.original
            || request.leases() != self.leases
        {
            return Err(VisionRunFailure::Request);
        }
        let mut checked = *self;
        checked.check_delivery(request, at, cancelled);
        let candidate = checked.outcome?;
        let bound = request.bound().map_err(|_| VisionRunFailure::Request)?;
        let captured = self.captured_at.ok_or(VisionRunFailure::Retention)?;
        let completed = self.native_completed_at.ok_or(VisionRunFailure::Request)?;
        if self.output_digest.is_none() {
            return Err(VisionRunFailure::Retention);
        }
        captured
            .checked_duration_since(bound.input().requested_at())
            .map_err(VisionRunFailure::Time)?;
        completed
            .checked_duration_since(captured)
            .map_err(VisionRunFailure::Time)?;
        candidate
            .processed_at()
            .checked_duration_since(completed)
            .map_err(VisionRunFailure::Time)?;
        self.observed_at
            .checked_duration_since(candidate.processed_at())
            .map_err(VisionRunFailure::Time)?;
        at.checked_duration_since(self.observed_at)
            .map_err(VisionRunFailure::Time)?;
        let roles = bound.payload().roles();
        if bound.input().model_id() != profile.model.model_id()
            || bound.input().model_revision() != profile.model.revision()
            || [roles.image_field(), roles.calibration_field()] != profile.fields
            || bound.payload().calibration() != profile.calibration
            || candidate.calibration() != profile.calibration
            || candidate.preparation() != bound.payload().preparation()
            || candidate.record().entity_id() != profile.entity
            || candidate.record().source() != profile.producer
            || candidate
                .preparation()
                .image()
                .reference()
                .descriptor()
                .source()
                != profile.camera_source
            || candidate.preparation().tensor().descriptor().source() != profile.preparer_source
        {
            return Err(VisionRunFailure::Profile);
        }
        profile
            .model
            .requirements()
            .validate_resource_leases(
                bound.input().execution_id(),
                bound.input().requested_at(),
                bound.input().deadline(),
                &self.leases,
            )
            .map_err(VisionRunFailure::Resource)?;
        BoundModelStateOutput::new(bound, candidate, completed)
            .map_err(|_| VisionRunFailure::Deadline)
    }
}
