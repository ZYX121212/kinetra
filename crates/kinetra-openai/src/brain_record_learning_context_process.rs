//! Bounded actual learning Worker process fixture; no provider or actuation handle.
use super::{Duration, LearningSimCommand, PathBuf};
use kinetra_protocol::encode_learning_sim_command;
use std::process::Stdio;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
};
pub(super) struct Worker {
    pub(super) child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    pub(super) bootstrap: String,
}
impl Worker {
    pub(super) async fn open() -> Self {
        Self::open_in(None).await
    }
    pub(super) async fn open_in(repository: Option<&std::path::Path>) -> Self {
        let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),
            PathBuf::from,
        );
        let mut command = Command::new(target.join("debug/kinetra-worker"));
        command.arg("--learning-sim-session");
        if let Some(repository) = repository {
            command
                .arg("--memory-repository")
                .arg(repository)
                .args(["--context-robot", "0000000000000000000000000000004d"]);
        }
        let mut child = command
            .env_remove("OPENAI_API_KEY")
            .env_remove("DEEPSEEK_API_KEY")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .expect("actual learning Worker");
        let input = child.stdin.take().expect("stdin");
        let output = BufReader::new(child.stdout.take().expect("stdout"));
        let mut worker = Self {
            child,
            input,
            output,
            bootstrap: String::new(),
        };
        worker.bootstrap = worker.read().await;
        worker
    }
    async fn read(&mut self) -> String {
        let mut line = String::new();
        let mut bounded = (&mut self.output).take(
            u64::try_from(kinetra_protocol::MAX_LEARNING_CONTEXT_REPLY_BYTES + 2)
                .expect("finite reply ceiling"),
        );
        let count = tokio::time::timeout(Duration::from_secs(5), bounded.read_line(&mut line))
            .await
            .expect("bounded original read")
            .expect("line");
        assert!(
            count > 0
                && count <= kinetra_protocol::MAX_LEARNING_CONTEXT_REPLY_BYTES + 1
                && line.ends_with('\n')
        );
        line
    }
    pub(super) async fn call(&mut self, command: LearningSimCommand) -> String {
        self.input
            .write_all(
                format!(
                    "{}\n",
                    encode_learning_sim_command(command).expect("typed input")
                )
                .as_bytes(),
            )
            .await
            .expect("send");
        self.input.flush().await.expect("flush");
        self.read().await
    }
}
