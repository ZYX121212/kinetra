//! Explicit operator-selected local memory composition; no runtime or device dependency.
use super::{Result, call};
use kinetra_core::{MemoryScope, MemorySearchTerms, RobotId, TaskDeclaration};
use std::{ffi::OsString, path::PathBuf, time::Instant};
use tokio::{
    io::BufReader,
    process::{ChildStdin, ChildStdout},
};
#[path = "brain_history.rs"]
pub(super) mod history;
pub(super) use history::{ReadGate, ReadPolicy};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TaskRecording {
    Disabled,
    Declaration,
    Progress,
}
pub(super) struct Config {
    pub(super) directory: PathBuf,
    robot: RobotId,
    policy: ReadPolicy,
    record_task: TaskRecording,
}
impl Config {
    pub(super) fn take(args: &mut Vec<OsString>) -> Result<Option<Self>> {
        let policy = ReadPolicy::take(args)?;
        let record_task = if let Some(index) = args
            .iter()
            .position(|arg| arg == "--record-task-memory" || arg == "--record-task-progress-memory")
        {
            let selected = args.remove(index);
            if args
                .iter()
                .any(|arg| arg == "--record-task-memory" || arg == "--record-task-progress-memory")
            {
                return Err(
                    "Task memory recording options must be unique and mutually exclusive".into(),
                );
            }
            if selected == "--record-task-progress-memory" {
                TaskRecording::Progress
            } else {
                TaskRecording::Declaration
            }
        } else {
            TaskRecording::Disabled
        };
        let directory = args.iter().position(|arg| arg == "--memory-repository");
        let robot = args.iter().position(|arg| arg == "--context-robot");
        if directory.is_none() && robot.is_none() {
            if policy != ReadPolicy::Optional || record_task != TaskRecording::Disabled {
                return Err("historical read policy requires configured memory repository".into());
            }
            return Ok(None);
        }
        let index = directory.ok_or("memory repository and context robot must be paired")?;
        let path = PathBuf::from(args.get(index + 1).ok_or("missing memory repository")?);
        if !path.is_absolute()
            || path.canonicalize()? != path
            || !std::fs::symlink_metadata(&path)?.is_dir()
        {
            return Err("memory repository must be an existing canonical directory".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if std::fs::metadata(&path)?.permissions().mode() & 0o777 != 0o700 {
                return Err("memory repository must have private 0700 permissions".into());
            }
        }
        args.drain(index..=index + 1);
        let index = args
            .iter()
            .position(|arg| arg == "--context-robot")
            .ok_or("missing context robot")?;
        let value = args
            .get(index + 1)
            .and_then(|v| v.to_str())
            .ok_or("missing robot identity")?;
        let robot = RobotId::new(super::parse_original_id(value)?)?;
        args.drain(index..=index + 1);
        Ok(Some(Self {
            directory: path,
            robot,
            policy,
            record_task,
        }))
    }
    pub(super) const fn recording_guidance(&self) -> &'static str {
        if !self.policy.reads_enabled() {
            return "";
        }
        match self.record_task {
            TaskRecording::Disabled | TaskRecording::Declaration => "",
            TaskRecording::Progress => {
                "task-declaration-v1 is the unchanged declaration. task-progress-v1 contains source-verified historical Task progress after settled checkpoints, with stable identity and advancing revisions. Before any settled progress, this query may return no records. After an action, you may read_memory with query task-progress-v1 and read_context to inspect recorded progress; current feedback remains authoritative and a fresh read_state is required before the next action. Historical records never restore budgets, freshness or authority. "
            }
        }
    }
    pub(super) const fn policy(&self) -> ReadPolicy {
        self.policy
    }
    pub(super) fn worker_arguments(&self, command: &mut tokio::process::Command) {
        match self.record_task {
            TaskRecording::Disabled => {}
            TaskRecording::Declaration => {
                command.arg("--record-task-memory");
            }
            TaskRecording::Progress => {
                command.arg("--record-task-progress-memory");
            }
        }
        command
            .arg("--export-sim-experience")
            .arg("--memory-repository")
            .arg(&self.directory)
            .arg("--context-robot")
            .arg(format!("{:032x}", self.robot.get()));
    }
    pub(super) fn bind(&self, declaration: TaskDeclaration) -> Result<Binding> {
        let scope = MemoryScope::new(declaration.identity().principal(), self.robot)?;
        Ok(Binding { declaration, scope })
    }
}
pub(super) struct Binding {
    declaration: TaskDeclaration,
    scope: MemoryScope,
}
impl Binding {
    pub(super) async fn read(
        &self,
        arguments: &kinetra_openai::ToolArguments,
        input: &mut ChildStdin,
        output: &mut BufReader<ChildStdout>,
        deadline: Instant,
    ) -> Result<String> {
        match arguments {
            kinetra_openai::ToolArguments::ReadMemory(terms) => {
                self.query(terms, input, output, deadline).await
            }
            kinetra_openai::ToolArguments::Query(kinetra_openai::ToolKind::ReadContext) => {
                self.context(input, output, deadline).await
            }
            _ => Err("unsupported read-only query".into()),
        }
    }
    pub(super) async fn context(
        &self,
        input: &mut ChildStdin,
        output: &mut BufReader<ChildStdout>,
        deadline: Instant,
    ) -> Result<String> {
        let raw = call(input, output, "context", deadline).await?;
        Ok(kinetra_openai::context_tool_feedback(
            &raw,
            &self.declaration,
            self.scope,
        )?)
    }
    pub(super) async fn query(
        &self,
        terms: &MemorySearchTerms,
        input: &mut ChildStdin,
        output: &mut BufReader<ChildStdout>,
        deadline: Instant,
    ) -> Result<String> {
        let command = if terms.as_str().is_empty() {
            "memory".into()
        } else {
            let hex: String = terms
                .as_str()
                .bytes()
                .flat_map(|byte| {
                    let digits = b"0123456789abcdef";
                    [
                        char::from(digits[usize::from(byte >> 4)]),
                        char::from(digits[usize::from(byte & 15)]),
                    ]
                })
                .collect();
            format!("memory-hex {hex}")
        };
        let raw = call(input, output, &command, deadline).await?;
        Ok(kinetra_openai::memory_tool_feedback(
            &raw,
            &self.declaration,
            self.scope,
            terms,
        )?)
    }
}

pub(super) fn bind_read(
    config: Option<&Config>,
    declaration: TaskDeclaration,
) -> Result<Option<Binding>> {
    if let Some(config) = config.filter(|config| config.policy().reads_enabled()) {
        Ok(Some(config.bind(declaration)?))
    } else {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::unix::fs::DirBuilderExt, process::Stdio, time::Duration};
    use tokio::process::{Child, Command};

    /// Controlled test orchestration only; every retry is a new original paid Worker read.
    pub(super) async fn delivered_read(
        binding: &Binding,
        arguments: &kinetra_openai::ToolArguments,
        input: &mut ChildStdin,
        output: &mut BufReader<ChildStdout>,
        deadline: Instant,
    ) -> (serde_json::Value, Vec<serde_json::Value>) {
        use kinetra_openai::{ToolArguments, ToolKind};
        let is_memory = matches!(arguments, ToolArguments::ReadMemory(_));
        assert!(is_memory || matches!(arguments, ToolArguments::Query(ToolKind::ReadContext)));
        let mut refusals = Vec::with_capacity(3);
        let mut previous: Option<(u64, Option<u64>, u128)> = None;
        for attempt in 0..4 {
            let value: serde_json::Value = serde_json::from_str(
                &binding
                    .read(arguments, input, output, deadline)
                    .await
                    .expect("original bound read"),
            )
            .expect("complete original projection");
            assert_eq!(value["execution_authority"], false);
            assert_eq!(value["current_observation"], false);
            let query = &value[if is_memory {
                "memory_query"
            } else {
                "context_query"
            }];
            let rejected = query["health"] == "Rejected";
            let charge = if is_memory {
                if rejected {
                    (
                        query["charge"][1].as_u64().expect("original query cost"),
                        Some(query["charge"][0].as_u64().expect("original Memory cost")),
                    )
                } else {
                    (
                        query["query_ordinal"]
                            .as_u64()
                            .expect("original query cost"),
                        Some(query["ordinal"].as_u64().expect("original Memory cost")),
                    )
                }
            } else {
                (
                    query["ordinal"].as_u64().expect("original Context cost"),
                    None,
                )
            };
            let cause = u128::from_str_radix(
                value[if is_memory { "query_id" } else { "context_id" }]
                    .as_str()
                    .expect("original cause"),
                16,
            )
            .expect("canonical original cause");
            if let Some((old, memory, original_cause)) = previous {
                assert_eq!(charge.0, old + 1);
                assert_eq!(charge.1, memory.map(|n| n + 1));
                assert_eq!(cause, original_cause + 1);
            }
            if !rejected {
                return (value, refusals);
            }
            assert_eq!(query["reason"], "Expired");
            assert!(
                query["wall_elapsed_nanos"]
                    .as_u64()
                    .expect("original elapsed wait")
                    >= 100_000_000
            );
            previous = Some((charge.0, charge.1, cause));
            refusals.push(value);
            if attempt < 3 {
                tokio::time::timeout_at(
                    deadline.into(),
                    tokio::time::sleep(Duration::from_secs(1)),
                )
                .await
                .expect("same caller deadline during pre-admission backoff");
            }
        }
        panic!("no delivered result within four separately charged original reads");
    }
    pub(super) async fn delivered_memory(
        binding: &Binding,
        terms: &MemorySearchTerms,
        input: &mut ChildStdin,
        output: &mut BufReader<ChildStdout>,
        deadline: Instant,
    ) -> (serde_json::Value, Vec<serde_json::Value>) {
        delivered_read(
            binding,
            &kinetra_openai::ToolArguments::ReadMemory(terms.clone()),
            input,
            output,
            deadline,
        )
        .await
    }
    pub(super) async fn delivered_context(
        binding: &Binding,
        input: &mut ChildStdin,
        output: &mut BufReader<ChildStdout>,
        deadline: Instant,
    ) -> (serde_json::Value, Vec<serde_json::Value>) {
        delivered_read(
            binding,
            &kinetra_openai::ToolArguments::Query(kinetra_openai::ToolKind::ReadContext),
            input,
            output,
            deadline,
        )
        .await
    }
    fn find_query_bytes(directory: &std::path::Path, digest: &str, prefix: &str) -> Vec<u8> {
        use std::io::Read as _;
        let mut count = 0;
        for entry in std::fs::read_dir(directory).expect("owned original evidence") {
            let entry = entry.expect("original entry");
            if !entry.file_name().to_string_lossy().starts_with(prefix) {
                continue;
            }
            count += 1;
            assert!(count <= 48, "original query ceiling");
            let mut bytes = Vec::new();
            std::fs::File::open(entry.path())
                .expect("original query source")
                .take(131_073)
                .read_to_end(&mut bytes)
                .expect("bounded original query read");
            assert!(bytes.len() <= 131_072);
            let sha = kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::original_bytes_digest(
                &mut bytes.as_slice(),
            )
            .expect("bounded original bytes");
            let text: String = sha
                .iter()
                .flat_map(|b| {
                    let digits = b"0123456789abcdef";
                    [
                        char::from(digits[usize::from(b >> 4)]),
                        char::from(digits[usize::from(b & 15)]),
                    ]
                })
                .collect();
            if text == digest {
                return bytes;
            }
        }
        panic!("original whole-query digest has no matching source");
    }
    pub(super) fn directory(label: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "kinetra-model-memory-{label}-{}-{nonce}",
            std::process::id()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .expect("private directory");
        let path = path.canonicalize().expect("canonical");
        eprintln!(
            "supervisor_memory_fixture label={label} path={}",
            path.display()
        );
        path
    }
    pub(super) fn config(path: &std::path::Path) -> Config {
        let mut args = vec![
            "--memory-repository".into(),
            path.as_os_str().to_owned(),
            "--context-robot".into(),
            format!("{:032x}", 77).into(),
        ];
        let config = Config::take(&mut args)
            .expect("operator flags")
            .expect("enabled");
        assert!(args.is_empty());
        config
    }
    #[test]
    fn explicit_operator_config_refuses_unpaired_noncanonical_and_zero_scope() {
        let path = directory("configuration");
        let mut empty = Vec::new();
        assert!(Config::take(&mut empty).expect("disabled").is_none());
        for mut args in [
            vec!["--record-task-memory".into()],
            vec!["--record-task-progress-memory".into()],
            vec![
                "--record-task-progress-memory".into(),
                "--record-task-progress-memory".into(),
            ],
            vec![
                "--record-task-memory".into(),
                "--record-task-progress-memory".into(),
            ],
            vec!["--record-task-memory".into(), "--record-task-memory".into()],
            vec!["--memory-repository".into(), path.as_os_str().to_owned()],
            vec!["--context-robot".into(), format!("{:032x}", 77).into()],
            vec![
                "--memory-repository".into(),
                "relative".into(),
                "--context-robot".into(),
                format!("{:032x}", 77).into(),
            ],
            vec![
                "--memory-repository".into(),
                path.as_os_str().to_owned(),
                "--context-robot".into(),
                format!("{:032x}", 0).into(),
            ],
        ] {
            assert!(Config::take(&mut args).is_err());
        }
        let configured = config(&path);
        assert_eq!(configured.robot.get(), 77);
        let mut args = vec![
            "--record-task-memory".into(),
            "--memory-repository".into(),
            path.as_os_str().to_owned(),
            "--context-robot".into(),
            format!("{:032x}", 77).into(),
        ];
        let configured = Config::take(&mut args)
            .expect("explicit Task recording")
            .expect("paired");
        assert_eq!(configured.record_task, TaskRecording::Declaration);
        assert!(args.is_empty());
        let mut command = Command::new("/fixture/worker");
        configured.worker_arguments(&mut command);
        assert!(
            command
                .as_std()
                .get_args()
                .any(|arg| arg == "--record-task-memory")
        );
        std::fs::remove_dir_all(path).expect("own directory");
    }
    pub(super) async fn open_worker(
        config: &Config,
        evidence: &std::path::Path,
        deadline: Instant,
    ) -> (Child, ChildStdin, BufReader<ChildStdout>, serde_json::Value) {
        let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),
            PathBuf::from,
        );
        let mut command = Command::new(target.join("debug/kinetra-worker"));
        command
            .arg("--brain-sim-session")
            .arg("--evidence-directory")
            .arg(evidence);
        config.worker_arguments(&mut command);
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .env_remove("OPENAI_API_KEY")
            .env_remove("DEEPSEEK_API_KEY")
            .kill_on_drop(true)
            .spawn()
            .expect("actual prebuilt Worker");
        let input = child.stdin.take().expect("input");
        let mut output = BufReader::new(child.stdout.take().expect("output"));
        let bootstrap = serde_json::from_str(
            &super::super::read(&mut output, deadline)
                .await
                .expect("bootstrap"),
        )
        .expect("original json");
        (child, input, output, bootstrap)
    }
    pub(super) async fn close_worker(
        mut child: Child,
        mut input: ChildStdin,
        mut output: BufReader<ChildStdout>,
        deadline: Instant,
    ) {
        let stop = call(&mut input, &mut output, "stop", deadline)
            .await
            .expect("actual Stop");
        assert!(stop.contains("\"stopped\":true"));
        drop(input);
        assert!(
            tokio::time::timeout_at(deadline.into(), child.wait())
                .await
                .expect("original deadline")
                .expect("reap")
                .success()
        );
    }
    pub(super) async fn cold_snapshot(archive_path: PathBuf) -> serde_json::Value {
        tokio::task::spawn_blocking(move || {
            let archive = kinetra_protocol::MemoryArchive::read_from(
                &mut std::fs::File::open(archive_path).expect("source store"),
            )
            .expect("cold source Memory");
            let envelope: serde_json::Value =
                serde_json::from_slice(&archive.encode().expect("canonical")).expect("envelope");
            serde_json::from_str(envelope["payload"].as_str().expect("payload"))
                .expect("snapshot payload")
        })
        .await
        .expect("ordinary source worker")
    }
    pub(super) async fn original_binding(
        config: &Config,
        current: &serde_json::Value,
        origin_path: PathBuf,
    ) -> Binding {
        let scope = kinetra_openai::BrainRecordScope::new(
            kinetra_core::TaskId::from_u128(
                super::super::original_identity(current, "task_id").expect("task"),
            ),
            kinetra_core::SessionId::from_u128(
                super::super::original_identity(current, "session_id").expect("session"),
            ),
        )
        .expect("record scope");
        let declaration = super::super::verify_worker_origin(
            origin_path,
            scope,
            super::super::original_identity(current, "clock_id").expect("clock"),
            super::super::original_goal(current).expect("goal"),
        )
        .await
        .expect("independent root");
        config.bind(declaration).expect("operator-bound history")
    }
    async fn context_views(
        binding: &Binding,
        input: &mut ChildStdin,
        output: &mut BufReader<ChildStdout>,
        deadline: Instant,
        evidence: &std::path::Path,
    ) {
        let (unknown, _) = delivered_context(binding, input, output, deadline).await;
        assert_eq!(
            unknown["context_query"]["decision_view"]["missing_goal_observations"],
            3
        );
        assert_eq!(
            unknown["context_query"]["decision_view"]["world"],
            serde_json::json!({"encoding":"shared-fields-and-rows-v1","shared":{},"columns":[],"rows":[]})
        );
        let fresh = call(input, output, "state", deadline)
            .await
            .expect("fresh current state");
        assert!(fresh.contains("\"observation\""));
        let (context, _) = delivered_context(binding, input, output, deadline).await;
        assert_eq!(context["fresh_state_required"], true);
        assert_eq!(context["current_observation"], false);
        assert_eq!(context["context_projection"], "complete-typed-v3");
        assert_eq!(
            context["context_query"]["decision_view"]["world"]["rows"]
                .as_array()
                .expect("readable entities")
                .len(),
            3
        );
        let directory = evidence.to_path_buf();
        let digest = context["query_archive_digest"]
            .as_str()
            .expect("original Context digest")
            .to_owned();
        let bytes = tokio::task::spawn_blocking(move || {
            find_query_bytes(&directory, &digest, "context-query-")
        })
        .await
        .expect("ordinary exact-source reopen");
        let cold = kinetra_protocol::ContextQueryArchive::read_from(&mut bytes.as_slice())
            .expect("canonical selected Context");
        let kinetra_protocol::ContextQueryOutcome::Response(response) = cold.outcome() else {
            panic!("original response");
        };
        let encoded = response
            .archive()
            .encode()
            .expect("original complete packet");
        let body: serde_json::Value =
            serde_json::from_slice(&encoded[48..]).expect("complete original payload");
        assert_eq!(
            kinetra_openai::original_context_packet(&context["context_query"]["packet"])
                .expect("all original data restored, no authority"),
            body
        );
        let query_reference = kinetra_protocol::ContextQueryArchive::decode_with_digest(
            &cold.encode().expect("whole query"),
        )
        .expect("digest")
        .1;
        assert_eq!(
            context["query_archive_digest"],
            query_reference
                .iter()
                .flat_map(|byte| {
                    let digits = b"0123456789abcdef";
                    [
                        char::from(digits[usize::from(byte >> 4)]),
                        char::from(digits[usize::from(byte & 15)]),
                    ]
                })
                .collect::<String>()
        );
        assert!(
            kinetra_openai::context_tool_feedback(
                &unknown.to_string(),
                &binding.declaration,
                binding.scope
            )
            .is_err()
        );
    }
    #[test]
    fn actual_supervisor_task_source_bridge_keeps_declaration_only_and_original_context_reference()
    {
        let repository = directory("task-source-repository");
        let evidence = directory("task-source-evidence");
        let mut config = config(&repository);
        config.record_task = TaskRecording::Declaration;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        runtime.block_on(async {
            let deadline = Instant::now() + Duration::from_secs(30);
            let (child, mut input, mut output, current) =
                open_worker(&config, &evidence.join("task"), deadline).await;
            call(&mut input, &mut output, "record", deadline)
                .await
                .expect("actual Task publication");
            let binding =
                original_binding(&config, &current, evidence.join("task/origin.pb")).await;
            let terms =
                MemorySearchTerms::new("task-declaration-v1").expect("exact declaration query");
            let (result, _) =
                delivered_memory(&binding, &terms, &mut input, &mut output, deadline).await;
            assert_eq!(result["memory_query"]["health"], "Available");
            assert_eq!(result["execution_authority"], false);
            assert_eq!(result["fresh_state_required"], true);
            let records = result["memory_query"]["snapshot"]["records"]
                .as_array()
                .expect("complete original snapshot");
            assert_eq!(records.len(), 1);
            assert_eq!(records[0]["evidence"], 1); // Versioned Memory DTO: RecordedFact.
            assert_eq!(records[0]["kind"]["type"], "Task");
            assert!(
                records[0]["body"]
                    .as_str()
                    .expect("declaration")
                    .contains("Declaration only; no plan, progress, physical outcome")
            );
            let (context, _) = delivered_context(&binding, &mut input, &mut output, deadline).await;
            assert_eq!(context["execution_authority"], false);
            assert_eq!(
                context["context_query"]["packet"]["body"]["history"]["query"]["digest"]["$bytes"],
                result["query_archive_digest"]
            );
            close_worker(child, input, output, deadline).await;
        });
        runtime.shutdown_timeout(Duration::from_secs(5));
        assert!(!evidence.join("task/step-0.pb").exists());
        println!(
            "task_memory_model_bridge actual_worker=true supervisor_route=true original_task_source=true declaration_only=true context_query_linked=true fresh_state_required=true motions=0 provider=none"
        );
        std::fs::remove_dir_all(repository).expect("own warehouse");
        std::fs::remove_dir_all(evidence).expect("own evidence");
    }
    #[test]
    fn actual_supervisor_memory_bridge_reads_distinct_task_history_preserves_unicode_and_requires_fresh_state()
     {
        let repository = directory("repository");
        let evidence = directory("evidence");
        let config = config(&repository);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let selected_empty = runtime.block_on(async {
            let deadline = Instant::now() + Duration::from_secs(30);
            let (child, mut input, mut output, origin) =
                open_worker(&config, &evidence.join("task-a"), deadline).await;
            call(&mut input, &mut output, "record", deadline)
                .await
                .expect("recording");
            call(&mut input, &mut output, "state", deadline)
                .await
                .expect("state");
            let action = call(
                &mut input,
                &mut output,
                "invoke 00000000000000000000000000000004 1",
                deadline,
            )
            .await
            .expect("actual action");
            assert!(action.contains("\"verified\":true"));
            close_worker(child, input, output, deadline).await;
            let original_payload = cold_snapshot(repository.join("memory.archive")).await;
            let (child, mut input, mut output, current) =
                open_worker(&config, &evidence.join("task-b"), deadline).await;
            assert_ne!(origin["task_id"], current["task_id"]);
            call(&mut input, &mut output, "record", deadline)
                .await
                .expect("recording");
            let binding =
                original_binding(&config, &current, evidence.join("task-b/origin.pb")).await;
            let terms = MemorySearchTerms::new("World").expect("terms");
            let preparation: serde_json::Value = serde_json::from_str(
                &binding
                    .query(&terms, &mut input, &mut output, deadline)
                    .await
                    .expect("original preparation result"),
            )
            .expect("projection");
            assert_eq!(preparation["fresh_state_required"], true);
            let (result, _) =
                delivered_memory(&binding, &terms, &mut input, &mut output, deadline).await;
            assert_eq!(result["memory_query"]["health"], "Available");
            assert_eq!(result["historical_record"], true);
            assert_eq!(result["execution_authority"], false);
            assert_eq!(result["current_observation"], false);
            assert_eq!(result["memory_query"]["snapshot"], original_payload);
            let exact = MemorySearchTerms::new("历史  轨迹").expect("unicode");
            let (empty, _) =
                delivered_memory(&binding, &exact, &mut input, &mut output, deadline).await;
            assert_eq!(empty["memory_query"]["health"], "Available");
            context_views(
                &binding,
                &mut input,
                &mut output,
                deadline,
                &evidence.join("task-b"),
            )
            .await;
            let progress = call(&mut input, &mut output, "progress", deadline)
                .await
                .expect("actual progress");
            assert!(progress.contains("\"steps\":0"));
            close_worker(child, input, output, deadline).await;
            empty
        });
        runtime.shutdown_timeout(Duration::from_secs(5));
        let bytes = find_query_bytes(
            &evidence.join("task-b"),
            selected_empty["query_archive_digest"]
                .as_str()
                .expect("exact selected digest"),
            "memory-query-",
        );
        let original = kinetra_protocol::MemoryQueryArchive::read_from(&mut bytes.as_slice())
            .expect("canonical selected query");
        assert_eq!(original.outcome().request().terms(), "历史  轨迹");
        assert!(!evidence.join("task-b/step-0.pb").exists());
        println!(
            "model_context_bridge actual_workers=2 supervisor_route=true complete_packet=true readable_world=true original_context_cold_reopened=true missing_scene_explicit=true fresh_state_required=true provider=none"
        );
        std::fs::remove_dir_all(repository).expect("own storage after reap");
        std::fs::remove_dir_all(evidence).expect("own records after reap");
        println!(
            "model_memory_bridge actual_workers=2 distinct_tasks=true supervisor_route=true unicode_terms_exact=true original_query_cold_reopened=true historical_only=true fresh_state_read=true reader_motions=0 provider=none"
        );
    }
}

#[cfg(test)]
#[path = "brain_task_progress_tests.rs"]
mod progress_tests;
