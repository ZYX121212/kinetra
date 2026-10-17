//! Manager-owned receipt handoff state; no transport or file dependencies.

use kinetra_core::{
    ModelDeploymentReceipt, ModelDeploymentReceiptSink, ModelDeploymentRecordingError,
    ModelDeploymentRecordingStatus,
};
use std::fmt;

#[derive(Default)]
pub(super) struct DeploymentRecording {
    sink: Option<Box<dyn ModelDeploymentReceiptSink>>,
    failure: Option<ModelDeploymentRecordingError>,
    closed: bool,
}
impl fmt::Debug for DeploymentRecording {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeploymentRecording")
            .field("status", &self.status())
            .finish()
    }
}
impl DeploymentRecording {
    pub(super) fn new(sink: Box<dyn ModelDeploymentReceiptSink>) -> Self {
        Self {
            sink: Some(sink),
            ..Self::default()
        }
    }
    pub(super) fn status(&self) -> ModelDeploymentRecordingStatus {
        if let Some(error) = self.failure {
            ModelDeploymentRecordingStatus::Failed(error)
        } else if self.sink.as_ref().is_some_and(|sink| sink.is_failed()) {
            ModelDeploymentRecordingStatus::Failed(ModelDeploymentRecordingError::Closed)
        } else if self.closed {
            ModelDeploymentRecordingStatus::FinishRequested
        } else if self.sink.is_some() {
            ModelDeploymentRecordingStatus::Recording
        } else {
            ModelDeploymentRecordingStatus::Disabled
        }
    }
    pub(super) const fn is_closed(&self) -> bool {
        self.closed
    }
    pub(super) fn record(&mut self, receipt: &ModelDeploymentReceipt, count: u64) {
        if self.failure.is_none() {
            if let Some(sink) = self.sink.as_mut() {
                if let Err(error) = sink.try_record(receipt, count) {
                    self.failure = Some(error);
                }
            }
        }
    }
    pub(super) fn finish(&mut self, count: u64) -> Result<(), ModelDeploymentRecordingError> {
        // Closing is terminal even when sealing fails; no later deployment may
        // make a successfully sealed prefix look like a complete manager history.
        self.closed = true;
        let sink = self
            .sink
            .take()
            .ok_or(ModelDeploymentRecordingError::Closed)?;
        let result = if let Some(error) = self.failure {
            Err(error)
        } else {
            sink.finish(count)
        };
        if let Err(error) = result {
            self.failure = Some(error);
        }
        result
    }
}
