//! Image/prepared-tensor provenance for the fixed calibrated visual task.
use std::{error::Error, fmt};

use kinetra_core::{
    BulkDataDigest, BulkDataTransportReference, LANDMARK_IMAGE_BYTES, LANDMARK_TENSOR_BYTES,
    ModelBackendFailure, ModelStatePayload, PlanarImageCalibration, StateFieldId,
    StateFieldLineage, StateSourceId, StateViewBinding, StateViewLineage, StateViewLineageError,
    TimeError, Timestamp, VisionPreparationEvidence,
};
use sha2::{Digest, Sha256};

/// Adapter-owned immutable image/tensor reader; it exposes no device handle.
///
/// Implementations validate configured namespace/generations and freshness at
/// actual read time. Offline retained readers instead preserve original replay
/// time and grant no present-time freshness. Reads run only on a model worker
/// or offline, never a control thread.
pub trait OnnxVisionReader {
    /// Reads the complete referenced image or prepared tensor into fixed storage.
    ///
    /// # Errors
    /// Returns a typed backend failure for unavailable or invalid references.
    fn read_into(
        &mut self,
        reference: BulkDataTransportReference,
        destination: &mut [u8],
    ) -> Result<usize, ModelBackendFailure>;
}

/// Trusted mapping of the two state roles and their configured producers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisionInputRoles {
    image_field: StateFieldId,
    calibration_field: StateFieldId,
    camera_source: StateSourceId,
    calibration_source: StateSourceId,
    preparer_source: StateSourceId,
}

impl VisionInputRoles {
    /// Creates distinct non-zero roles and non-zero expected producer identities.
    ///
    /// # Errors
    /// Returns [`OnnxVisionPayloadError::InvalidRoles`] for missing or aliased roles.
    pub fn new(
        image_field: StateFieldId,
        calibration_field: StateFieldId,
        camera_source: StateSourceId,
        calibration_source: StateSourceId,
        preparer_source: StateSourceId,
    ) -> Result<Self, OnnxVisionPayloadError> {
        if image_field.as_u128() == 0
            || calibration_field.as_u128() == 0
            || image_field == calibration_field
            || camera_source.as_u128() == 0
            || calibration_source.as_u128() == 0
            || preparer_source.as_u128() == 0
        {
            return Err(OnnxVisionPayloadError::InvalidRoles);
        }
        Ok(Self {
            image_field,
            calibration_field,
            camera_source,
            calibration_source,
            preparer_source,
        })
    }
    /// Returns the configured original-image field identity.
    #[must_use]
    pub const fn image_field(self) -> StateFieldId {
        self.image_field
    }
    /// Returns the configured independent-calibration field identity.
    #[must_use]
    pub const fn calibration_field(self) -> StateFieldId {
        self.calibration_field
    }
}

/// Fixed two-role model payload retaining original image and calibration evidence.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnnxVisionPayload {
    binding: StateViewBinding<2>,
    preparation: VisionPreparationEvidence,
    calibration: PlanarImageCalibration,
    roles: VisionInputRoles,
}

impl OnnxVisionPayload {
    /// Compares complete role lineage with trusted producers and camera geometry.
    ///
    /// # Errors
    /// Rejects substitutions in source/version/time/expiry, absent roles, geometry
    /// mismatch, stale prepared data, or preparation after the captured view.
    pub fn new(
        binding: StateViewBinding<2>,
        preparation: VisionPreparationEvidence,
        calibration: PlanarImageCalibration,
        roles: VisionInputRoles,
    ) -> Result<Self, OnnxVisionPayloadError> {
        let image = preparation.image().reference().descriptor();
        let tensor = preparation.tensor().descriptor();
        let spec = calibration.spec();
        if image.source() != roles.camera_source
            || tensor.source() != roles.preparer_source
            || spec.source != roles.calibration_source
        {
            return Err(OnnxVisionPayloadError::ProducerMismatch);
        }
        let fields = binding.lineage().fields();
        let expected_image = StateFieldLineage::new(
            roles.image_field,
            image.source(),
            image.state_version(),
            image.observed_at(),
            image.valid_until(),
        );
        let expected_calibration = StateFieldLineage::new(
            roles.calibration_field,
            spec.source,
            spec.version,
            spec.observed_at,
            spec.valid_until,
        );
        if !fields.contains(&expected_image) || !fields.contains(&expected_calibration) {
            return Err(OnnxVisionPayloadError::RoleLineageMismatch);
        }
        if image.frame_id() != Some(spec.camera_frame)
            || preparation.image().rectification() != spec.rectification
        {
            return Err(OnnxVisionPayloadError::GeometryMismatch);
        }
        let payload = Self {
            binding,
            preparation,
            calibration,
            roles,
        };
        payload.validate_at(binding.at())?;
        Ok(payload)
    }

    /// Returns immutable original/prepared reference evidence.
    #[must_use]
    pub const fn preparation(self) -> VisionPreparationEvidence {
        self.preparation
    }
    /// Returns the independent validated calibration snapshot.
    #[must_use]
    pub const fn calibration(self) -> PlanarImageCalibration {
        self.calibration
    }
    /// Returns the configured semantic field roles.
    #[must_use]
    pub const fn roles(self) -> VisionInputRoles {
        self.roles
    }

    pub(crate) fn validate_at(self, at: Timestamp) -> Result<(), OnnxVisionPayloadError> {
        at.checked_duration_since(self.binding.at())
            .map_err(OnnxVisionPayloadError::Time)?;
        at.checked_duration_since(self.preparation.prepared_at())
            .map_err(OnnxVisionPayloadError::Time)?;
        // Recheck immutable fields at read time without changing the captured
        // request binding or renewing any acquisition deadline.
        StateViewLineage::new(at, self.binding.lineage().fields())
            .validate_at(at)
            .map_err(OnnxVisionPayloadError::State)?;
        if !self
            .preparation
            .tensor()
            .descriptor()
            .is_fresh_at(at)
            .map_err(OnnxVisionPayloadError::Time)?
        {
            return Err(OnnxVisionPayloadError::TensorExpired);
        }
        Ok(())
    }

    /// Reads and verifies both digests and exact RGB8-to-NCHW preprocessing.
    ///
    /// Input buffers must be exactly 12288 and 49152 bytes. Tensor encoding is
    /// little-endian float32, normalized by division by 255.0, with no resize.
    /// Both references are read only after complete time and destination checks.
    /// Failure leaves scratch contents unusable; only `Ok` authorizes inference.
    /// This method performs bounded work but belongs on the model worker.
    /// # Errors
    /// Rejects stale data, wrong storage/reader length, digest mismatch, reader
    /// failure, or a prepared tensor inconsistent with the retained image.
    pub fn read_prepared_into<R: OnnxVisionReader>(
        self,
        reader: &mut R,
        at: Timestamp,
        image_bytes: &mut [u8],
        tensor_bytes: &mut [u8],
    ) -> Result<(), OnnxVisionPayloadError> {
        self.validate_at(at)?;
        if u64::try_from(image_bytes.len()).ok() != Some(LANDMARK_IMAGE_BYTES)
            || u64::try_from(tensor_bytes.len()).ok() != Some(LANDMARK_TENSOR_BYTES)
        {
            return Err(OnnxVisionPayloadError::DestinationLength);
        }
        for (reference, destination) in [
            (self.preparation.image().reference(), &mut *image_bytes),
            (self.preparation.tensor(), &mut *tensor_bytes),
        ] {
            let actual = reader
                .read_into(reference, destination)
                .map_err(OnnxVisionPayloadError::Reader)?;
            if actual != destination.len() {
                return Err(OnnxVisionPayloadError::ReportedLength);
            }
            let digest = BulkDataDigest::from_bytes(Sha256::digest(&*destination).into());
            if digest != reference.descriptor().digest() {
                return Err(OnnxVisionPayloadError::DigestMismatch);
            }
        }
        for channel in 0..3 {
            for pixel in 0..4096 {
                let expected = (f32::from(image_bytes[pixel * 3 + channel]) / 255.0).to_le_bytes();
                let offset = (channel * 4096 + pixel) * 4;
                if tensor_bytes[offset..offset + 4] != expected {
                    return Err(OnnxVisionPayloadError::PreprocessingMismatch);
                }
            }
        }
        Ok(())
    }
}

impl ModelStatePayload<2> for OnnxVisionPayload {
    fn state_binding(&self) -> StateViewBinding<2> {
        self.binding
    }
    fn payload_valid_until(&self) -> Option<Timestamp> {
        let tensor = self.preparation.tensor().descriptor().valid_until();
        let calibration = self.calibration.spec().valid_until;
        Some(if tensor.as_nanos() < calibration.as_nanos() {
            tensor
        } else {
            calibration
        })
    }
}

impl kinetra_core::VisualModelStatePayload for OnnxVisionPayload {
    fn preparation_evidence(&self) -> VisionPreparationEvidence {
        self.preparation
    }
    fn calibration_evidence(&self) -> PlanarImageCalibration {
        self.calibration
    }
    fn visual_fields(&self) -> [StateFieldId; 2] {
        [self.roles.image_field, self.roles.calibration_field]
    }
}

/// Named failures of role binding or actual image/preparation byte verification.
#[derive(Debug)]
pub enum OnnxVisionPayloadError {
    /// Role IDs are missing or aliased.
    InvalidRoles,
    /// A producer differs from the trusted configuration.
    ProducerMismatch,
    /// A state field does not exactly retain original input/calibration lineage.
    RoleLineageMismatch,
    /// Camera frame or rectification configuration differs from calibration.
    GeometryMismatch,
    /// Input time is incomparable or precedes capture/preparation.
    Time(TimeError),
    /// Original image or calibration state is stale or incomparable.
    State(StateViewLineageError),
    /// Prepared tensor has expired at its exclusive deadline.
    TensorExpired,
    /// Scratch storage has the wrong exact size.
    DestinationLength,
    /// Reader reports a length different from the bounded destination.
    ReportedLength,
    /// Reader could not validate/expose the configured reference.
    Reader(ModelBackendFailure),
    /// Returned bytes do not match their respective immutable descriptor digest.
    DigestMismatch,
    /// Tensor bytes are not the declared normalization of the original image.
    PreprocessingMismatch,
}

impl fmt::Display for OnnxVisionPayloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ONNX vision payload rejected: {self:?}")
    }
}
impl Error for OnnxVisionPayloadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Time(e) => Some(e),
            Self::State(e) => Some(e),
            Self::Reader(e) => Some(e),
            _ => None,
        }
    }
}

/// Failure of fixed offline image/tensor retention; no model or device is invoked.
#[derive(Debug)]
pub enum OnnxVisionRecordingError {
    /// Original request/read timestamps are incoherent.
    Time(TimeError),
    /// Capture is at or after the exclusive original request deadline.
    Deadline,
    /// Archived publication differs from the independently supplied profile.
    Publication(kinetra_core::VisionContractError),
    /// Original request envelope cannot be reconstructed without substitution.
    Request(kinetra_core::ModelStateInputError),
    /// The archived transport table does not contain exactly two dense role fields.
    PublicationFields,
    /// Original payload, hashes or preprocessing failed validation.
    Payload(OnnxVisionPayloadError),
    /// A caller-owned raw stream failed to read, write or flush.
    Io {
        /// Image or prepared tensor stream.
        kind: kinetra_core::BulkDataKind,
        /// Original I/O error.
        source: std::io::Error,
    },
    /// A raw stream contains bytes after its exact fixed schema length.
    TrailingData(kinetra_core::BulkDataKind),
}
impl fmt::Display for OnnxVisionRecordingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Time(error) => write!(f, "visual recording time: {error}"),
            Self::Deadline => f.write_str("visual recording reached the original request deadline"),
            Self::Publication(error) => write!(f, "visual recording publication: {error}"),
            Self::Request(error) => write!(f, "visual recording request: {error}"),
            Self::PublicationFields => {
                f.write_str("visual recording requires two original role fields")
            }
            Self::Payload(error) => write!(f, "visual recording input: {error}"),
            Self::Io { kind, source } => write!(f, "visual recording {kind:?} I/O: {source}"),
            Self::TrailingData(kind) => write!(f, "visual recording {kind:?} has trailing data"),
        }
    }
}
impl Error for OnnxVisionRecordingError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Time(error) => Some(error),
            Self::Publication(error) => Some(error),
            Self::Request(error) => Some(error),
            Self::Payload(error) => Some(error),
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Fixed offline retained pixels and prepared tensor bound to the original request.
///
/// The image/tensor streams contain only raw schema bytes; complete request,
/// calibration, preparation and reference metadata must be retained separately in
/// the existing episode contracts and independently checked by the caller. Loading
/// does not authenticate that metadata, renew freshness or establish an outcome.
/// This adapter is for offline model rerun, never a live sensor/device or control
/// reader. It owns 61,440 payload bytes; validation may temporarily use another
/// fixed 61,440 scratch bytes. No paths are recovered from untrusted handles.
pub struct OnnxVisionRecording {
    request: kinetra_core::BoundModelStateInput<OnnxVisionPayload, 2>,
    captured_at: Timestamp,
    image: Box<[u8]>,
    tensor: Box<[u8]>,
}
impl fmt::Debug for OnnxVisionRecording {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OnnxVisionRecording")
            .field("execution", &self.request.input().execution_id())
            .field("inference", &self.request.input().inference_id())
            .field("captured_at", &self.captured_at)
            .field("image_bytes", &self.image.len())
            .field("tensor_bytes", &self.tensor.len())
            .finish()
    }
}
impl OnnxVisionRecording {
    /// Restores the exact original typed input from archived publication metadata.
    /// Checks an independent profile first; does not authenticate the archive or
    /// establish its relationship to physical execution. Joint episode replay
    /// remains required. Original field order, time, TTL and causal IDs are retained.
    /// # Errors
    /// Rejects profile substitution, missing fields or an invalid original envelope.
    pub fn request_from_publication(
        publication: &kinetra_core::WorldVisualPublication,
        profile: &kinetra_core::VisualPublicationProfile,
    ) -> Result<kinetra_core::BoundModelStateInput<OnnxVisionPayload, 2>, OnnxVisionRecordingError>
    {
        publication
            .validate_profile(profile)
            .map_err(OnnxVisionRecordingError::Publication)?;
        let input = publication.input();
        let state = input.state();
        if state.field_count() != 2 {
            return Err(OnnxVisionRecordingError::PublicationFields);
        }
        let fields = state.fields();
        let binding = StateViewBinding::new(StateViewLineage::new(
            state.at(),
            [
                fields[0].ok_or(OnnxVisionRecordingError::PublicationFields)?,
                fields[1].ok_or(OnnxVisionRecordingError::PublicationFields)?,
            ],
        ))
        .map_err(|error| OnnxVisionRecordingError::Payload(OnnxVisionPayloadError::State(error)))?;
        let roles = VisionInputRoles::new(
            profile.fields[0],
            profile.fields[1],
            profile.camera_source,
            profile.calibration.spec().source,
            profile.preparer_source,
        )
        .map_err(OnnxVisionRecordingError::Payload)?;
        let payload = OnnxVisionPayload::new(
            binding,
            publication.projection().preparation(),
            publication.projection().calibration(),
            roles,
        )
        .map_err(OnnxVisionRecordingError::Payload)?;
        let envelope = kinetra_core::ModelStateInput::new(
            input.model_id(),
            input.model_revision(),
            input.inference_id(),
            input.execution_id(),
            input.requested_at(),
            input.deadline(),
            binding,
        )
        .map_err(OnnxVisionRecordingError::Request)?;
        kinetra_core::BoundModelStateInput::new(envelope, payload)
            .map_err(OnnxVisionRecordingError::Request)
    }
    /// Loads fixed raw streams against the publication read from an episode.
    /// The independently supplied profile and original historical read time are
    /// required. References select bytes by complete identity/hash, never by a
    /// path derived from archive input. This neither renews TTL nor executes devices.
    /// # Errors
    /// Checks publication/profile before I/O, then all original fixed raw checks.
    pub fn read_publication_from(
        publication: &kinetra_core::WorldVisualPublication,
        profile: &kinetra_core::VisualPublicationProfile,
        captured_at: Timestamp,
        image: &mut impl std::io::Read,
        tensor: &mut impl std::io::Read,
    ) -> Result<Self, OnnxVisionRecordingError> {
        let request = Self::request_from_publication(publication, profile)?;
        Self::read_from(&request, captured_at, image, tensor)
    }
    /// Saves two immutable digest-named raw files in a caller-selected existing directory.
    /// Filenames contain only fixed hexadecimal digests and schema suffixes; archive
    /// strings/handles cannot choose paths. Creation is exclusive, never overwrites.
    /// Writes, flushes and syncs both files outside control. This is not an atomic
    /// two-file commit; failures can leave caller-owned partial files.
    /// # Errors
    /// Preserves exact image/tensor create, write, flush or sync failure.
    pub fn write_files_in(
        &self,
        directory: &std::path::Path,
    ) -> Result<(), OnnxVisionRecordingError> {
        let preparation = self.request.payload().preparation();
        let create = |reference, kind| {
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(recording_file_path(directory, reference, kind))
                .map_err(|source| OnnxVisionRecordingError::Io { kind, source })
        };
        let mut image = create(
            preparation.image().reference(),
            kinetra_core::BulkDataKind::Image,
        )?;
        let mut tensor = create(preparation.tensor(), kinetra_core::BulkDataKind::Tensor)?;
        self.write_to(&mut image, &mut tensor)?;
        for (file, kind) in [
            (&image, kinetra_core::BulkDataKind::Image),
            (&tensor, kinetra_core::BulkDataKind::Tensor),
        ] {
            file.sync_all()
                .map_err(|source| OnnxVisionRecordingError::Io { kind, source })?;
        }
        Ok(())
    }
    /// Resolves an episode publication's exact raw references in a selected directory.
    /// Validates the independent profile and historical time before opening files.
    /// No request reconstruction or arbitrary filenames are needed from the caller.
    /// Original hashes/lineage, fixed lengths and preprocessing are verified again.
    /// Physical outcome still requires separate joint episode replay.
    /// # Errors
    /// Rejects substituted profiles, missing/wrong/corrupt raw files or stale time.
    pub fn read_publication_files(
        publication: &kinetra_core::WorldVisualPublication,
        profile: &kinetra_core::VisualPublicationProfile,
        captured_at: Timestamp,
        directory: &std::path::Path,
    ) -> Result<Self, OnnxVisionRecordingError> {
        let request = Self::request_from_publication(publication, profile)?;
        validate_recording_time(&request, captured_at)?;
        request
            .payload()
            .validate_at(captured_at)
            .map_err(OnnxVisionRecordingError::Payload)?;
        let preparation = request.payload().preparation();
        let open = |reference, kind| {
            std::fs::File::open(recording_file_path(directory, reference, kind))
                .map_err(|source| OnnxVisionRecordingError::Io { kind, source })
        };
        let mut image = open(
            preparation.image().reference(),
            kinetra_core::BulkDataKind::Image,
        )?;
        let mut tensor = open(preparation.tensor(), kinetra_core::BulkDataKind::Tensor)?;
        Self::read_from(&request, captured_at, &mut image, &mut tensor)
    }
    /// Captures exact original referenced bytes after time/hash/preprocessing checks.
    /// Call outside control/async executor threads; storage allocation is fixed.
    /// # Errors
    /// Rejects original request time, stale/substituted payload or reader failure.
    pub fn capture(
        request: &kinetra_core::BoundModelStateInput<OnnxVisionPayload, 2>,
        reader: &mut impl OnnxVisionReader,
        captured_at: Timestamp,
    ) -> Result<Self, OnnxVisionRecordingError> {
        validate_recording_time(request, captured_at)?;
        request
            .payload()
            .validate_at(captured_at)
            .map_err(OnnxVisionRecordingError::Payload)?;
        let mut image = vec![0; 12_288];
        let mut tensor = vec![0; 49_152];
        request
            .payload()
            .read_prepared_into(reader, captured_at, &mut image, &mut tensor)
            .map_err(OnnxVisionRecordingError::Payload)?;
        Ok(Self {
            request: request.clone(),
            captured_at,
            image: image.into_boxed_slice(),
            tensor: tensor.into_boxed_slice(),
        })
    }
    /// Reloads caller-selected raw streams against the original recorded request.
    /// Reads exactly the fixed lengths plus one oversize probe per stream. All
    /// domain/hash/preprocessing checks must pass before any reader is returned.
    /// Original historical time is required; this grants no present-time freshness.
    /// # Errors
    /// Rejects time, short/oversized/corrupt streams, I/O or preprocessing mismatch.
    pub fn read_from(
        request: &kinetra_core::BoundModelStateInput<OnnxVisionPayload, 2>,
        captured_at: Timestamp,
        image: &mut impl std::io::Read,
        tensor: &mut impl std::io::Read,
    ) -> Result<Self, OnnxVisionRecordingError> {
        validate_recording_time(request, captured_at)?;
        request
            .payload()
            .validate_at(captured_at)
            .map_err(OnnxVisionRecordingError::Payload)?;
        let mut recording = Self {
            request: request.clone(),
            captured_at,
            image: read_recording_bytes(image, 12_288, kinetra_core::BulkDataKind::Image)?,
            tensor: read_recording_bytes(tensor, 49_152, kinetra_core::BulkDataKind::Tensor)?,
        };
        let payload = *request.payload();
        payload
            .read_prepared_into(
                &mut recording,
                captured_at,
                &mut vec![0; 12_288],
                &mut vec![0; 49_152],
            )
            .map_err(OnnxVisionRecordingError::Payload)?;
        Ok(recording)
    }
    /// Writes/flushes both exact streams outside control without atomicity/durability claims.
    /// Original acquisition/request metadata stays unchanged and is not in these bytes.
    /// # Errors
    /// Retains the exact image/tensor writer or flush error; partial files may remain.
    pub fn write_to(
        &self,
        image: &mut impl std::io::Write,
        tensor: &mut impl std::io::Write,
    ) -> Result<(), OnnxVisionRecordingError> {
        for (writer, bytes, kind) in [
            (
                image as &mut dyn std::io::Write,
                self.image.as_ref(),
                kinetra_core::BulkDataKind::Image,
            ),
            (
                tensor as &mut dyn std::io::Write,
                self.tensor.as_ref(),
                kinetra_core::BulkDataKind::Tensor,
            ),
        ] {
            writer
                .write_all(bytes)
                .and_then(|()| writer.flush())
                .map_err(|source| OnnxVisionRecordingError::Io { kind, source })?;
        }
        Ok(())
    }
    /// Borrows the unchanged request, causal IDs, preparation and calibration metadata.
    #[must_use]
    pub const fn request(&self) -> &kinetra_core::BoundModelStateInput<OnnxVisionPayload, 2> {
        &self.request
    }
    /// Returns original capture/read time, never reloading wall-clock time.
    #[must_use]
    pub const fn captured_at(&self) -> Timestamp {
        self.captured_at
    }
}
impl OnnxVisionReader for OnnxVisionRecording {
    fn read_into(
        &mut self,
        reference: BulkDataTransportReference,
        destination: &mut [u8],
    ) -> Result<usize, ModelBackendFailure> {
        let preparation = self.request.payload().preparation();
        let bytes = if reference == preparation.image().reference() {
            self.image.as_ref()
        } else if reference == preparation.tensor() {
            self.tensor.as_ref()
        } else {
            return Err(ModelBackendFailure::new(
                kinetra_core::ModelBackendFailureCode::SchemaMismatch,
            ));
        };
        if destination.len() != bytes.len() {
            return Err(ModelBackendFailure::new(
                kinetra_core::ModelBackendFailureCode::SchemaMismatch,
            ));
        }
        destination.copy_from_slice(bytes);
        Ok(bytes.len())
    }
}
fn recording_file_path(
    directory: &std::path::Path,
    reference: BulkDataTransportReference,
    kind: kinetra_core::BulkDataKind,
) -> std::path::PathBuf {
    let hex = b"0123456789abcdef";
    let mut filename = String::with_capacity(68);
    for byte in reference.descriptor().digest().as_bytes() {
        filename.push(char::from(hex[usize::from(byte >> 4)]));
        filename.push(char::from(hex[usize::from(byte & 15)]));
    }
    filename.push_str(if kind == kinetra_core::BulkDataKind::Image {
        ".rgb"
    } else {
        ".f32"
    });
    directory.join(filename)
}
fn validate_recording_time(
    request: &kinetra_core::BoundModelStateInput<OnnxVisionPayload, 2>,
    at: Timestamp,
) -> Result<(), OnnxVisionRecordingError> {
    at.checked_duration_since(request.input().requested_at())
        .map_err(OnnxVisionRecordingError::Time)?;
    let remaining = request
        .input()
        .deadline()
        .checked_duration_since(at)
        .map_err(|error| match error {
            TimeError::BeforeStart { .. } => OnnxVisionRecordingError::Deadline,
            other => OnnxVisionRecordingError::Time(other),
        })?;
    if remaining.is_zero() {
        return Err(OnnxVisionRecordingError::Deadline);
    }
    Ok(())
}
fn read_recording_bytes(
    reader: &mut impl std::io::Read,
    length: usize,
    kind: kinetra_core::BulkDataKind,
) -> Result<Box<[u8]>, OnnxVisionRecordingError> {
    let mut bytes = vec![0; length];
    reader
        .read_exact(&mut bytes)
        .map_err(|source| OnnxVisionRecordingError::Io { kind, source })?;
    let mut probe = [0];
    if reader
        .read(&mut probe)
        .map_err(|source| OnnxVisionRecordingError::Io { kind, source })?
        != 0
    {
        return Err(OnnxVisionRecordingError::TrailingData(kind));
    }
    Ok(bytes.into_boxed_slice())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_core::{
        BulkDataDescriptor, BulkDataHandle, BulkDataKind, BulkDataNamespace,
        BulkDataPoolGeneration, BulkDataSchemaRevision, BulkDataShape, CalibratedImageRegion,
        ClockDomain, FrameId, ImagePixel, ImageRectification, LandmarkImage, PlanarCalibrationId,
        PlanarImageCalibrationSpec, RuntimeGenerationId, StateVersion, StateViewLineage,
    };

    fn time(n: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), n)
    }
    fn reference(bytes: &[u8], kind: BulkDataKind) -> BulkDataTransportReference {
        let (slot, rank, shape, source, end) = if kind == BulkDataKind::Image {
            (0, 3, [64, 64, 3, 0], 7, 100)
        } else {
            (1, 4, [1, 3, 64, 64], 99, 80)
        };
        BulkDataTransportReference::new(
            BulkDataNamespace::new(1).expect("namespace"),
            RuntimeGenerationId::new(2).expect("generation"),
            BulkDataPoolGeneration::new(3).expect("pool"),
            BulkDataDescriptor::new(
                BulkDataHandle::new(slot, 1).expect("slot"),
                kind,
                BulkDataSchemaRevision::new(1).expect("schema"),
                bytes.len() as u64,
                BulkDataShape::new(rank, shape).expect("shape"),
                StateSourceId::from_u128(source),
                time(10),
                time(end),
                StateVersion::new(1),
                BulkDataDigest::from_bytes(Sha256::digest(bytes).into()),
                Some(FrameId::from_u128(8)),
            )
            .expect("descriptor"),
        )
    }
    struct Reader {
        image: Vec<u8>,
        tensor: Vec<u8>,
        reads: usize,
        reported: Option<usize>,
    }
    impl OnnxVisionReader for Reader {
        fn read_into(
            &mut self,
            reference: BulkDataTransportReference,
            destination: &mut [u8],
        ) -> Result<usize, ModelBackendFailure> {
            self.reads += 1;
            destination.copy_from_slice(if reference.descriptor().kind() == BulkDataKind::Image {
                &self.image
            } else {
                &self.tensor
            });
            Ok(self.reported.unwrap_or(destination.len()))
        }
    }
    fn fixture(mutator: impl FnOnce(&mut Vec<u8>)) -> (OnnxVisionPayload, Reader) {
        let image: Vec<u8> = (0_u8..=255).cycle().take(12288).collect();
        let mut tensor = Vec::with_capacity(49152);
        for channel in 0..3 {
            for pixel in 0..4096 {
                tensor.extend_from_slice(
                    &(f32::from(image[pixel * 3 + channel]) / 255.0).to_le_bytes(),
                );
            }
        }
        mutator(&mut tensor);
        let rectification = ImageRectification::IdealPinhole {
            configuration: BulkDataDigest::from_bytes([1; 32]),
        };
        let original = LandmarkImage::new(reference(&image, BulkDataKind::Image), rectification)
            .expect("image");
        let preparation = VisionPreparationEvidence::new(
            original,
            reference(&tensor, BulkDataKind::Tensor),
            time(15),
        )
        .expect("preparation");
        let calibration = PlanarImageCalibration::new(PlanarImageCalibrationSpec {
            id: PlanarCalibrationId::new(4).expect("id"),
            source: StateSourceId::from_u128(9),
            version: StateVersion::new(2),
            observed_at: time(1),
            valid_until: time(90),
            camera_frame: FrameId::from_u128(8),
            target_frame: FrameId::from_u128(10),
            width: 64,
            height: 64,
            rectification,
            region: CalibratedImageRegion::new(
                ImagePixel::new(1.0, 1.0).expect("min"),
                ImagePixel::new(62.0, 62.0).expect("max"),
            )
            .expect("region"),
            pixel_to_plane: [0.01, 0.0, 0.0, 0.0, 0.01, 0.0, 0.0, 0.0, 1.0],
        })
        .expect("calibration");
        let binding = StateViewBinding::new(StateViewLineage::new(
            time(20),
            [
                StateFieldLineage::new(
                    StateFieldId::from_u128(11),
                    StateSourceId::from_u128(7),
                    StateVersion::new(1),
                    time(10),
                    time(100),
                ),
                StateFieldLineage::new(
                    StateFieldId::from_u128(12),
                    StateSourceId::from_u128(9),
                    StateVersion::new(2),
                    time(1),
                    time(90),
                ),
            ],
        ))
        .expect("binding");
        let roles = VisionInputRoles::new(
            StateFieldId::from_u128(11),
            StateFieldId::from_u128(12),
            StateSourceId::from_u128(7),
            StateSourceId::from_u128(9),
            StateSourceId::from_u128(99),
        )
        .expect("roles");
        (
            OnnxVisionPayload::new(binding, preparation, calibration, roles).expect("payload"),
            Reader {
                image,
                tensor,
                reads: 0,
                reported: None,
            },
        )
    }
    #[test]
    fn actual_rgb_bytes_verify_planar_channel_order_normalization_and_both_digests() {
        let (p, mut reader) = fixture(|_| {});
        let mut image = vec![0; 12288];
        let mut tensor = vec![0; 49152];
        p.read_prepared_into(&mut reader, time(21), &mut image, &mut tensor)
            .expect("verified preparation");
        assert_eq!(reader.reads, 2);
        assert_eq!(image, reader.image);
        assert_eq!(tensor, reader.tensor);
        assert_eq!(p.payload_valid_until(), Some(time(80)));
        let mut fields = p.binding.lineage().fields();
        fields.reverse();
        let reversed = StateViewBinding::new(StateViewLineage::new(time(20), fields))
            .expect("reversed fields");
        assert!(OnnxVisionPayload::new(reversed, p.preparation, p.calibration, p.roles).is_ok());
    }
    #[test]
    fn coherent_wrong_tensor_digest_does_not_bypass_preprocessing_verification() {
        for change in [0.5_f32, f32::NAN, 256.0] {
            let (p, mut reader) =
                fixture(|tensor| tensor[..4].copy_from_slice(&change.to_le_bytes()));
            let result = p.read_prepared_into(
                &mut reader,
                time(21),
                &mut vec![0; 12288],
                &mut vec![0; 49152],
            );
            assert!(matches!(
                result,
                Err(OnnxVisionPayloadError::PreprocessingMismatch)
            ));
            assert_eq!(reader.reads, 2);
        }
    }
    #[test]
    fn stale_wrong_sized_and_rewound_reads_are_rejected_before_any_bulk_access() {
        let (p, mut reader) = fixture(|_| {});
        for at in [time(80), time(90), time(19)] {
            assert!(
                p.read_prepared_into(&mut reader, at, &mut vec![0; 12288], &mut vec![0; 49152])
                    .is_err()
            );
            assert_eq!(reader.reads, 0);
        }
        assert!(matches!(
            p.read_prepared_into(
                &mut reader,
                time(21),
                &mut vec![0; 12287],
                &mut vec![0; 49152]
            ),
            Err(OnnxVisionPayloadError::DestinationLength)
        ));
        assert_eq!(reader.reads, 0);
    }
    #[test]
    fn changed_image_bytes_and_wrong_reported_length_stop_before_tensor_read() {
        let (p, mut reader) = fixture(|_| {});
        reader.image[0] ^= 1;
        assert!(matches!(
            p.read_prepared_into(
                &mut reader,
                time(21),
                &mut vec![0; 12288],
                &mut vec![0; 49152]
            ),
            Err(OnnxVisionPayloadError::DigestMismatch)
        ));
        assert_eq!(reader.reads, 1);
        let (p, mut reader) = fixture(|_| {});
        reader.reported = Some(7);
        assert!(matches!(
            p.read_prepared_into(
                &mut reader,
                time(21),
                &mut vec![0; 12288],
                &mut vec![0; 49152]
            ),
            Err(OnnxVisionPayloadError::ReportedLength)
        ));
        assert_eq!(reader.reads, 1);
    }
    #[test]
    fn trusted_roles_reject_producer_and_calibration_version_substitution() {
        let (p, _) = fixture(|_| {});
        let mut roles = p.roles;
        roles.preparer_source = StateSourceId::from_u128(7);
        assert!(matches!(
            OnnxVisionPayload::new(p.binding, p.preparation, p.calibration, roles),
            Err(OnnxVisionPayloadError::ProducerMismatch)
        ));
        let mut fields = p.binding.lineage().fields();
        fields[1] = StateFieldLineage::new(
            p.roles.calibration_field,
            StateSourceId::from_u128(9),
            StateVersion::new(3),
            time(1),
            time(90),
        );
        let binding = StateViewBinding::new(StateViewLineage::new(time(20), fields))
            .expect("substituted version");
        assert!(matches!(
            OnnxVisionPayload::new(binding, p.preparation, p.calibration, p.roles),
            Err(OnnxVisionPayloadError::RoleLineageMismatch)
        ));
        assert!(
            VisionInputRoles::new(
                p.roles.image_field,
                p.roles.image_field,
                StateSourceId::from_u128(7),
                StateSourceId::from_u128(9),
                StateSourceId::from_u128(99)
            )
            .is_err()
        );
    }
    fn recorded_request(
        payload: &OnnxVisionPayload,
    ) -> kinetra_core::BoundModelStateInput<OnnxVisionPayload, 2> {
        kinetra_core::BoundModelStateInput::new(
            kinetra_core::ModelStateInput::new(
                kinetra_core::ModelId::from_u128(41),
                kinetra_core::ModelRevision::new(1).expect("revision"),
                kinetra_core::InferenceId::from_u128(42),
                kinetra_core::ExecutionId::from_u128(43),
                time(20),
                time(110),
                payload.state_binding(),
            )
            .expect("request"),
            *payload,
        )
        .expect("bound")
    }
    #[test]
    fn retained_bytes_preserve_original_request_and_reject_reference_substitution() {
        let (payload, mut reader) = fixture(|_| {});
        let request = recorded_request(&payload);
        let recording =
            OnnxVisionRecording::capture(&request, &mut reader, time(21)).expect("capture");
        let (mut image, mut tensor) = (Vec::new(), Vec::new());
        recording.write_to(&mut image, &mut tensor).expect("save");
        assert_eq!(image, reader.image);
        assert_eq!(tensor, reader.tensor);
        let mut replay = OnnxVisionRecording::read_from(
            &request,
            time(21),
            &mut image.as_slice(),
            &mut tensor.as_slice(),
        )
        .expect("reload");
        assert_eq!(replay.request(), &request);
        assert_eq!(replay.captured_at(), time(21));
        assert_eq!(replay.request().payload_valid_until(), Some(time(80)));
        payload
            .read_prepared_into(
                &mut replay,
                time(22),
                &mut vec![0; 12288],
                &mut vec![0; 49152],
            )
            .expect("original historical read");
        let original = payload.preparation().image().reference();
        let substitutions = [
            BulkDataTransportReference::new(
                BulkDataNamespace::new(99).expect("namespace"),
                original.runtime_generation(),
                original.pool_generation(),
                original.descriptor(),
            ),
            BulkDataTransportReference::new(
                original.namespace(),
                RuntimeGenerationId::new(99).expect("generation"),
                original.pool_generation(),
                original.descriptor(),
            ),
            BulkDataTransportReference::new(
                original.namespace(),
                original.runtime_generation(),
                BulkDataPoolGeneration::new(99).expect("pool"),
                original.descriptor(),
            ),
        ];
        for reference in substitutions {
            let mut destination = vec![17; 12288];
            assert_eq!(
                replay
                    .read_into(reference, &mut destination)
                    .expect_err("substituted reference")
                    .code(),
                kinetra_core::ModelBackendFailureCode::SchemaMismatch
            );
            assert!(destination.iter().all(|byte| *byte == 17));
        }
        assert!(replay.read_into(original, &mut [0; 1]).is_err());
        assert!(
            payload
                .read_prepared_into(
                    &mut replay,
                    time(80),
                    &mut vec![0; 12288],
                    &mut vec![0; 49152]
                )
                .is_err()
        );
    }
    #[test]
    fn retention_rejects_bad_time_before_live_or_offline_reads() {
        let (payload, mut reader) = fixture(|_| {});
        let request = recorded_request(&payload);
        for at in [
            time(19),
            time(110),
            time(80),
            time(120),
            Timestamp::from_nanos(ClockDomain::simulation(2).expect("clock"), 21),
        ] {
            assert!(OnnxVisionRecording::capture(&request, &mut reader, at).is_err());
            assert_eq!(reader.reads, 0);
            let (mut image, mut tensor) = (
                std::io::Cursor::new(&reader.image),
                std::io::Cursor::new(&reader.tensor),
            );
            assert!(OnnxVisionRecording::read_from(&request, at, &mut image, &mut tensor).is_err());
            assert_eq!(image.position(), 0);
            assert_eq!(tensor.position(), 0);
        }
    }
    #[test]
    fn retention_rejects_corruption_short_oversized_and_coherent_wrong_preprocessing() {
        let (payload, reader) = fixture(|_| {});
        let request = recorded_request(&payload);
        for kind in [BulkDataKind::Image, BulkDataKind::Tensor] {
            let (mut image, mut tensor) = (reader.image.clone(), reader.tensor.clone());
            if kind == BulkDataKind::Image {
                image[0] ^= 1;
            } else {
                tensor[0] ^= 1;
            }
            assert!(matches!(
                OnnxVisionRecording::read_from(
                    &request,
                    time(21),
                    &mut image.as_slice(),
                    &mut tensor.as_slice()
                ),
                Err(OnnxVisionRecordingError::Payload(
                    OnnxVisionPayloadError::DigestMismatch
                ))
            ));
            let (mut image, mut tensor) = (reader.image.clone(), reader.tensor.clone());
            if kind == BulkDataKind::Image {
                image.pop();
            } else {
                tensor.pop();
            }
            let error = OnnxVisionRecording::read_from(
                &request,
                time(21),
                &mut image.as_slice(),
                &mut tensor.as_slice(),
            )
            .expect_err("short stream");
            assert!(error.source().is_some());
            assert!(
                matches!(error, OnnxVisionRecordingError::Io { kind: actual, source } if actual == kind && source.kind() == std::io::ErrorKind::UnexpectedEof)
            );
            let (mut image, mut tensor) = (reader.image.clone(), reader.tensor.clone());
            if kind == BulkDataKind::Image {
                image.push(0);
            } else {
                tensor.push(0);
            }
            assert!(
                matches!(OnnxVisionRecording::read_from(&request, time(21), &mut image.as_slice(), &mut tensor.as_slice()), Err(OnnxVisionRecordingError::TrailingData(actual)) if actual == kind)
            );
        }
        let mut endless = std::io::repeat(0);
        let mut tensor = std::io::Cursor::new(&reader.tensor);
        assert!(matches!(
            OnnxVisionRecording::read_from(&request, time(21), &mut endless, &mut tensor),
            Err(OnnxVisionRecordingError::TrailingData(BulkDataKind::Image))
        ));
        assert_eq!(tensor.position(), 0);
        let (payload, reader) = fixture(|bytes| bytes[..4].copy_from_slice(&0.5_f32.to_le_bytes()));
        assert!(matches!(
            OnnxVisionRecording::read_from(
                &recorded_request(&payload),
                time(21),
                &mut reader.image.as_slice(),
                &mut reader.tensor.as_slice()
            ),
            Err(OnnxVisionRecordingError::Payload(
                OnnxVisionPayloadError::PreprocessingMismatch
            ))
        ));
    }
    #[test]
    fn retention_keeps_writer_and_flush_failure_sources() {
        struct Fail {
            flush: bool,
        }
        impl std::io::Write for Fail {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                if self.flush {
                    Ok(bytes.len())
                } else {
                    Err(std::io::Error::other("write refused"))
                }
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Err(std::io::Error::other("flush refused"))
            }
        }
        let (payload, mut reader) = fixture(|_| {});
        let recording =
            OnnxVisionRecording::capture(&recorded_request(&payload), &mut reader, time(21))
                .expect("capture");
        for flush in [false, true] {
            let mut other = Vec::new();
            let error = recording
                .write_to(&mut Fail { flush }, &mut other)
                .expect_err("image failure");
            assert!(other.is_empty());
            assert!(
                error
                    .source()
                    .expect("I/O cause")
                    .to_string()
                    .contains(if flush {
                        "flush refused"
                    } else {
                        "write refused"
                    })
            );
            assert!(matches!(
                error,
                OnnxVisionRecordingError::Io {
                    kind: BulkDataKind::Image,
                    ..
                }
            ));
            let error = recording
                .write_to(&mut Vec::new(), &mut Fail { flush })
                .expect_err("tensor failure");
            assert!(matches!(
                error,
                OnnxVisionRecordingError::Io {
                    kind: BulkDataKind::Tensor,
                    ..
                }
            ));
        }
    }
}

#[path = "vision_capture.rs"]
mod capture;
pub use capture::{OnnxVisionCaptureError, OnnxVisionCaptureSpec, OnnxVisionCapturedFrame};
