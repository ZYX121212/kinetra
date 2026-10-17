//! Simulation adapters for Kinetra.
//!
//! Simulated devices implement the same domain contracts as real devices.
//! Simulator-specific types must not leak into `kinetra-core`.

mod gripper;
mod joint;
mod mobile_base;

pub use gripper::{SimGripper, SimGripperError};
pub use joint::{SimJoint, SimJointError};
pub use mobile_base::{
    ClockedSimMobileBase, ClockedSimMobileBaseError, SimMobileBase, SimMobileBaseError,
};
