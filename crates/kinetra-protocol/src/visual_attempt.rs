//! Offline attempt metadata, independent of accepted World publications.
use super::{
    VisualReplayTrustData, VisualReplayTrustError, calibration, decode_calibration,
    decode_preparation, decode_projection, decode_visual_replay_trust, digest,
    encode_visual_replay_trust, preparation, projection,
};
use crate::evidence::{decode_resource_lease, encode_resource_lease};
use crate::evidence::{decode_timestamp, id, parse_id, required, timestamp};
use crate::{
    EvidenceError, decode_model_state_transport_input, encode_model_state_transport_input,
};
use kinetra_core::{
    BulkDataDigest, PlanarImageCalibration, StateFieldId, VisionPreparationEvidence,
    VisualProjectionEvidence,
};
use kinetra_core::{ModelResourceLeaseSet, ModelStateTransportInput, Timestamp};
use prost::Message;
use sha2::{Digest, Sha256};

/// Maximum sealed attempt size; bulk RGB, tensors and output are separate files.
pub const MAX_VISUAL_ATTEMPT_BYTES: usize = 16_384;
/// Closed rejection categories; diagnostic text is never execution evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum VisualAttemptRejection {
    /// Finite journal capacity exhausted.
    Capacity = 1,
    /// Cancellation observed.
    Cancelled = 2,
    /// Request differs from independently configured profile.
    Profile = 3,
    /// Request identity or binding rejected.
    Request = 4,
    /// Inference identity already observed.
    DuplicateInference = 5,
    /// Incomparable or invalid timing.
    Time = 6,
    /// Original deadline or native latency limit exceeded.
    Deadline = 7,
    /// Resource leases rejected.
    Resource = 8,
    /// Input retention failed.
    Retention = 9,
    /// Native backend failed.
    Backend = 10,
    /// Complete output failed decoding.
    Decode = 11,
    /// Durable recording failed.
    Persistence = 12,
}
impl TryFrom<u32> for VisualAttemptRejection {
    type Error = VisualAttemptError;
    fn try_from(value: u32) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(Self::Capacity),
            2 => Ok(Self::Cancelled),
            3 => Ok(Self::Profile),
            4 => Ok(Self::Request),
            5 => Ok(Self::DuplicateInference),
            6 => Ok(Self::Time),
            7 => Ok(Self::Deadline),
            8 => Ok(Self::Resource),
            9 => Ok(Self::Retention),
            10 => Ok(Self::Backend),
            11 => Ok(Self::Decode),
            12 => Ok(Self::Persistence),
            _ => Err(VisualAttemptError::Format),
        }
    }
}
/// Attempt status; even a candidate carries no publication or actuator authority.
#[derive(Debug, Clone, PartialEq)]
pub enum VisualAttemptOutcome {
    /// Original request saved; execution may never have happened.
    Pending,
    /// Projection retained for subsequent independent validation.
    Candidate(Box<VisualProjectionEvidence>),
    /// Explicit failure; raw output may still exist after a late native call.
    Rejected(VisualAttemptRejection),
}
/// Original request and actual observations, without synthetic physical events.
#[derive(Debug, Clone, PartialEq)]
pub struct VisualAttemptSpec {
    /// Independently selected configuration, not derived from the request.
    pub configured: VisualReplayTrustData,
    /// Exact original transport envelope; rejected zero causal IDs are preserved.
    pub request: ModelStateTransportInput,
    /// Original image/tensor descriptors and preparation evidence.
    pub preparation: VisionPreparationEvidence,
    /// Original requested calibration, including rejected profile substitutions.
    pub requested_calibration: PlanarImageCalibration,
    /// Original image and calibration role identities.
    pub fields: [StateFieldId; 2],
    /// Original role-indexed resource leases.
    pub leases: ModelResourceLeaseSet,
    /// Actual observation on the model owner clock.
    pub attempted_at: Timestamp,
    /// Actual retained capture instant, when capture succeeded.
    pub captured_at: Option<Timestamp>,
    /// Actual native completion, including late failed outcomes.
    pub native_completed_at: Option<Timestamp>,
    /// Digest of all retained output bytes, when native inference returned them.
    pub output_digest: Option<BulkDataDigest>,
    /// Pending, candidate or a closed rejection category.
    pub outcome: VisualAttemptOutcome,
    /// Untrusted explanatory text, bounded to 512 UTF-8 bytes.
    pub diagnostic: String,
}
/// Immutable, bounded, integrity-checked offline attempt; not authentication.
#[derive(Debug, Clone, PartialEq)]
pub struct VisualAttemptArchive(VisualAttemptSpec);
/// Attempt conversion or I/O failure, preserving original sources.
#[derive(Debug)]
pub enum VisualAttemptError {
    /// Sealed metadata or diagnostic exceeds its fixed byte bound.
    Bounds,
    /// Version, canonicality, seal or stage presence is invalid.
    Format,
    /// Nested domain evidence is invalid.
    Domain(EvidenceError),
    /// Independent configuration cannot be represented.
    Trust(VisualReplayTrustError),
    /// Original request conversion failure.
    Request(crate::ModelStateWireError),
    /// Original stream failure.
    Io(std::io::Error),
}
impl std::fmt::Display for VisualAttemptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "visual attempt archive: {self:?}")
    }
}
impl std::error::Error for VisualAttemptError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Domain(e) => Some(e),
            Self::Trust(e) => Some(e),
            Self::Request(e) => Some(e),
            Self::Io(e) => Some(e),
            Self::Bounds | Self::Format => None,
        }
    }
}
impl VisualAttemptArchive {
    /// Validates stage consistency. Failed requests remain original, even when
    /// their model, identities or clocks differ from the configured profile.
    /// # Errors
    /// Rejects oversize diagnostics and contradictory successful stage evidence.
    pub fn new(spec: VisualAttemptSpec) -> Result<Self, VisualAttemptError> {
        if spec.diagnostic.len() > 512 {
            return Err(VisualAttemptError::Bounds);
        }
        let encoded_trust =
            encode_visual_replay_trust(&spec.configured).map_err(VisualAttemptError::Trust)?;
        decode_visual_replay_trust(&encoded_trust).map_err(VisualAttemptError::Trust)?;
        let malformed = || VisualAttemptError::Format;
        spec.validate_lineage()?;
        let image = spec.preparation.image().reference().descriptor();
        let calibration = spec.requested_calibration.spec();
        if let Some(capture) = spec.captured_at {
            for expires in [
                image.valid_until(),
                spec.preparation.tensor().descriptor().valid_until(),
                calibration.valid_until,
            ] {
                if capture.domain() != expires.domain() || capture.as_nanos() >= expires.as_nanos()
                {
                    return Err(malformed());
                }
            }
            capture
                .checked_duration_since(spec.request.requested_at())
                .map_err(|_| malformed())?;
            if capture.domain() != spec.request.deadline().domain()
                || capture.as_nanos() >= spec.request.deadline().as_nanos()
            {
                return Err(malformed());
            }
        }
        if let Some(completed) = spec.native_completed_at {
            completed
                .checked_duration_since(spec.captured_at.ok_or_else(malformed)?)
                .map_err(|_| malformed())?;
        }
        if spec.output_digest.is_some() && spec.native_completed_at.is_none() {
            return Err(malformed());
        }
        match &spec.outcome {
            VisualAttemptOutcome::Pending
                if spec.native_completed_at.is_some() || spec.output_digest.is_some() =>
            {
                return Err(malformed());
            }
            VisualAttemptOutcome::Candidate(candidate) => {
                let completed = spec.native_completed_at.ok_or_else(malformed)?;
                if spec.output_digest.is_none()
                    || spec.request.inference_id().as_u128() == 0
                    || spec.request.execution_id().as_u128() == 0
                    || spec.request.model_id() != spec.configured.visual.model.model_id()
                    || spec.request.model_revision() != spec.configured.visual.model.revision()
                    || spec.fields != spec.configured.visual.fields
                    || spec.requested_calibration != spec.configured.visual.calibration
                    || candidate.calibration() != spec.requested_calibration
                    || candidate.preparation() != spec.preparation
                    || candidate.record().entity_id() != spec.configured.visual.entity
                    || candidate.record().source() != spec.configured.visual.producer
                    || image.source() != spec.configured.visual.camera_source
                    || spec.preparation.tensor().descriptor().source()
                        != spec.configured.visual.preparer_source
                    || spec
                        .attempted_at
                        .checked_duration_since(spec.request.requested_at())
                        .is_err()
                    || spec
                        .captured_at
                        .is_some_and(|c| c.checked_duration_since(spec.attempted_at).is_err())
                    || completed.domain() != spec.request.deadline().domain()
                    || completed.as_nanos() >= spec.request.deadline().as_nanos()
                    || candidate
                        .processed_at()
                        .checked_duration_since(completed)
                        .is_err()
                    || candidate.processed_at().domain() != spec.request.deadline().domain()
                    || candidate.processed_at().as_nanos() >= spec.request.deadline().as_nanos()
                {
                    return Err(malformed());
                }
            }
            _ => {}
        }
        let archive = Self(spec);
        archive.encode()?;
        Ok(archive)
    }
    /// Borrows original metadata. This is not proof of native or physical execution.
    #[must_use]
    pub const fn spec(&self) -> &VisualAttemptSpec {
        &self.0
    }
    /// Encodes canonical sealed Protobuf outside control.
    /// # Errors
    /// Rejects bounds and invalid independent configuration.
    pub fn encode(&self) -> Result<Vec<u8>, VisualAttemptError> {
        let s = &self.0;
        let configured = crate::episode_wire::VisualReplayTrust::decode(
            encode_visual_replay_trust(&s.configured)
                .map_err(VisualAttemptError::Trust)?
                .as_slice(),
        )
        .map_err(|_| VisualAttemptError::Format)?;
        let (status, rejection, candidate) = match &s.outcome {
            VisualAttemptOutcome::Pending => (0, 0, None),
            VisualAttemptOutcome::Candidate(value) => (1, 0, Some(projection(value))),
            VisualAttemptOutcome::Rejected(reason) => (2, *reason as u32, None),
        };
        let body = crate::episode_wire::VisualAttempt {
            version: 1,
            configured: Some(configured),
            request: Some(encode_model_state_transport_input(s.request)),
            preparation: Some(preparation(&s.preparation)),
            requested_calibration: Some(calibration(&s.requested_calibration)),
            image_field: id(s.fields[0].as_u128()),
            calibration_field: id(s.fields[1].as_u128()),
            cpu_lease: s.leases.cpu().map(encode_resource_lease),
            memory_lease: s.leases.memory().map(encode_resource_lease),
            execution_lease: s.leases.execution().map(encode_resource_lease),
            attempted_at: Some(timestamp(s.attempted_at)),
            captured_at: s.captured_at.map(timestamp),
            native_completed_at: s.native_completed_at.map(timestamp),
            output_sha256: s
                .output_digest
                .map_or_else(Vec::new, |d| d.as_bytes().to_vec()),
            status,
            rejection,
            candidate,
            diagnostic: s.diagnostic.clone(),
        }
        .encode_to_vec();
        let bytes = crate::episode_wire::SealedArchive {
            sha256: Sha256::digest(&body).to_vec(),
            body,
        }
        .encode_to_vec();
        if bytes.len() > MAX_VISUAL_ATTEMPT_BYTES {
            return Err(VisualAttemptError::Bounds);
        }
        Ok(bytes)
    }
    /// Decodes bounded canonical evidence, preserving rejected original claims.
    /// # Errors
    /// Rejects unknown/duplicate fields, corruption, version and domain contradictions.
    pub fn decode(bytes: &[u8]) -> Result<Self, VisualAttemptError> {
        if bytes.len() > MAX_VISUAL_ATTEMPT_BYTES {
            return Err(VisualAttemptError::Bounds);
        }
        let seal = crate::episode_wire::SealedArchive::decode(bytes)
            .map_err(|_| VisualAttemptError::Format)?;
        if seal.encode_to_vec() != bytes || Sha256::digest(&seal.body).as_slice() != seal.sha256 {
            return Err(VisualAttemptError::Format);
        }
        let d = crate::episode_wire::VisualAttempt::decode(seal.body.as_slice())
            .map_err(|_| VisualAttemptError::Format)?;
        if d.version != 1 || d.encode_to_vec() != seal.body {
            return Err(VisualAttemptError::Format);
        }
        let domain = VisualAttemptError::Domain;
        let outcome = match (d.status, d.rejection, d.candidate) {
            (0, 0, None) => VisualAttemptOutcome::Pending,
            (1, 0, Some(c)) => {
                VisualAttemptOutcome::Candidate(Box::new(decode_projection(c).map_err(domain)?))
            }
            (2, r, None) => VisualAttemptOutcome::Rejected(r.try_into()?),
            _ => return Err(VisualAttemptError::Format),
        };
        Self::new(VisualAttemptSpec {
            configured: decode_visual_replay_trust(
                &required(d.configured, "attempt configuration")
                    .map_err(domain)?
                    .encode_to_vec(),
            )
            .map_err(VisualAttemptError::Trust)?,
            request: decode_model_state_transport_input(
                required(d.request, "attempt request").map_err(domain)?,
            )
            .map_err(VisualAttemptError::Request)?,
            preparation: decode_preparation(
                required(d.preparation, "attempt preparation").map_err(domain)?,
            )
            .map_err(domain)?,
            requested_calibration: decode_calibration(
                required(d.requested_calibration, "attempt calibration").map_err(domain)?,
            )
            .map_err(domain)?,
            fields: [
                StateFieldId::from_u128(parse_id(&d.image_field).map_err(domain)?),
                StateFieldId::from_u128(parse_id(&d.calibration_field).map_err(domain)?),
            ],
            leases: ModelResourceLeaseSet::new(
                d.cpu_lease
                    .map(decode_resource_lease)
                    .transpose()
                    .map_err(domain)?,
                d.memory_lease
                    .map(decode_resource_lease)
                    .transpose()
                    .map_err(domain)?,
                d.execution_lease
                    .map(decode_resource_lease)
                    .transpose()
                    .map_err(domain)?,
            ),
            attempted_at: decode_timestamp(
                required(d.attempted_at, "attempt time").map_err(domain)?,
            )
            .map_err(domain)?,
            captured_at: d
                .captured_at
                .map(decode_timestamp)
                .transpose()
                .map_err(domain)?,
            native_completed_at: d
                .native_completed_at
                .map(decode_timestamp)
                .transpose()
                .map_err(domain)?,
            output_digest: if d.output_sha256.is_empty() {
                None
            } else {
                Some(BulkDataDigest::from_bytes(
                    digest(d.output_sha256).map_err(domain)?,
                ))
            },
            outcome,
            diagnostic: d.diagnostic,
        })
    }
    /// Writes and flushes outside control. Caller owns file/directory sync and exclusivity.
    /// # Errors
    /// Preserves encoding and original stream failure.
    pub fn write_to(&self, writer: &mut impl std::io::Write) -> Result<(), VisualAttemptError> {
        writer
            .write_all(&self.encode()?)
            .and_then(|()| writer.flush())
            .map_err(VisualAttemptError::Io)
    }
    /// Reads at most the fixed bound plus one oversize probe outside control.
    /// # Errors
    /// Preserves I/O failures and rejects invalid or oversize metadata.
    pub fn read_from(reader: &mut impl std::io::Read) -> Result<Self, VisualAttemptError> {
        use std::io::Read;
        let mut bytes = Vec::new();
        reader
            .take((MAX_VISUAL_ATTEMPT_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(VisualAttemptError::Io)?;
        Self::decode(&bytes)
    }
}

impl VisualAttemptSpec {
    fn validate_lineage(&self) -> Result<(), VisualAttemptError> {
        let malformed = || VisualAttemptError::Format;
        let image = self.preparation.image().reference().descriptor();
        let calibration = self.requested_calibration.spec();
        let expected = [
            kinetra_core::StateFieldLineage::new(
                self.fields[0],
                image.source(),
                image.state_version(),
                image.observed_at(),
                image.valid_until(),
            ),
            kinetra_core::StateFieldLineage::new(
                self.fields[1],
                calibration.source,
                calibration.version,
                calibration.observed_at,
                calibration.valid_until,
            ),
        ];
        if self.fields[0] == self.fields[1]
            || self.fields.iter().any(|f| f.as_u128() == 0)
            || self.request.state().field_count() != 2
            || expected
                .iter()
                .any(|f| !self.request.state().fields().contains(&Some(*f)))
            || self
                .request
                .requested_at()
                .checked_duration_since(self.preparation.prepared_at())
                .is_err()
        {
            return Err(malformed());
        }
        Ok(())
    }
}
