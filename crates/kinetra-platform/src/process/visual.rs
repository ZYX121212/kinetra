//! Explicit frozen-file visual simulation launch, outside actuator control.
use super::{ProcessConfig, SpawnError, WorldPreparedEvidence};
use kinetra_core::{ClockId, RuntimeGenerationId};
use kinetra_protocol::{
    CalibrationSourceArchive, VisualReplayTrustData, WorldSourceArchive, read_visual_replay_trust,
};
use std::{
    fs::File,
    path::{Path, PathBuf},
};

#[path = "visual_agent.rs"]
mod agent;
pub use agent::VisualAgentDiscovery;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VisualMode {
    Internal,
    Agent,
}

/// Immutable five-path bootstrap for the reviewed finite visual simulation role.
/// The model stays in the child. This configuration grants no device access and
/// does not authenticate files, prove native inference, or extend source validity.
#[derive(Debug, Clone)]
pub struct VisualSimulationLaunch {
    paths: [PathBuf; 5],
    template: VisualReplayTrustData,
    mode: VisualMode,
}
impl VisualSimulationLaunch {
    /// Validates absolute existing trust/library/model/RGB files and a new archive
    /// directory under an existing canonical parent. Reads bounded independent
    /// trust before spawn; all five literal paths together are limited to 8 KiB.
    /// # Errors
    /// Rejects relative/non-UTF-8 paths, missing files, existing output, invalid
    /// bounded trust and oversized arguments. Never loads the native library.
    pub fn new(
        trust: &Path,
        library: &Path,
        model: &Path,
        rgb: &Path,
        recording: &Path,
    ) -> Result<Self, SpawnError> {
        let mut paths = [trust, library, model, rgb, recording].map(Path::to_path_buf);
        if paths
            .iter()
            .any(|p| !p.is_absolute() || p.to_str().is_none())
        {
            return Err(SpawnError::VisualConfiguration);
        }
        for path in &mut paths[..4] {
            *path = path.canonicalize().map_err(SpawnError::VisualIo)?;
            if !path.is_file() {
                return Err(SpawnError::VisualConfiguration);
            }
        }
        let name = recording
            .file_name()
            .ok_or(SpawnError::VisualConfiguration)?;
        let parent = recording
            .parent()
            .ok_or(SpawnError::VisualConfiguration)?
            .canonicalize()
            .map_err(SpawnError::VisualIo)?;
        paths[4] = parent.join(name);
        if !parent.is_dir() || paths[4].symlink_metadata().is_ok() {
            return Err(SpawnError::VisualConfiguration);
        }
        let mut bytes = 0_usize;
        for p in &paths {
            bytes = bytes.saturating_add(p.to_str().ok_or(SpawnError::VisualConfiguration)?.len());
        }
        if bytes > 8192 {
            return Err(SpawnError::VisualConfiguration);
        }
        let template =
            read_visual_replay_trust(&mut File::open(&paths[0]).map_err(SpawnError::VisualIo)?)
                .map_err(|_| SpawnError::VisualConfiguration)?;
        Ok(Self {
            paths,
            template,
            mode: VisualMode::Internal,
        })
    }
    /// Configures the finite public Agent variant of the same visual launch.
    /// Discovery and World response are bounded metadata; the child still owns
    /// the model and sole device. No domain or authentication rule moves here.
    /// # Errors
    /// Uses the same independent path/template validation as [`Self::new`].
    pub fn new_agent(
        trust: &Path,
        library: &Path,
        model: &Path,
        rgb: &Path,
        recording: &Path,
    ) -> Result<Self, SpawnError> {
        let mut launch = Self::new(trust, library, model, rgb, recording)?;
        launch.mode = VisualMode::Agent;
        Ok(launch)
    }

    pub(super) fn validate_scope(
        &self,
        config: &ProcessConfig,
        generation: RuntimeGenerationId,
    ) -> Result<(), SpawnError> {
        if config.runtime_id != self.template.runtime
            || generation == self.template.generation
            || config.manifest.role() != self.role()
            || config.manifest.invocation_budget() != 1
            || config.manifest.event_capacity() != 4096
        {
            return Err(SpawnError::VisualConfiguration);
        }
        Ok(())
    }
    pub(super) fn configure(
        &self,
        command: &mut std::process::Command,
        socket: &Path,
        generation: RuntimeGenerationId,
    ) {
        command
            .arg(match self.mode {
                VisualMode::Internal => "--vision-sim-session-stream",
                VisualMode::Agent => "--vision-agent-sim",
            })
            .args(&self.paths)
            .arg(socket)
            .arg(format!("{:032x}", generation.as_u128()));
    }
    pub(super) fn prepare(
        &self,
        clock: ClockId,
        generation: RuntimeGenerationId,
    ) -> Result<PreparedVisualLaunch, SpawnError> {
        let root = &self.paths[4];
        let trust = read_visual_replay_trust(
            &mut File::open(root.join("simulation.pb")).map_err(SpawnError::VisualIo)?,
        )
        .map_err(|_| SpawnError::VisualConfiguration)?;
        let source = WorldSourceArchive::<3>::read_from(
            &mut File::open(root.join("world-source.pb")).map_err(SpawnError::VisualIo)?,
        )
        .map_err(|_| SpawnError::VisualConfiguration)?;
        let calibration = CalibrationSourceArchive::<1>::read_from(
            &mut File::open(root.join("calibration-source.pb")).map_err(SpawnError::VisualIo)?,
            self.template.owner,
        )
        .map_err(|_| SpawnError::VisualConfiguration)?;
        let prepared = WorldPreparedEvidence::from_simulation_launch(
            self.template,
            trust,
            clock,
            generation,
            &source,
            &calibration,
        )
        .map_err(SpawnError::VisualEvidence)?;
        let source_until = prepared.publication().selection().record().valid_until();
        let calibration_until = trust.visual.calibration.spec().valid_until;
        let semantic_until = if source_until.as_nanos() < calibration_until.as_nanos() {
            source_until
        } else {
            calibration_until
        };
        Ok(PreparedVisualLaunch {
            root: root.clone(),
            prepared,
            semantic_until,
            agent: None,
        })
    }
}
pub(super) struct PreparedVisualLaunch {
    pub(super) root: PathBuf,
    pub(super) prepared: WorldPreparedEvidence,
    pub(super) semantic_until: kinetra_core::Timestamp,
    pub(super) agent: Option<std::sync::Arc<VisualAgentDiscovery>>,
}
