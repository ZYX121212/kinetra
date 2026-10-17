//! Managed-model lifecycle and bounded inference orchestration.

mod deployment;
mod recording;
mod registry;
mod runner;

pub use deployment::{ModelDeploymentManager, ModelDeploymentManagerError};
pub use registry::{ModelRegistry, ModelRegistryCapacity, ModelRegistryError};
pub use runner::{
    HeterogeneousModelRunError, ModelLoadTiming, ModelRunnerError, ModelUnloadTiming,
    MotionInferenceRunner,
};

#[cfg(test)]
mod tests;
