//! Bounded original-wire learning Context bridge, on the non-control supervisor.
use super::Result;
use kinetra_core::{DanceTaskDeclaration, TaskBudgetContract};
use kinetra_openai::{ToolKind, learning_context_declaration};
use kinetra_protocol::{LearningSimCommand, encode_learning_sim_command};
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    path::PathBuf,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{ChildStdin, ChildStdout},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Legacy,
    SourceLinked,
    SourceLinkedRecovery,
    SourceLinkedEvidence,
    SourceLinkedResearch,
    SourceLinkedReference,
    SourceLinkedReferenceReview,
}
impl Mode {
    pub(super) fn take(args: &mut Vec<OsString>) -> Result<Self> {
        let review = take_flag(args, "--learning-reference-review")?;
        let reference = take_flag(args, "--learning-reference-selection")?;
        if review && !reference {
            return Err("reference review requires explicit reference selection".into());
        }
        let research = take_flag(args, "--learning-document-evidence")?;
        if reference && !research {
            return Err("reference selection requires explicit document evidence".into());
        }
        let evidence = take_flag(args, "--learning-evidence")?;
        let recovery = take_flag(args, "--learning-proposal-recovery")?;
        let context = take_flag(args, "--learning-context")?;
        if research && !evidence {
            return Err("document evidence requires explicit Evidence mode".into());
        }
        if evidence {
            return if context && recovery {
                Ok(if research {
                    if reference {
                        if review {
                            Self::SourceLinkedReferenceReview
                        } else {
                            Self::SourceLinkedReference
                        }
                    } else {
                        Self::SourceLinkedResearch
                    }
                } else {
                    Self::SourceLinkedEvidence
                })
            } else {
                Err("evidence requires explicit Context and proposal recovery".into())
            };
        }
        match (context, recovery) {
            (false, false) => Ok(Self::Legacy),
            (true, false) => Ok(Self::SourceLinked),
            (true, true) => Ok(Self::SourceLinkedRecovery),
            (false, true) => Err("proposal recovery requires explicit learning Context".into()),
        }
    }
    pub(super) fn bind(self, bootstrap: &str, directory: PathBuf) -> Result<Binding> {
        match self {
            Self::SourceLinkedReferenceReview => {
                Binding::with_reference_review(bootstrap, directory)
            }
            Self::SourceLinkedReference => Binding::with_reference_selection(bootstrap, directory),
            Self::SourceLinkedResearch => Binding::with_research_reads(bootstrap, directory),
            Self::SourceLinkedEvidence => Binding::with_evidence(bootstrap, directory),
            Self::SourceLinked | Self::SourceLinkedRecovery => Binding::new(bootstrap, directory),
            Self::Legacy => Err("explicit Context mode required".into()),
        }
    }
    pub(super) const fn enabled(self) -> bool {
        matches!(
            self,
            Self::SourceLinked
                | Self::SourceLinkedRecovery
                | Self::SourceLinkedEvidence
                | Self::SourceLinkedResearch
                | Self::SourceLinkedReference
                | Self::SourceLinkedReferenceReview
        )
    }
    pub(super) const fn recovery(self) -> bool {
        matches!(
            self,
            Self::SourceLinkedRecovery
                | Self::SourceLinkedEvidence
                | Self::SourceLinkedResearch
                | Self::SourceLinkedReference
                | Self::SourceLinkedReferenceReview
        )
    }
    pub(super) const fn reference_review(self) -> bool {
        matches!(self, Self::SourceLinkedReferenceReview)
    }
    pub(super) const fn reference_selection(self) -> bool {
        matches!(
            self,
            Self::SourceLinkedReference | Self::SourceLinkedReferenceReview
        )
    }
    pub(super) const fn research(self) -> bool {
        matches!(
            self,
            Self::SourceLinkedResearch
                | Self::SourceLinkedReference
                | Self::SourceLinkedReferenceReview
        )
    }
    pub(super) const fn evidence(self) -> bool {
        matches!(
            self,
            Self::SourceLinkedEvidence
                | Self::SourceLinkedResearch
                | Self::SourceLinkedReference
                | Self::SourceLinkedReferenceReview
        )
    }
}
fn take_flag(args: &mut Vec<OsString>, name: &str) -> Result<bool> {
    let Some(index) = args.iter().position(|s| s == name) else {
        return Ok(false);
    };
    args.remove(index);
    if args.iter().any(|s| s == name) {
        return Err("learning option must be unique".into());
    }
    Ok(true)
}
enum Progress {
    Due,
    Retry,
    Ready,
    Unavailable,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum ResearchAccess {
    Disabled,
    DocumentReads,
    ExplicitSelection,
    ReviewedSelection,
}
pub(super) struct Binding {
    original: DanceTaskDeclaration,
    directory: PathBuf,
    progress: Progress,
    prior_query: u64,
    evidence: bool,
    latest_context: Option<String>,
    research: ResearchAccess,
}
pub(super) struct Feedback {
    pub(super) text: String,
    pub(super) status: Value,
}
impl Binding {
    pub(super) fn new(bootstrap: &str, directory: PathBuf) -> Result<Self> {
        Ok(Self {
            original: learning_context_declaration(bootstrap)?,
            directory,
            progress: Progress::Due,
            prior_query: 0,
            evidence: false,
            latest_context: None,
            research: ResearchAccess::Disabled,
        })
    }
    pub(super) fn with_evidence(bootstrap: &str, directory: PathBuf) -> Result<Self> {
        let mut binding = Self::new(bootstrap, directory)?;
        binding.evidence = true;
        Ok(binding)
    }
    pub(super) fn with_research_reads(bootstrap: &str, directory: PathBuf) -> Result<Self> {
        let mut binding = Self::with_evidence(bootstrap, directory)?;
        binding.research = ResearchAccess::DocumentReads;
        Ok(binding)
    }
    pub(super) fn with_reference_selection(bootstrap: &str, directory: PathBuf) -> Result<Self> {
        let mut binding = Self::with_research_reads(bootstrap, directory)?;
        binding.research = ResearchAccess::ExplicitSelection;
        Ok(binding)
    }
    pub(super) fn with_reference_review(bootstrap: &str, directory: PathBuf) -> Result<Self> {
        let mut binding = Self::with_reference_selection(bootstrap, directory)?;
        binding.research = ResearchAccess::ReviewedSelection;
        Ok(binding)
    }
    pub(super) const fn review_required(&self) -> bool {
        matches!(self.research, ResearchAccess::ReviewedSelection)
    }
    pub(super) const fn selection_enabled(&self) -> bool {
        matches!(
            self.research,
            ResearchAccess::ExplicitSelection | ResearchAccess::ReviewedSelection
        )
    }
    pub(super) const fn evidence_enabled(&self) -> bool {
        self.evidence
    }
    pub(super) fn can_read_evidence(&self) -> bool {
        self.evidence && matches!(self.progress, Progress::Ready) && self.latest_context.is_some()
    }
    pub(super) const fn original(&self) -> &DanceTaskDeclaration {
        &self.original
    }
    pub(super) fn next(&self) -> Option<ToolKind> {
        match self.progress {
            Progress::Due | Progress::Retry => Some(ToolKind::ReadContext),
            Progress::Unavailable => Some(ToolKind::CancelTask),
            Progress::Ready => None,
        }
    }
    /// Historical owner usage limits tool offers; it grants no execution authority.
    pub(super) fn remaining_searches(&self) -> Result<Option<u16>> {
        if !self.evidence || !matches!(self.progress, Progress::Ready) {
            return Ok(None);
        }
        Ok(Some(super::research_io::remaining(
            self.latest_context
                .as_deref()
                .ok_or("prepared Context missing")?,
            &self.original,
        )?))
    }
    pub(super) fn changed(&mut self) {
        self.progress = Progress::Due;
    }
    pub(super) async fn bootstrap(&self, raw: &str) -> Result<()> {
        self.retain("bootstrap", 0, raw).await
    }
    pub(super) async fn retain(&self, kind: &str, attempt: u16, raw: &str) -> Result<()> {
        if !(matches!(kind, "context" | "memory" | "bootstrap")
            || (self.evidence && matches!(kind, "evidence" | "research"))
            || (self.research_reads_enabled()
                && kind == "research-read"
                && attempt > 0
                && raw.len() <= 4096)
            || (self.selection_enabled()
                && matches!(kind, "reference-query" | "reference-retain")
                && attempt > 0
                && raw.len()
                    <= if kind == "reference-retain" && self.review_required() {
                        16384
                    } else {
                        4096
                    }))
            || usize::from(attempt) > kinetra_openai::MAX_MODEL_ATTEMPTS
            || raw.len() > kinetra_protocol::MAX_LEARNING_CONTEXT_REPLY_BYTES + 1
        {
            return Err("learning wire capacity".into());
        }
        let root = self.directory.join("learning-wires");
        let raw = raw.to_owned();
        let kind = kind.to_owned();
        let task = self.original.identity();
        tokio::task::spawn_blocking(move ||->std::result::Result<(),Box<dyn std::error::Error+Send+Sync>> {
            use std::{fs::{self,File,OpenOptions},io::{Read,Write},os::unix::fs::{DirBuilderExt,OpenOptionsExt,MetadataExt,PermissionsExt},time::{SystemTime,UNIX_EPOCH}};
            if !root.exists(){fs::DirBuilder::new().mode(0o700).create(&root)?;}
            let metadata=fs::symlink_metadata(&root)?;
            if !metadata.is_dir() || metadata.permissions().mode()&0o777!=0o700 {return Err("private original-wire directory required".into());}
            let name=format!("{kind}-{attempt:02}.wire.json");let path=root.join(&name);
            let mut f=OpenOptions::new().create_new(true).write(true).mode(0o600).open(&path)?;
            f.write_all(raw.as_bytes())?;f.sync_all()?;File::open(&root)?.sync_all()?;drop(f);
            let metadata=fs::symlink_metadata(&path)?;
            if !metadata.is_file() || metadata.nlink()!=1 || metadata.permissions().mode()&0o777!=0o600 {return Err("private original-wire file required".into());}
            let mut cold=String::new();File::open(&path)?.take(raw.len() as u64+1).read_to_string(&mut cold)?;
            if cold!=raw {return Err("original learning wire changed during persistence".into());}
            let pin=json!({"version":1,"file":name,"kind":kind,"model_attempt":attempt,
                "task_id":format!("{:032x}",task.id().as_u128()),"session_id":format!("{:032x}",task.session().as_u128()),
                "bytes":raw.len(),"sha256":kinetra_protocol::learning_content_digest(&raw),"saved_at_unix_nanos":u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos())?,"source_authenticated":false,"execution_authority":false});
            let mut f=OpenOptions::new().create_new(true).write(true).mode(0o600).open(root.join(format!("{kind}-{attempt:02}.pin.json")))?;
            f.write_all(serde_json::to_string(&pin)?.as_bytes())?;f.sync_all()?;File::open(&root)?.sync_all()?;Ok(())
        }).await?.map_err(|e|->Box<dyn std::error::Error>{e})
    }
    pub(super) async fn read(
        &mut self,
        input: &mut ChildStdin,
        output: &mut BufReader<ChildStdout>,
        deadline: Instant,
        attempt: u16,
        phase: &str,
    ) -> Result<Feedback> {
        if !matches!(self.progress, Progress::Due | Progress::Retry) {
            return Err("learning Context not due in original tool order".into());
        }
        let started = Instant::now();
        // Keep the exact original source even when its caller delivery window expires.
        let raw = call_raw(input, output, LearningSimCommand::Context, deadline).await?;
        self.retain("context", attempt, &raw).await?;
        self.finish_read(&raw, attempt, phase, || {
            let now = Instant::now();
            if now >= deadline {
                return Err(
                    "original learning session deadline expired during Context delivery".into(),
                );
            }
            now.checked_duration_since(started)
                .ok_or_else(|| "original Context clock order".into())
        })
    }
}
pub(super) async fn call_raw(
    input: &mut ChildStdin,
    output: &mut BufReader<ChildStdout>,
    command: LearningSimCommand,
    deadline: Instant,
) -> Result<String> {
    let maximum = if matches!(command, LearningSimCommand::Context) {
        kinetra_protocol::MAX_LEARNING_CONTEXT_REPLY_BYTES
    } else {
        16_384
    };
    let command = encode_learning_sim_command(command)?;
    tokio::time::timeout_at(
        deadline.into(),
        input.write_all(format!("{command}\n").as_bytes()),
    )
    .await??;
    read_raw(output, maximum, deadline).await
}
pub(super) async fn read_raw(
    output: &mut BufReader<ChildStdout>,
    maximum: usize,
    deadline: Instant,
) -> Result<String> {
    if maximum > kinetra_protocol::MAX_LEARNING_CONTEXT_REPLY_BYTES {
        return Err("learning frame ceiling".into());
    }
    let mut result = String::new();
    let mut bounded = output.take(maximum as u64 + 2);
    let count = tokio::time::timeout_at(deadline.into(), bounded.read_line(&mut result)).await??;
    if count == 0 || count > maximum + 1 || !result.ends_with('\n') {
        return Err("bounded complete original learning reply required".into());
    }
    Ok(result)
}

#[cfg(test)]
#[path = "learning_context_tests.rs"]
mod tests;

#[path = "learning_evidence.rs"]
mod evidence;

#[cfg(test)]
#[path = "learning_evidence_tests.rs"]
mod evidence_tests;

#[path = "learning_context_document.rs"]
mod documents;

#[path = "learning_context_delivery.rs"]
mod delivery;

#[path = "learning_research_document.rs"]
pub(super) mod research_document;

#[path = "learning_reference_selection.rs"]
mod reference_selection;
