//! Process-isolated fixed-model `MuJoCo` Kinetra worker entrypoint.

pub(crate) const WORKER_ROLE: &str = "fixed-mujoco-worker";

#[allow(
    clippy::collapsible_if,
    clippy::manual_is_multiple_of,
    reason = "shared source preserves the Rust 1.85 deterministic-worker implementation"
)]
mod app;
mod device;
#[allow(
    clippy::collapsible_if,
    reason = "shared source preserves the Rust 1.85 deterministic-worker implementation"
)]
mod evidence_window;
mod mapping;
mod motion;
mod motion_support;
mod qualification;
mod simulation_time;
#[allow(
    clippy::collapsible_if,
    reason = "shared source preserves the Rust 1.85 deterministic-worker implementation"
)]
mod transport;

#[cfg(test)]
mod native_tests;

fn main() {
    if let Err(error) = app::run() {
        eprintln!("{error}");
        std::process::exit(2);
    }
}
