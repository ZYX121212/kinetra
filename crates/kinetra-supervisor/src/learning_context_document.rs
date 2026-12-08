//! Private task-associated rejected-source persistence, outside control/async executor IO.
use super::{Binding, Result};
use kinetra_core::TaskBudgetContract;
use kinetra_openai::{MAX_RESEARCH_DOCUMENT_BYTES, ResearchDocument};
use serde_json::{Value, json};
use std::time::Instant;
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    time::{SystemTime, UNIX_EPOCH},
};
impl Binding {
    /// Record exact complete rejected source and return a bounded inspection view.
    /// Selected process/task association is not authentication or reference activation.
    pub(in super::super) async fn retain_research_document(
        &self,
        attempt: u16,
        index: usize,
        document: ResearchDocument,
        deadline: Instant,
    ) -> Result<Value> {
        if !self.evidence
            || attempt == 0
            || usize::from(attempt) > kinetra_openai::MAX_MODEL_ATTEMPTS
            || index >= 2
            || Instant::now() >= deadline
        {
            return Err("rejected document source order/capacity".into());
        }
        let allow_complete_small = self.review_required();
        let root = self.directory.clone();
        let task = self.original.identity();
        let maximum_entries = usize::from(self.original.limits().searches()) * 2 * 2;
        let result = tokio::task::spawn_blocking(move || -> std::result::Result<Value, Box<dyn std::error::Error + Send + Sync>> {
            let parent = fs::symlink_metadata(&root)?;
            if !parent.is_dir() || parent.permissions().mode() & 0o777 != 0o700 {
                return Err("private task record directory required".into());
            }
            let directory = root.join("research-documents");
            if !directory.exists() {
                fs::DirBuilder::new().mode(0o700).create(&directory)?;
            }
            let dir = fs::symlink_metadata(&directory)?;
            if !dir.is_dir() || dir.permissions().mode() & 0o777 != 0o700 {
                return Err("private rejected-source directory required".into());
            }
            let entries = fs::read_dir(&directory)?
                .take(maximum_entries + 1)
                .collect::<std::io::Result<Vec<_>>>()?;
            if entries.len().checked_add(2).is_none_or(|n| n > maximum_entries) {
                return Err("original research source storage exhausted".into());
            }
            let metadata = document.metadata().clone();
            if (!allow_complete_small && metadata.document_bytes() <= 4096) || metadata.document_bytes() > MAX_RESEARCH_DOCUMENT_BYTES {
                return Err("only complete oversized rejected candidates may be retained here".into());
            }
            let preview = document.read_slice(metadata.handle(), 0, 512)?;
            let name = format!("research-{attempt:02}-candidate-{index}.utf8");
            let path = directory.join(&name);
            let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?;
            let mut offset = 0;
            loop {
                let slice = document.read_slice(metadata.handle(), offset, 4096)?;
                file.write_all(slice.content_utf8().as_bytes())?;
                offset = slice.next_offset();
                if slice.reaches_end() { break; }
            }
            file.sync_all()?;
            drop(file);
            let stat = fs::symlink_metadata(&path)?;
            if !stat.is_file() || stat.nlink() != 1 || stat.permissions().mode() & 0o777 != 0o600
                || stat.len() != metadata.document_bytes() as u64 {
                return Err("private complete source file required".into());
            }
            let mut cold = String::new();
            File::open(&path)?.take(MAX_RESEARCH_DOCUMENT_BYTES as u64 + 1).read_to_string(&mut cold)?;
            if cold.len() != metadata.document_bytes()
                || kinetra_protocol::learning_content_digest(&cold) != metadata.content_sha256() {
                return Err("original complete source changed during retention".into());
            }
            let pin = json!({
                "version": 1, "file": name, "metadata": metadata,
                "model_attempt": attempt, "candidate_index": index,
                "task_id": format!("{:032x}", task.id().as_u128()),
                "session_id": format!("{:032x}", task.session().as_u128()),
                "principal_id": format!("{:032x}", task.principal().as_u128()),
                "saved_at_unix_nanos": u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos())?,
                "source_authenticated": false, "execution_authority": false,
                "reference_activated": false, "selected_task_association_only": true
            });
            let text = serde_json::to_string(&pin)?;
            if text.len() > 4096 { return Err("bounded source provenance required".into()); }
            let pin_name = format!("research-{attempt:02}-candidate-{index}.pin.json");
            let mut pin_file = OpenOptions::new().write(true).create_new(true).mode(0o600)
                .open(directory.join(&pin_name))?;
            pin_file.write_all(text.as_bytes())?;
            pin_file.sync_all()?;
            File::open(&directory)?.sync_all()?;
            Ok(json!({
                "metadata": metadata, "preview": preview,
                "archive": {
                    "file": name, "pin_file": pin_name,
                    "pin_sha256": kinetra_protocol::learning_content_digest(&text),
                    "model_attempt": attempt, "candidate_index": index,
                    "task_id": pin["task_id"], "session_id": pin["session_id"],
                    "selected_task_association_only": true
                },
                "complete_document_in_model": false, "reference_activated": false,
                "source_authenticated": false, "execution_authority": false
            }))
        }).await?.map_err(|e| -> Box<dyn std::error::Error> { e })?;
        if Instant::now() >= deadline {
            return Err("original research deadline expired during source retention".into());
        }
        Ok(result)
    }
}
#[cfg(test)]
#[path = "learning_context_document_tests.rs"]
mod tests;
