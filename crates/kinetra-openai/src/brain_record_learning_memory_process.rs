//! Actual bounded learning-process fixture; no provider or actuator integration.
use super::*;
pub(super) struct Worker {
    pub(super) child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    pub(super) bootstrap: String,
}
fn binary() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),
            PathBuf::from,
        )
        .join("debug/kinetra-worker")
}
pub(super) fn private(path: &std::path::Path, bytes: &[u8]) {
    std::fs::write(path, bytes).expect("fixture");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).expect("private");
}
pub(super) async fn repository(path: &std::path::Path) {
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(path)
        .expect("private warehouse");
    let canonical = path.canonicalize().expect("canonical operator path");
    let path = canonical.as_path();
    let scope = MemoryScope::new(
        kinetra_core::PrincipalId::from_u128(3),
        RobotId::new(77).expect("robot"),
    )
    .expect("scope");
    private(
        &path.join("memory.archive"),
        &kinetra_protocol::MemoryArchive::new(
            MemorySnapshot::new(scope, MemoryRevision::FIRST, &[], &[]).expect("empty fixture"),
        )
        .encode()
        .expect("archive"),
    );
    let inputs = path.join("inputs");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&inputs)
        .expect("private inputs");
    private(&inputs.join("binding.pb"), ASSOCIATION);
    private(&inputs.join("episode.pb"), EPISODE);
    let result = Command::new(binary())
        .arg("--memory-publish-stopped")
        .arg(path)
        .args([
            "00000000000000000000000000000003",
            "0000000000000000000000000000004d",
            "1",
        ])
        .arg(inputs.join("binding.pb"))
        .arg(inputs.join("episode.pb"))
        .args([
            "0000000000000000b54eb2377ac8f66a",
            "00000000000018deb54eb2377ac8f66a",
            "000000000438ad25cf21320e86ad02c0",
        ])
        .env_remove("OPENAI_API_KEY")
        .env_remove("DEEPSEEK_API_KEY")
        .output()
        .await
        .expect("actual trusted publication");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
impl Worker {
    pub(super) async fn open(repository: &std::path::Path) -> Self {
        let mut child = Command::new(binary())
            .arg("--learning-sim-session")
            .arg("--memory-repository")
            .arg(repository)
            .args(["--context-robot", "0000000000000000000000000000004d"])
            .env_remove("OPENAI_API_KEY")
            .env_remove("DEEPSEEK_API_KEY")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .expect("actual prebuilt learning Worker");
        let input = child.stdin.take().expect("input");
        let output = BufReader::new(child.stdout.take().expect("output"));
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
        let count = tokio::time::timeout(Duration::from_secs(5), self.output.read_line(&mut line))
            .await
            .expect("bounded read")
            .expect("line");
        assert!(count > 0 && count <= 16384);
        line.trim_end_matches('\n').into()
    }
    pub(super) async fn call(&mut self, command: kinetra_protocol::LearningSimCommand) -> String {
        let line = kinetra_protocol::encode_learning_sim_command(command).expect("typed frame");
        self.input
            .write_all(format!("{line}\n").as_bytes())
            .await
            .expect("input");
        self.input.flush().await.expect("flush");
        self.read().await
    }
}
