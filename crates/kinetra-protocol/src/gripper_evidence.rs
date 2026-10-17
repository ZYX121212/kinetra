//! Versioned private-wire evidence for gripper observations and receipts.
//!
//! This module is kept separate from the motion recorder mapping so the
//! protocol boundary can evolve by capability without turning one conversion
//! module into an unreviewable monolith.

use kinetra_core::{
    DeviceId, ExecutionReceipt, GripperForce, GripperObservation, GripperVelocity, GripperWidth,
    Timestamp, VerificationConclusion, VerificationEvidence,
};

use crate::{
    evidence::{
        EvidenceError, decode_ack, decode_permitted, decode_timestamp, encode_ack,
        encode_permitted, required,
    },
    evidence_enum::{decode_conclusion, encode_conclusion},
    wire,
};

/// Per-bound result retained with a gripper receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GripperBoundStatus {
    /// The observed value was within its declared bound.
    WithinTolerance,
    /// The observed value exceeded its declared bound.
    Exceeded,
}

/// Verification mismatch evidence for a gripper action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GripperMismatchEvidence {
    force: GripperBoundStatus,
    velocity: GripperBoundStatus,
    width: Option<GripperBoundStatus>,
}

impl GripperMismatchEvidence {
    /// Creates a mismatch record. Width is present only for a width-targeted action.
    #[must_use]
    pub const fn new(
        force: GripperBoundStatus,
        velocity: GripperBoundStatus,
        width: Option<GripperBoundStatus>,
    ) -> Self {
        Self {
            force,
            velocity,
            width,
        }
    }

    /// Returns the force-bound status.
    #[must_use]
    pub const fn force(self) -> GripperBoundStatus {
        self.force
    }

    /// Returns the velocity-bound status.
    #[must_use]
    pub const fn velocity(self) -> GripperBoundStatus {
        self.velocity
    }

    /// Returns the optional width-bound status.
    #[must_use]
    pub const fn width(self) -> Option<GripperBoundStatus> {
        self.width
    }
}

/// Verified gripper evidence retained independently of a runtime implementation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerifiedGripperEvidence {
    conclusion: VerificationConclusion,
    force_error_newtons: Option<f64>,
    mismatch: Option<GripperMismatchEvidence>,
    observed: GripperObservation,
    target_width_millimetres: Option<f64>,
    verified_at: Timestamp,
    velocity_millimetres_per_second: f64,
    width_error_millimetres: Option<f64>,
}

impl VerifiedGripperEvidence {
    /// Constructs and validates recorded gripper verification metrics.
    ///
    /// # Errors
    ///
    /// Rejects non-finite or negative metrics, inconsistent optional fields,
    /// mismatched derived width error, invalid mismatch shape, or reversed time.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        observed: GripperObservation,
        target_width_millimetres: Option<f64>,
        width_error_millimetres: Option<f64>,
        force_error_newtons: Option<f64>,
        velocity_millimetres_per_second: f64,
        mismatch: Option<GripperMismatchEvidence>,
        conclusion: VerificationConclusion,
        verified_at: Timestamp,
    ) -> Result<Self, EvidenceError> {
        verified_at
            .checked_duration_since(observed.observed_at())
            .map_err(|_| EvidenceError::Invalid("gripper verification time"))?;
        if !velocity_millimetres_per_second.is_finite() || velocity_millimetres_per_second < 0.0 {
            return Err(EvidenceError::Invalid("gripper velocity metric"));
        }
        match (target_width_millimetres, width_error_millimetres) {
            (Some(target), Some(error)) => {
                GripperWidth::new(target)
                    .map_err(|_| EvidenceError::Invalid("gripper target width"))?;
                if !error.is_finite() || error < 0.0 {
                    return Err(EvidenceError::Invalid("gripper width metric"));
                }
                let expected = (observed.width().millimetres() - target).abs();
                if expected.to_bits() != error.to_bits() {
                    return Err(EvidenceError::Invalid("gripper width metric"));
                }
            }
            (None, None) => {}
            _ => return Err(EvidenceError::Invalid("gripper width evidence")),
        }
        if force_error_newtons.is_some() != target_width_millimetres.is_some() {
            return Err(EvidenceError::Invalid("gripper force evidence"));
        }
        if let Some(error) = force_error_newtons {
            GripperForce::new(error).map_err(|_| EvidenceError::Invalid("gripper force metric"))?;
        }
        if conclusion == VerificationConclusion::Verified && mismatch.is_some() {
            return Err(EvidenceError::Invalid("verified gripper mismatch"));
        }
        if conclusion == VerificationConclusion::OutcomeMismatch && mismatch.is_none() {
            return Err(EvidenceError::Invalid("missing gripper mismatch"));
        }
        if let Some(mismatch) = mismatch {
            if mismatch.width().is_some() != target_width_millimetres.is_some() {
                return Err(EvidenceError::Invalid("gripper mismatch width"));
            }
        }
        Ok(Self {
            conclusion,
            force_error_newtons,
            mismatch,
            observed,
            target_width_millimetres,
            verified_at,
            velocity_millimetres_per_second,
            width_error_millimetres,
        })
    }

    /// Returns the terminal verification conclusion.
    #[must_use]
    pub const fn conclusion(self) -> VerificationConclusion {
        self.conclusion
    }

    /// Returns the observed gripper state.
    #[must_use]
    pub const fn observed(self) -> GripperObservation {
        self.observed
    }

    /// Returns the optional target width.
    #[must_use]
    pub const fn target_width_millimetres(self) -> Option<f64> {
        self.target_width_millimetres
    }

    /// Returns the optional width error.
    #[must_use]
    pub const fn width_error_millimetres(self) -> Option<f64> {
        self.width_error_millimetres
    }

    /// Returns the optional excess-force error.
    #[must_use]
    pub const fn force_error_newtons(self) -> Option<f64> {
        self.force_error_newtons
    }

    /// Returns the terminal jaw velocity.
    #[must_use]
    pub const fn velocity_millimetres_per_second(self) -> f64 {
        self.velocity_millimetres_per_second
    }

    /// Returns the optional mismatch detail.
    #[must_use]
    pub const fn mismatch(self) -> Option<GripperMismatchEvidence> {
        self.mismatch
    }
}

impl VerificationEvidence for VerifiedGripperEvidence {
    fn verified_at(&self) -> Timestamp {
        self.verified_at
    }

    fn conclusion(&self) -> VerificationConclusion {
        self.conclusion
    }
}

/// Fully validated successful or coherently mismatched gripper receipt.
pub type VerifiedGripperReceipt = ExecutionReceipt<GripperObservation, VerifiedGripperEvidence>;

/// Encodes a validated gripper receipt.
#[must_use]
pub fn encode_verified_gripper_receipt(
    receipt: &VerifiedGripperReceipt,
) -> wire::VerifiedGripperReceipt {
    let verification = *receipt.verification();
    wire::VerifiedGripperReceipt {
        action_evidence: Some(encode_permitted(&receipt.action_evidence())),
        acknowledgement: Some(encode_ack(receipt.acknowledgement())),
        observation: Some(encode_gripper_observation(*receipt.observation())),
        verified_observation: Some(encode_gripper_observation(verification.observed())),
        target_width_millimetres: verification.target_width_millimetres(),
        width_error_millimetres: verification.width_error_millimetres(),
        force_error_newtons: verification.force_error_newtons(),
        velocity_millimetres_per_second: verification.velocity_millimetres_per_second(),
        mismatch: verification.mismatch().map(encode_gripper_mismatch),
        conclusion: encode_conclusion(verification.conclusion()) as i32,
        verified_at: Some(crate::evidence::timestamp(verification.verified_at())),
        recorded_at: Some(crate::evidence::timestamp(receipt.recorded_at())),
    }
}

/// Decodes and causally validates a gripper receipt.
///
/// # Errors
///
/// Rejects missing or malformed identifiers, timestamps, observations,
/// permit evidence, verification metrics, and receipt causal relationships.
pub fn decode_verified_gripper_receipt(
    value: wire::VerifiedGripperReceipt,
) -> Result<VerifiedGripperReceipt, EvidenceError> {
    let action = decode_permitted(required(value.action_evidence, "action evidence")?)?;
    let acknowledgement = decode_ack(required(value.acknowledgement, "acknowledgement")?)?;
    let observation = decode_gripper_observation(required(value.observation, "observation")?)?;
    let verified_observation = decode_gripper_observation(required(
        value.verified_observation,
        "verified observation",
    )?)?;
    if verified_observation != observation {
        return Err(EvidenceError::Invalid("gripper verified observation"));
    }
    let verification = VerifiedGripperEvidence::new(
        observation,
        value.target_width_millimetres,
        value.width_error_millimetres,
        value.force_error_newtons,
        value.velocity_millimetres_per_second,
        value.mismatch.map(decode_gripper_mismatch).transpose()?,
        decode_conclusion(value.conclusion)?,
        decode_timestamp(required(value.verified_at, "verified_at")?)?,
    )?;
    ExecutionReceipt::new(
        action,
        acknowledgement,
        observation,
        verification,
        decode_timestamp(required(value.recorded_at, "recorded_at")?)?,
    )
    .map_err(|_| EvidenceError::Invalid("verified gripper receipt"))
}

pub(crate) fn encode_gripper_observation(value: GripperObservation) -> wire::GripperObservation {
    wire::GripperObservation {
        device_id: value.device_id().as_u128().to_be_bytes().to_vec(),
        observed_at: Some(crate::evidence::timestamp(value.observed_at())),
        width_millimetres: value.width().millimetres(),
        force_newtons: value.force().newtons(),
        velocity_millimetres_per_second: value.velocity().millimetres_per_second(),
        contact: value.contact(),
    }
}

pub(crate) fn decode_gripper_observation(
    value: wire::GripperObservation,
) -> Result<GripperObservation, EvidenceError> {
    let device_id = u128::from_be_bytes(
        value
            .device_id
            .as_slice()
            .try_into()
            .map_err(|_| EvidenceError::Invalid("gripper observation device id"))?,
    );
    if device_id == 0 {
        return Err(EvidenceError::Invalid("gripper observation device id"));
    }
    Ok(GripperObservation::new(
        DeviceId::from_u128(device_id),
        crate::evidence::decode_timestamp(required(
            value.observed_at,
            "gripper observation observed_at",
        )?)?,
        GripperWidth::new(value.width_millimetres)
            .map_err(|_| EvidenceError::Invalid("gripper observation width"))?,
        GripperForce::new(value.force_newtons)
            .map_err(|_| EvidenceError::Invalid("gripper observation force"))?,
        GripperVelocity::new(value.velocity_millimetres_per_second)
            .map_err(|_| EvidenceError::Invalid("gripper observation velocity"))?,
        value.contact,
    ))
}

fn encode_gripper_bound_status(value: GripperBoundStatus) -> wire::GripperBoundStatus {
    match value {
        GripperBoundStatus::WithinTolerance => wire::GripperBoundStatus::WithinTolerance,
        GripperBoundStatus::Exceeded => wire::GripperBoundStatus::Exceeded,
    }
}

fn decode_gripper_bound_status(value: i32) -> Result<GripperBoundStatus, EvidenceError> {
    match wire::GripperBoundStatus::try_from(value)
        .map_err(|_| EvidenceError::Invalid("gripper bound status"))?
    {
        wire::GripperBoundStatus::WithinTolerance => Ok(GripperBoundStatus::WithinTolerance),
        wire::GripperBoundStatus::Exceeded => Ok(GripperBoundStatus::Exceeded),
        wire::GripperBoundStatus::Unspecified => {
            Err(EvidenceError::Invalid("gripper bound status"))
        }
    }
}

fn encode_gripper_mismatch(value: GripperMismatchEvidence) -> wire::GripperMismatch {
    wire::GripperMismatch {
        force: encode_gripper_bound_status(value.force()) as i32,
        velocity: encode_gripper_bound_status(value.velocity()) as i32,
        width: value
            .width()
            .map(|status| encode_gripper_bound_status(status) as i32),
    }
}

fn decode_gripper_mismatch(
    value: wire::GripperMismatch,
) -> Result<GripperMismatchEvidence, EvidenceError> {
    Ok(GripperMismatchEvidence::new(
        decode_gripper_bound_status(value.force)?,
        decode_gripper_bound_status(value.velocity)?,
        value.width.map(decode_gripper_bound_status).transpose()?,
    ))
}
