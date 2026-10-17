#[cfg(feature = "qualification-fault-injection")]
pub(crate) fn after_control_cycle(completed_control_cycles: u64) {
    if completed_control_cycles == 4 {
        mujoco_rs::wrappers::log_error("Kinetra qualification-only native fatal injection");
    }
}

#[cfg(not(feature = "qualification-fault-injection"))]
pub(crate) const fn after_control_cycle(_completed_control_cycles: u64) {}
