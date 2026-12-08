//! Explicit task-bound complete-source reopening outside executor/control IO.
use super::{Binding, Feedback, Result, call_raw};
use kinetra_core::TaskBudgetContract;
use kinetra_openai::{
    LearningResearchReadRefusal as Refusal, ResearchDocument, learning_research_document_feedback,
    learning_research_document_refusal,
};
use kinetra_protocol::{LearningResearchRead, LearningSimCommand};
use serde_json::Value;
use std::{
    fs::{self, File},
    io::Read,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
    time::{Duration, Instant},
};
use tokio::{
    io::BufReader,
    process::{ChildStdin, ChildStdout},
};
type SourceResult<T> = std::result::Result<T, Refusal>;
fn private_directory(path: &Path) -> SourceResult<()> {
    let m = fs::symlink_metadata(path).map_err(|_| Refusal::SourceUnavailable)?;
    if !m.is_dir() || m.permissions().mode() & 0o777 != 0o700 {
        return Err(Refusal::SourceChanged);
    }
    Ok(())
}
fn private_bytes(path: &Path, limit: usize) -> SourceResult<Vec<u8>> {
    let before = fs::symlink_metadata(path).map_err(|_| Refusal::SourceUnavailable)?;
    if !before.is_file()
        || before.nlink() != 1
        || before.permissions().mode() & 0o777 != 0o600
        || before.len() > limit as u64
    {
        return Err(Refusal::SourceChanged);
    }
    let mut f = File::open(path).map_err(|_| Refusal::SourceUnavailable)?;
    let opened = f.metadata().map_err(|_| Refusal::SourceUnavailable)?;
    if before.dev() != opened.dev() || before.ino() != opened.ino() {
        return Err(Refusal::SourceChanged);
    }
    let mut bytes = Vec::new();
    (&mut f)
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Refusal::SourceUnavailable)?;
    let after = f.metadata().map_err(|_| Refusal::SourceUnavailable)?;
    if bytes.len() > limit
        || u64::try_from(bytes.len()).map_err(|_| Refusal::SourceChanged)? != before.len()
        || before.len() != after.len()
        || before.mtime() != after.mtime()
        || before.mtime_nsec() != after.mtime_nsec()
        || after.nlink() != 1
        || after.permissions().mode() & 0o777 != 0o600
    {
        return Err(Refusal::SourceChanged);
    }
    Ok(bytes)
}
#[derive(Clone, Copy)]
enum DocumentPolicy {
    Oversized,
    AnyComplete,
}
#[cfg(test)]
fn reopen(
    root: &Path,
    request: &LearningResearchRead,
    original: &kinetra_core::DanceTaskDeclaration,
) -> SourceResult<ResearchDocument> {
    reopen_with_policy(root, request, original, DocumentPolicy::Oversized)
}
fn reopen_with_policy(
    root: &Path,
    request: &LearningResearchRead,
    original: &kinetra_core::DanceTaskDeclaration,
    policy: DocumentPolicy,
) -> SourceResult<ResearchDocument> {
    private_directory(root)?;
    let dir = root.join("research-documents");
    private_directory(&dir)?;
    let stem = format!(
        "research-{:02}-candidate-{}",
        request.source_attempt(),
        request.candidate_index()
    );
    let pin = private_bytes(&dir.join(format!("{stem}.pin.json")), 4096)?;
    if kinetra_protocol::learning_content_digest(
        std::str::from_utf8(&pin).map_err(|_| Refusal::SourceChanged)?,
    ) != request.pin_sha256()
    {
        return Err(Refusal::SourceChanged);
    }
    let value: Value = serde_json::from_slice(&pin).map_err(|_| Refusal::SourceChanged)?;
    let task = original.identity();
    let expected = [
        "version",
        "file",
        "metadata",
        "model_attempt",
        "candidate_index",
        "task_id",
        "session_id",
        "principal_id",
        "saved_at_unix_nanos",
        "source_authenticated",
        "execution_authority",
        "reference_activated",
        "selected_task_association_only",
    ];
    if value
        .as_object()
        .is_none_or(|o| o.len() != expected.len() || expected.iter().any(|k| !o.contains_key(*k)))
        || value.to_string().as_bytes() != pin
    {
        return Err(Refusal::SourceChanged);
    }
    let text_name = format!("{stem}.utf8");
    if value["version"] != 1
        || value["file"] != text_name
        || value["model_attempt"] != request.source_attempt()
        || value["candidate_index"] != request.candidate_index()
        || value["metadata"]["handle"] != request.handle()
        || value["saved_at_unix_nanos"].as_u64().is_none()
    {
        return Err(Refusal::SourceChanged);
    }
    for (key, id) in [
        ("task_id", task.id().as_u128()),
        ("session_id", task.session().as_u128()),
        ("principal_id", task.principal().as_u128()),
    ] {
        if value[key] != format!("{id:032x}") {
            return Err(Refusal::SourceChanged);
        }
    }
    for key in [
        "source_authenticated",
        "execution_authority",
        "reference_activated",
    ] {
        if value[key] != false {
            return Err(Refusal::SourceChanged);
        }
    }
    if value["selected_task_association_only"] != true {
        return Err(Refusal::SourceChanged);
    }
    let body = private_bytes(
        &dir.join(text_name),
        kinetra_openai::MAX_RESEARCH_DOCUMENT_BYTES,
    )?;
    let document = ResearchDocument::restore_complete(&value["metadata"].to_string(), body)
        .map_err(|_| Refusal::SourceChanged)?;
    if matches!(policy, DocumentPolicy::Oversized) && document.metadata().document_bytes() <= 4096 {
        return Err(Refusal::SourceChanged);
    }
    Ok(document)
}
fn read_archive_with_policy(
    root: &Path,
    selection: &LearningResearchRead,
    original: &kinetra_core::DanceTaskDeclaration,
    policy: DocumentPolicy,
) -> SourceResult<(String, ResearchDocument)> {
    let document = reopen_with_policy(root, selection, original, policy)?;
    let pin = private_bytes(
        &root.join("research-documents").join(format!(
            "research-{:02}-candidate-{}.pin.json",
            selection.source_attempt(),
            selection.candidate_index()
        )),
        4096,
    )?;
    let pin = String::from_utf8(pin).map_err(|_| Refusal::SourceChanged)?;
    if kinetra_protocol::learning_content_digest(&pin) != selection.pin_sha256() {
        return Err(Refusal::SourceChanged);
    }
    Ok((pin, document))
}
pub(in super::super) fn read_archive(
    root: &Path,
    selection: &LearningResearchRead,
    original: &kinetra_core::DanceTaskDeclaration,
) -> SourceResult<(String, ResearchDocument)> {
    read_archive_with_policy(root, selection, original, DocumentPolicy::Oversized)
}
pub(in super::super) fn read_review_archive(
    root: &Path,
    selection: &LearningResearchRead,
    original: &kinetra_core::DanceTaskDeclaration,
) -> SourceResult<(String, ResearchDocument)> {
    read_archive_with_policy(root, selection, original, DocumentPolicy::AnyComplete)
}
impl Binding {
    pub(in super::super) const fn research_reads_enabled(&self) -> bool {
        !matches!(self.research, super::ResearchAccess::Disabled)
    }
    pub(in super::super) async fn read_research_document(
        &mut self,
        input: &mut ChildStdin,
        output: &mut BufReader<ChildStdout>,
        deadline: Instant,
        attempt: u16,
        phase: &str,
        request: &LearningResearchRead,
    ) -> Result<Feedback> {
        if !self.research_reads_enabled() || !self.can_read_evidence() {
            return Err("explicit research document read mode/current Context required".into());
        }
        let started = Instant::now();
        let raw = call_raw(
            input,
            output,
            LearningSimCommand::ResearchRead {
                request: request.clone(),
            },
            deadline,
        )
        .await?;
        learning_research_document_refusal(
            &raw,
            &self.original,
            request,
            Refusal::SourceUnavailable,
            Duration::ZERO,
        )?;
        let wire: Value = serde_json::from_str(&raw)?;
        if wire["status"]["model_calls"] != attempt || wire["status"]["phase"] != phase {
            return Err("original research read model/phase differs".into());
        }
        let ordinal = wire["query_ordinal"].as_u64().ok_or("query ordinal")?;
        if ordinal <= self.prior_query {
            return Err("replayed research read query".into());
        }
        self.prior_query = ordinal;
        self.retain("research-read", attempt, &raw).await?;
        let root = self.directory.clone();
        let selected = request.clone();
        let original = self.original.clone();
        let policy = if self.review_required() {
            DocumentPolicy::AnyComplete
        } else {
            DocumentPolicy::Oversized
        };
        let document = tokio::task::spawn_blocking(move || {
            reopen_with_policy(&root, &selected, &original, policy)
        })
        .await?;
        if Instant::now() >= deadline {
            return Err("original session expired during research read".into());
        }
        let elapsed = started.elapsed();
        let remaining = wire["deadline_nanos"].as_u64().ok_or("deadline")?
            - wire["requested_at_nanos"].as_u64().ok_or("request time")?;
        let text = if elapsed.as_nanos() >= u128::from(remaining) {
            learning_research_document_refusal(
                &raw,
                &self.original,
                request,
                Refusal::OriginalRoundtripExpired,
                elapsed,
            )?
        } else {
            match document {
                Ok(document) => match learning_research_document_feedback(
                    &raw,
                    &self.original,
                    request,
                    &document,
                    elapsed,
                ) {
                    Ok(text) => text,
                    Err(_) => learning_research_document_refusal(
                        &raw,
                        &self.original,
                        request,
                        Refusal::SourceChanged,
                        elapsed,
                    )?,
                },
                Err(reason) => learning_research_document_refusal(
                    &raw,
                    &self.original,
                    request,
                    reason,
                    elapsed,
                )?,
            }
        };
        Ok(Feedback {
            text,
            status: wire["status"].clone(),
        })
    }
}
#[cfg(test)]
#[path = "learning_research_document_tests.rs"]
mod tests;
