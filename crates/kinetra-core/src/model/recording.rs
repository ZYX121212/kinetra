//! Nonblocking handoff contract for model lifecycle evidence.

use super::{ModelDeploymentReceipt, ModelResourceRequirement};
use crate::ModelId;
use std::{error::Error, fmt};

/// Trusted, single-owner adapter for deployment receipts, never actuator access.
///
/// Implementations must use bounded work and storage, must not wait, perform I/O,
/// allocate, or panic in these methods, and must latch failure after any loss.
/// Construction and destruction belong to a non-control deployment worker.
/// Successful submission means admission only, not durable persistence. The
/// adapter's separately owned completion handle must report final durability.
pub trait ModelDeploymentReceiptSink: Send {
    /// Model identity fixed when the recording segment was created.
    fn model_id(&self) -> ModelId;
    /// Exclusive coordinator identity fixed for the recording segment.
    fn operation_resource(&self) -> ModelResourceRequirement;
    /// Nonblocking observation of latched submission or asynchronous failure.
    fn is_failed(&self) -> bool;
    /// Hands off one receipt and its exact cumulative source count.
    ///
    /// # Errors
    /// Returns a typed failure on loss, capacity exhaustion, or closed admission.
    fn try_record(
        &mut self,
        receipt: &ModelDeploymentReceipt,
        source_count: u64,
    ) -> Result<(), ModelDeploymentRecordingError>;
    /// Consumes admission and requests a seal; success is not a durability ACK.
    ///
    /// # Errors
    /// Rejects prior loss or a final count inconsistent with accepted receipts.
    fn finish(self: Box<Self>, source_count: u64) -> Result<(), ModelDeploymentRecordingError>;
}

/// Receipt handoff failed; this segment must not claim complete recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelDeploymentRecordingError {
    /// The bounded queue was full; the receipt was not overwritten or retried.
    Full,
    /// The segment's finite history capacity was exhausted.
    Capacity,
    /// A cumulative source count skipped, repeated, or omitted a receipt.
    SourceCount,
    /// A prior loss or worker failure prevents admission.
    Closed,
}
impl fmt::Display for ModelDeploymentRecordingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "deployment recording submission failed: {self:?}")
    }
}
impl Error for ModelDeploymentRecordingError {}

/// Manager-side admission status, separate from operation outcome and durability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelDeploymentRecordingStatus {
    /// This manager was constructed without a receipt sink.
    Disabled,
    /// Automatic handoff is enabled; queued receipts may not yet be durable.
    Recording,
    /// Evidence loss was observed; actual model operations remain authoritative.
    Failed(ModelDeploymentRecordingError),
    /// Admission ended; only the adapter's completion handle can prove durability.
    FinishRequested,
}
