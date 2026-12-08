//! Operator-selected local history bridge; no runtime, device, socket or credential ownership.
use super::Result;
use kinetra_core::{MemorySearchTerms, RobotId};
use kinetra_openai::LearningMemoryBinding;
use kinetra_protocol::LearningSimCommand;
use std::{
    ffi::OsString,
    path::PathBuf,
    time::{Duration, Instant},
};
use tokio::{
    io::BufReader,
    process::{ChildStdin, ChildStdout},
};
pub(super) struct Config {
    directory: PathBuf,
    robot: RobotId,
}
impl Config {
    pub(super) fn take(args: &mut Vec<OsString>) -> Result<Option<Self>> {
        let path = args.iter().position(|v| v == "--memory-repository");
        let robot = args.iter().position(|v| v == "--context-robot");
        if path.is_none() && robot.is_none() {
            return Ok(None);
        }
        let index = path.ok_or("learning Memory requires paired repository and robot")?;
        let directory = PathBuf::from(args.get(index + 1).ok_or("missing repository")?);
        if !directory.is_absolute()
            || directory.canonicalize()? != directory
            || !std::fs::symlink_metadata(&directory)?.is_dir()
        {
            return Err("existing canonical learning repository required".into());
        }
        args.drain(index..=index + 1);
        let index = args
            .iter()
            .position(|v| v == "--context-robot")
            .ok_or("missing context robot")?;
        let text = args
            .get(index + 1)
            .and_then(|v| v.to_str())
            .ok_or("missing logical robot")?;
        if text.len() != 32
            || !text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("canonical robot required".into());
        }
        let robot = RobotId::new(u128::from_str_radix(text, 16)?)?;
        args.drain(index..=index + 1);
        if args
            .iter()
            .any(|v| v == "--memory-repository" || v == "--context-robot")
        {
            return Err("learning Memory options must be unique".into());
        }
        Ok(Some(Self { directory, robot }))
    }
    pub(super) fn configure(&self, command: &mut tokio::process::Command) {
        command
            .arg("--memory-repository")
            .arg(&self.directory)
            .arg("--context-robot")
            .arg(format!("{:032x}", self.robot.get()));
    }
    pub(super) fn bind(&self, bootstrap: &str) -> Result<LearningMemoryBinding> {
        Ok(LearningMemoryBinding::from_bootstrap(
            bootstrap, self.robot,
        )?)
    }
}
pub(super) async fn read(
    binding: &mut LearningMemoryBinding,
    terms: &MemorySearchTerms,
    input: &mut ChildStdin,
    output: &mut BufReader<ChildStdout>,
    deadline: Instant,
) -> Result<serde_json::Value> {
    let (_, projection) = read_original(binding, terms, input, output, deadline).await?;
    Ok(serde_json::from_str(&projection)?)
}
pub(super) async fn read_original(
    binding: &mut LearningMemoryBinding,
    terms: &MemorySearchTerms,
    input: &mut ChildStdin,
    output: &mut BufReader<ChildStdout>,
    deadline: Instant,
) -> Result<(String, String)> {
    let original = Instant::now()
        .checked_add(Duration::from_millis(100))
        .ok_or("read deadline overflow")?
        .min(deadline);
    let raw = super::context::call_raw(
        input,
        output,
        LearningSimCommand::Memory {
            query: terms.as_str().into(),
        },
        original,
    )
    .await?;
    let projection = binding.project_compact(&raw, terms)?;
    if Instant::now() >= original {
        return Err("learning Memory original read roundtrip expired".into());
    }
    Ok((raw, projection))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn args(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }
    #[test]
    fn learning_memory_config_remains_operator_selected_paired_and_unique() {
        for values in [
            vec!["--memory-repository"],
            vec!["--context-robot", "0000000000000000000000000000004d"],
            vec![
                "--memory-repository",
                "relative",
                "--context-robot",
                "0000000000000000000000000000004d",
            ],
            vec!["--memory-repository", "/tmp", "--context-robot", "0"],
            vec![
                "--memory-repository",
                "/tmp",
                "--context-robot",
                "0000000000000000000000000000004d",
                "--context-robot",
                "0000000000000000000000000000004d",
            ],
        ] {
            assert!(Config::take(&mut args(&values)).is_err());
        }
        assert!(
            Config::take(&mut args(&["worker", "openai", "model"]))
                .expect("optional")
                .is_none()
        );
    }
    #[test]
    fn learning_memory_bridge_original_roundtrip_timeout_never_produces_projection() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        runtime.block_on(async {
            let mut binding=LearningMemoryBinding::from_bootstrap(include_str!("../../kinetra-openai/src/learning_memory_bootstrap.json"),RobotId::new(77).expect("robot")).expect("controlled binding");
            let mut child=tokio::process::Command::new("/bin/sh").args(["-c","read -r ignored; exec sleep 1"]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).kill_on_drop(true).spawn().expect("delayed transport fixture");
            let mut input=child.stdin.take().expect("input");let mut output=BufReader::new(child.stdout.take().expect("output"));
            let start=Instant::now();assert!(read(&mut binding,&MemorySearchTerms::new("World").expect("terms"),&mut input,&mut output,Instant::now()+Duration::from_secs(5)).await.is_err());assert!(start.elapsed()<Duration::from_secs(1));
            child.kill().await.expect("kill fixture");child.wait().await.expect("reaped");
            assert!(binding.project(include_str!("../../kinetra-openai/src/learning_memory_first.json"),&MemorySearchTerms::new("World").expect("terms")).is_ok());
            println!("learning_memory_bridge_deadline original_roundtrip_100ms=true delayed_reply=refused no_projection=true counters_not_advanced=true fixture_reaped=true provider=none");
        });
    }
}
