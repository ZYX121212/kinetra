use std::{
    error::Error,
    fmt,
    path::{Path, PathBuf},
    time::Duration,
};

use kinetra_core::RuntimeId;
use kinetra_protocol::{CapabilityDigest, HandshakeManifest};

/// Conservative cross-Unix maximum for a private filesystem socket path.
pub const MAX_SOCKET_PATH_BYTES: usize = 100;

/// Bounded, explicitly configured child arguments, separate from session identity.
///
/// Only flag/value pairs are accepted. No shell or inherited environment is used.
/// The caller must separately pin the worker's expected manifest; these arguments
/// are launch configuration, not authenticated capability or policy evidence.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkerArguments(Vec<String>);

impl WorkerArguments {
    /// Validates at most eight unique flag/value pairs and 8 KiB of total text.
    ///
    /// # Errors
    /// Rejects reserved session flags, duplicates, malformed flags, empty/NUL
    /// values, more than eight pairs or more than 8 KiB before cloning inputs.
    pub fn new(pairs: &[(&str, &str)]) -> Result<Self, ProcessConfigError> {
        if pairs.len() > 8 {
            return Err(ProcessConfigError::WorkerArguments);
        }
        let mut bytes = 0_usize;
        for (index, (flag, value)) in pairs.iter().enumerate() {
            bytes = bytes.saturating_add(flag.len()).saturating_add(value.len());
            if bytes > 8192
                || !flag.starts_with("--")
                || flag.len() <= 2
                || !flag[2..]
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte == b'-')
                || matches!(*flag, "--socket" | "--runtime-id" | "--generation-id")
                || value.is_empty()
                || value.contains('\0')
                || pairs[..index].iter().any(|(previous, _)| previous == flag)
            {
                return Err(ProcessConfigError::WorkerArguments);
            }
        }
        Ok(Self(
            pairs
                .iter()
                .flat_map(|(flag, value)| [(*flag).to_owned(), (*value).to_owned()])
                .collect(),
        ))
    }

    pub(super) fn values(&self) -> &[String] {
        &self.0
    }
}

/// Validated private Unix socket path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SocketPath(PathBuf);

impl SocketPath {
    /// Validates a fully resolved socket path before bind.
    ///
    /// # Errors
    ///
    /// Rejects relative, non-UTF-8, or overlong paths.
    pub fn new(path: PathBuf) -> Result<Self, ProcessConfigError> {
        if !path.is_absolute() {
            return Err(ProcessConfigError::RelativeSocketPath);
        }
        let text = path.to_str().ok_or(ProcessConfigError::NonUtf8SocketPath)?;
        if text.len() > MAX_SOCKET_PATH_BYTES {
            return Err(ProcessConfigError::SocketPathTooLong(text.len()));
        }
        Ok(Self(path))
    }

    /// Returns the validated filesystem path.
    #[must_use]
    pub fn as_path(&self) -> &Path {
        &self.0
    }
}

/// Child diagnostic-output policy declared before spawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticMode {
    /// Control-qualified mode: stdout and stderr are disconnected to null.
    Null,
    /// Development-only bounded capture with one byte cap per stream.
    Bounded {
        /// Requested tail bytes independently for stdout and stderr, capped at 64 KiB.
        /// Excess bytes are discarded and counted; zero retains no content.
        bytes_per_stream: usize,
    },
}

/// Validated immutable configuration for one worker spawn.
#[derive(Debug, Clone)]
pub struct ProcessConfig {
    /// Canonical absolute worker executable.
    pub executable: PathBuf,
    /// Explicit canonical child working directory.
    pub working_directory: PathBuf,
    /// Existing parent-owned directory under which a generation directory is created.
    pub runtime_root: PathBuf,
    /// Stable configured runtime identity.
    pub runtime_id: RuntimeId,
    /// Canonical handshake manifest.
    pub manifest: HandshakeManifest,
    /// Parent-configured identity of the exact capability set expected from the worker.
    pub expected_capability_digest: CapabilityDigest,
    /// Maximum time to establish and validate the handshake.
    pub handshake_timeout: Duration,
    /// Maximum graceful drain time before forced termination.
    pub shutdown_timeout: Duration,
    /// Explicit diagnostic policy.
    pub diagnostics: DiagnosticMode,
}

impl ProcessConfig {
    /// Canonicalizes paths and validates bounded deadlines before spawn.
    ///
    /// # Errors
    ///
    /// Returns a typed path or deadline error and never spawns a child.
    pub fn validate(mut self) -> Result<Self, ProcessConfigError> {
        self.executable = self
            .executable
            .canonicalize()
            .map_err(ProcessConfigError::Executable)?;
        if !self.executable.is_file() {
            return Err(ProcessConfigError::ExecutableNotFile);
        }
        self.working_directory = self
            .working_directory
            .canonicalize()
            .map_err(ProcessConfigError::WorkingDirectory)?;
        if !self.working_directory.is_dir() {
            return Err(ProcessConfigError::WorkingDirectoryNotDirectory);
        }
        self.runtime_root = self
            .runtime_root
            .canonicalize()
            .map_err(ProcessConfigError::RuntimeRoot)?;
        if !self.runtime_root.is_dir() {
            return Err(ProcessConfigError::RuntimeRootNotDirectory);
        }
        if self.handshake_timeout.is_zero() || self.shutdown_timeout.is_zero() {
            return Err(ProcessConfigError::ZeroDeadline);
        }
        if let DiagnosticMode::Bounded {
            bytes_per_stream: 0,
        } = self.diagnostics
        {
            return Err(ProcessConfigError::ZeroDiagnosticCapacity);
        }
        Ok(self)
    }
}

/// Invalid process configuration discovered before spawn.
#[derive(Debug)]
pub enum ProcessConfigError {
    /// Explicit child arguments violated the bounded flag/value contract.
    WorkerArguments,
    /// Worker executable could not be canonicalized.
    Executable(std::io::Error),
    /// Canonical executable is not a regular file.
    ExecutableNotFile,
    /// Working directory could not be canonicalized.
    WorkingDirectory(std::io::Error),
    /// Canonical working directory is not a directory.
    WorkingDirectoryNotDirectory,
    /// Runtime root could not be canonicalized.
    RuntimeRoot(std::io::Error),
    /// Canonical runtime root is not a directory.
    RuntimeRootNotDirectory,
    /// Socket path was not absolute.
    RelativeSocketPath,
    /// Socket path was not UTF-8 and cannot be passed as a typed argument.
    NonUtf8SocketPath,
    /// Socket path exceeded the conservative supported byte length.
    SocketPathTooLong(usize),
    /// A configured deadline was zero.
    ZeroDeadline,
    /// Development capture had no storage capacity.
    ZeroDiagnosticCapacity,
}

impl fmt::Display for ProcessConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid worker process configuration: {self:?}")
    }
}

impl Error for ProcessConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_arguments_keep_values_literal_and_protect_session_identity() {
        let arguments = WorkerArguments::new(&[("--model-runtime", "/tmp/a b;$(literal)")])
            .expect("literal value");
        assert_eq!(
            arguments.values(),
            &["--model-runtime", "/tmp/a b;$(literal)"]
        );
        for pairs in [
            vec![("--socket", "/tmp/other")],
            vec![("--runtime-id", "1")],
            vec![("--generation-id", "2")],
            vec![("--model", "a"), ("--model", "b")],
            vec![("--model=x", "a")],
            vec![("model", "a")],
            vec![("--é", "a")],
            vec![("--model", "")],
            vec![("--model", "a\0b")],
        ] {
            assert!(matches!(
                WorkerArguments::new(&pairs),
                Err(ProcessConfigError::WorkerArguments)
            ));
        }
    }

    #[test]
    fn worker_argument_storage_is_bounded_before_copying() {
        let exact = "a".repeat(8192 - "--model".len());
        assert!(WorkerArguments::new(&[("--model", &exact)]).is_ok());
        assert!(WorkerArguments::new(&[("--model", &(exact + "a"))]).is_err());
        assert!(WorkerArguments::new(&[("--model", "x"); 9]).is_err());
        assert!(WorkerArguments::default().values().is_empty());
    }

    fn fixture_config(executable: PathBuf) -> ProcessConfig {
        ProcessConfig {
            executable,
            working_directory: std::env::current_dir().expect("current directory"),
            runtime_root: std::env::temp_dir(),
            runtime_id: RuntimeId::new(1).expect("non-zero runtime"),
            manifest: HandshakeManifest::new("fixture", "0.4.0", 1, 1, 1)
                .expect("bounded manifest"),
            expected_capability_digest: CapabilityDigest::from_bytes([3; 32]),
            handshake_timeout: Duration::from_secs(1),
            shutdown_timeout: Duration::from_secs(1),
            diagnostics: DiagnosticMode::Null,
        }
    }

    #[test]
    fn socket_path_bound_is_exact() {
        let exact = PathBuf::from(format!("/{}", "a".repeat(MAX_SOCKET_PATH_BYTES - 1)));
        assert!(SocketPath::new(exact).is_ok());
        let oversized = PathBuf::from(format!("/{}", "a".repeat(MAX_SOCKET_PATH_BYTES)));
        assert!(matches!(
            SocketPath::new(oversized),
            Err(ProcessConfigError::SocketPathTooLong(length)) if length == MAX_SOCKET_PATH_BYTES + 1
        ));
    }

    #[test]
    fn missing_executable_is_rejected_before_other_spawn_configuration() {
        let missing =
            std::env::temp_dir().join(format!("kinetra-missing-worker-{}", std::process::id()));
        assert!(matches!(
            fixture_config(missing).validate(),
            Err(ProcessConfigError::Executable(error))
                if error.kind() == std::io::ErrorKind::NotFound
        ));
    }

    #[test]
    fn executable_directory_is_not_accepted_as_a_worker_file() {
        assert!(matches!(
            fixture_config(std::env::temp_dir()).validate(),
            Err(ProcessConfigError::ExecutableNotFile)
        ));
    }

    #[test]
    fn working_directory_file_is_rejected_before_spawn() {
        let executable = std::env::current_exe().expect("test executable path");
        let mut config = fixture_config(executable.clone());
        config.working_directory = executable;

        assert!(matches!(
            config.validate(),
            Err(ProcessConfigError::WorkingDirectoryNotDirectory)
        ));
    }

    #[test]
    fn runtime_root_file_is_rejected_before_endpoint_creation() {
        let executable = std::env::current_exe().expect("test executable path");
        let mut config = fixture_config(executable.clone());
        config.runtime_root = executable;

        assert!(matches!(
            config.validate(),
            Err(ProcessConfigError::RuntimeRootNotDirectory)
        ));
    }
}
