//! Explicit, pinned regeneration check for the committed V1 Protobuf DTOs.

use std::{
    env,
    error::Error,
    ffi::{OsStr, OsString},
    fmt, fs, io,
    path::{Path, PathBuf},
    process::Command,
};

const REQUIRED_PROTOC_VERSION: &str = "libprotoc 35.1";
const GENERATED_FILES: [(&str, &str); 4] = [
    ("kinetra.control.v1.rs", "src/wire.rs"),
    ("kinetra.agent.v1.rs", "src/agent_wire.rs"),
    ("kinetra.deployment.v1.rs", "src/deployment_wire.rs"),
    ("kinetra.episode.v1.rs", "src/episode_wire.rs"),
];
const TEMP_DIRECTORY_ATTEMPTS: u8 = 16;

fn main() -> Result<(), GenerationError> {
    let arguments = Arguments::parse(env::args_os().skip(1))?;
    let protoc = validate_protoc(&arguments.protoc)?;
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let proto_root = manifest.join("proto");
    let schemas = [
        proto_root.join("kinetra/control/v1/control.proto"),
        proto_root.join("kinetra/agent/v1/agent.proto"),
    ];
    let output = TemporaryOutput::create()?;

    prost_build::Config::new()
        .protoc_executable(protoc)
        .out_dir(output.path())
        .compile_protos(&schemas, &[&proto_root])
        .map_err(GenerationError::Generate)?;

    prost_build::Config::new()
        .protoc_executable(&arguments.protoc)
        .out_dir(output.path())
        .extern_path(".kinetra.control.v1", "crate::wire")
        .compile_protos(
            &[
                proto_root.join("deployment.proto"),
                proto_root.join("episode.proto"),
            ],
            &[proto_root],
        )
        .map_err(GenerationError::Generate)?;

    for (generated_name, committed_name) in GENERATED_FILES {
        let generated = fs::read(output.path().join(generated_name)).map_err(|error| {
            GenerationError::ReadGenerated {
                path: generated_name,
                error,
            }
        })?;
        let committed_path = manifest.join(committed_name);
        let committed_bytes =
            fs::read(&committed_path).map_err(|error| GenerationError::ReadCommitted {
                path: committed_name,
                error,
            })?;
        if arguments.mode == Mode::Write {
            fs::write(&committed_path, &generated).map_err(|error| {
                GenerationError::WriteCommitted {
                    path: committed_name,
                    error,
                }
            })?;
            println!(
                "updated {} with {REQUIRED_PROTOC_VERSION}",
                committed_path.display()
            );
        } else if generated != committed_bytes {
            return Err(GenerationError::Drift {
                path: committed_name,
                first_difference: first_difference(&generated, &committed_bytes),
                generated_len: generated.len(),
                committed_len: committed_bytes.len(),
            });
        }
    }

    if arguments.mode == Mode::Check {
        println!("verified all committed DTOs byte-for-byte with {REQUIRED_PROTOC_VERSION}");
    }
    Ok(())
}

struct Arguments {
    protoc: PathBuf,
    mode: Mode,
}

impl Arguments {
    fn parse(mut values: impl Iterator<Item = OsString>) -> Result<Self, GenerationError> {
        if values.next().as_deref() != Some(OsStr::new("--protoc")) {
            return Err(GenerationError::Usage);
        }
        let protoc = values.next().ok_or(GenerationError::Usage)?;
        let mode = match values.next() {
            None => Mode::Check,
            Some(value) if value == OsStr::new("--write") && values.next().is_none() => Mode::Write,
            Some(_) => return Err(GenerationError::Usage),
        };
        Ok(Self {
            protoc: PathBuf::from(protoc),
            mode,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Check,
    Write,
}

fn validate_protoc(path: &Path) -> Result<PathBuf, GenerationError> {
    let path = path
        .canonicalize()
        .map_err(GenerationError::CanonicalizeProtoc)?;
    if !path.is_file() {
        return Err(GenerationError::ProtocNotFile(path));
    }
    let output = Command::new(&path)
        .arg("--version")
        .output()
        .map_err(GenerationError::RunProtoc)?;
    let version = String::from_utf8(output.stdout).map_err(GenerationError::VersionEncoding)?;
    if !output.status.success() || version.trim() != REQUIRED_PROTOC_VERSION {
        return Err(GenerationError::WrongVersion {
            expected: REQUIRED_PROTOC_VERSION,
            actual: version.trim().to_owned(),
            status: output.status.code(),
        });
    }
    Ok(path)
}

fn first_difference(generated: &[u8], committed: &[u8]) -> usize {
    generated
        .iter()
        .zip(committed)
        .position(|(left, right)| left != right)
        .unwrap_or_else(|| generated.len().min(committed.len()))
}

struct TemporaryOutput {
    path: PathBuf,
}

impl TemporaryOutput {
    fn create() -> Result<Self, GenerationError> {
        let root = env::temp_dir();
        let process = std::process::id();
        for attempt in 0..TEMP_DIRECTORY_ATTEMPTS {
            let path = root.join(format!("kinetra-protocol-{process}-{attempt}"));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(GenerationError::CreateTemporary(error)),
            }
        }
        Err(GenerationError::TemporaryCollision)
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TemporaryOutput {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[derive(Debug)]
enum GenerationError {
    Usage,
    CanonicalizeProtoc(io::Error),
    ProtocNotFile(PathBuf),
    RunProtoc(io::Error),
    VersionEncoding(std::string::FromUtf8Error),
    WrongVersion {
        expected: &'static str,
        actual: String,
        status: Option<i32>,
    },
    CreateTemporary(io::Error),
    TemporaryCollision,
    Generate(io::Error),
    ReadGenerated {
        path: &'static str,
        error: io::Error,
    },
    ReadCommitted {
        path: &'static str,
        error: io::Error,
    },
    WriteCommitted {
        path: &'static str,
        error: io::Error,
    },
    Drift {
        path: &'static str,
        first_difference: usize,
        generated_len: usize,
        committed_len: usize,
    },
}

impl fmt::Display for GenerationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage => formatter.write_str(
                "usage: cargo run -p kinetra-protocol --example generate -- --protoc /absolute/path/to/protoc [--write]",
            ),
            Self::CanonicalizeProtoc(error) => {
                write!(formatter, "cannot resolve protoc executable: {error}")
            }
            Self::ProtocNotFile(path) => {
                write!(formatter, "protoc path is not a file: {}", path.display())
            }
            Self::RunProtoc(error) => write!(formatter, "cannot run protoc: {error}"),
            Self::VersionEncoding(error) => {
                write!(formatter, "protoc version is not UTF-8: {error}")
            }
            Self::WrongVersion {
                expected,
                actual,
                status,
            } => write!(
                formatter,
                "wrong protoc version: expected {expected:?}, received {actual:?} with status {status:?}"
            ),
            Self::CreateTemporary(error) => {
                write!(formatter, "cannot create temporary output directory: {error}")
            }
            Self::TemporaryCollision => {
                formatter.write_str("cannot reserve a unique temporary output directory")
            }
            Self::Generate(error) => write!(formatter, "Protobuf generation failed: {error}"),
            Self::ReadGenerated { path, error } => {
                write!(formatter, "cannot read generated DTO {path}: {error}")
            }
            Self::ReadCommitted { path, error } => {
                write!(formatter, "cannot read committed DTO {path}: {error}")
            }
            Self::WriteCommitted { path, error } => {
                write!(formatter, "cannot update committed DTO {path}: {error}")
            }
            Self::Drift {
                path,
                first_difference,
                generated_len,
                committed_len,
            } => write!(
                formatter,
                "committed {path} differs at byte {first_difference}; generated length {generated_len}, committed length {committed_len}"
            ),
        }
    }
}

impl Error for GenerationError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_default_to_non_mutating_check() {
        let arguments = Arguments::parse(
            [OsString::from("--protoc"), OsString::from("/tmp/protoc")].into_iter(),
        )
        .expect("exact arguments");
        assert_eq!(arguments.protoc, PathBuf::from("/tmp/protoc"));
        assert_eq!(arguments.mode, Mode::Check);
    }

    #[test]
    fn write_mode_must_be_explicit_and_final() {
        let arguments = Arguments::parse(
            [
                OsString::from("--protoc"),
                OsString::from("/tmp/protoc"),
                OsString::from("--write"),
            ]
            .into_iter(),
        )
        .expect("explicit write arguments");
        assert_eq!(arguments.mode, Mode::Write);
        assert!(Arguments::parse([OsString::from("--write")].into_iter()).is_err());
    }

    #[test]
    fn first_difference_handles_content_and_length_drift() {
        assert_eq!(first_difference(b"abc", b"axc"), 1);
        assert_eq!(first_difference(b"abc", b"abcx"), 3);
        assert_eq!(first_difference(b"abc", b"abc"), 3);
    }
}
