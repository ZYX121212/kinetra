use super::*;
use std::{
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
struct Directory(PathBuf, bool);
impl Directory {
    fn new(label: &str) -> Self {
        let external = std::env::var_os("KINETRA_RESEARCH_PREVIEW_EVIDENCE");
        let retained = external.is_some();
        let root = external.map_or_else(
            || {
                std::env::temp_dir().join(format!(
                    "kinetra-preview-{}-{}",
                    std::process::id(),
                    SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .expect("time")
                        .as_nanos()
                ))
            },
            PathBuf::from,
        );
        if retained {
            std::fs::create_dir_all(&root).expect("evidence root");
        }
        let path = if retained { root.join(label) } else { root };
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .expect("private task root");
        Self(path, retained)
    }
    fn binding(&self) -> Binding {
        Binding::with_evidence(
            include_str!("../../kinetra-openai/src/learning_context_actual_bootstrap.json"),
            self.0.clone(),
        )
        .expect("original task")
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        if !self.1 {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}
fn document() -> ResearchDocument {
    let text = "Controlled game catalog, not a motion lesson.\n".repeat(150);
    let query = "original topic";
    let url = "https://api.github.com/repos/owner/source/readme";
    let digest = kinetra_protocol::learning_content_digest(&text);
    let identity = json!({"version":1,"query":query,"source_url":url,"fetched_at_unix_millis":42,"document_bytes":text.len(),"content_sha256":digest});
    let handle = kinetra_protocol::learning_content_digest(&identity.to_string());
    let metadata = json!({"version":1,"handle":handle,"query":query,"source_url":url,"fetched_at_unix_millis":42,"document_bytes":text.len(),"content_sha256":digest,"retention":"Complete","evidence":"HistoricalUntrustedText","task_binding":"CallerMustBind","execution_authority":"None"});
    ResearchDocument::restore_complete(&metadata.to_string(), text.into_bytes())
        .expect("explicit untrusted archive fixture")
}
#[tokio::test]
async fn retained_rejected_source_is_exact_private_task_associated_and_only_previewed() {
    let dir = Directory::new("valid");
    let binding = dir.binding();
    let original = binding.original.identity();
    let value = binding
        .retain_research_document(5, 1, document(), Instant::now() + Duration::from_secs(3))
        .await
        .expect("retained");
    assert_eq!(value["reference_activated"], false);
    assert_eq!(value["complete_document_in_model"], false);
    assert_eq!(value["archive"]["candidate_index"], 1);
    assert_eq!(
        value["archive"]["task_id"],
        format!("{:032x}", original.id().as_u128())
    );
    let preview = value["preview"]["content_utf8"].as_str().expect("preview");
    assert!(preview.len() <= 512);
    assert_eq!(value["preview"]["reaches_end"], false);
    let body = dir
        .0
        .join("research-documents")
        .join(value["archive"]["file"].as_str().expect("file"));
    let bytes = std::fs::read(&body).expect("exact source");
    assert_eq!(
        kinetra_protocol::learning_content_digest(std::str::from_utf8(&bytes).expect("utf8")),
        value["metadata"]["content_sha256"]
    );
    assert_eq!(
        std::fs::metadata(body)
            .expect("private file")
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    if dir.1 {
        std::fs::write(dir.0.join("controlled-preview.json"), value.to_string())
            .expect("controlled archive evidence");
    }
}
#[tokio::test]
async fn retention_rejects_invalid_order_deadline_and_existing_source_without_overwrite() {
    let dir = Directory::new("refusals");
    let binding = dir.binding();
    let deadline = Instant::now() + Duration::from_secs(3);
    for (attempt, index) in [(0, 0), (25, 0), (1, 2)] {
        assert!(
            binding
                .retain_research_document(attempt, index, document(), deadline)
                .await
                .is_err()
        );
    }
    assert!(
        binding
            .retain_research_document(1, 0, document(), Instant::now())
            .await
            .is_err()
    );
    binding
        .retain_research_document(1, 0, document(), deadline)
        .await
        .expect("first immutable file");
    let body = dir
        .0
        .join("research-documents/research-01-candidate-0.utf8");
    let before = std::fs::read(&body).expect("original");
    assert!(
        binding
            .retain_research_document(1, 0, document(), deadline)
            .await
            .is_err()
    );
    assert_eq!(std::fs::read(body).expect("still original"), before);
}
#[tokio::test]
async fn retention_uses_original_search_storage_bound_and_refuses_symlink_directory() {
    let dir = Directory::new("bounded");
    let binding = dir.binding();
    let deadline = Instant::now() + Duration::from_secs(10);
    let searches = binding.original.limits().searches();
    for attempt in 1..=searches {
        for index in 0..2 {
            binding
                .retain_research_document(attempt, index, document(), deadline)
                .await
                .expect("within original allowance storage");
        }
    }
    assert!(
        binding
            .retain_research_document(searches + 1, 0, document(), deadline)
            .await
            .is_err()
    );
    assert_eq!(
        std::fs::read_dir(dir.0.join("research-documents"))
            .expect("bounded files")
            .count(),
        usize::from(searches) * 4
    );
    let other = Directory::new("symlink");
    std::os::unix::fs::symlink(&dir.0, other.0.join("research-documents"))
        .expect("untrusted symlink");
    assert!(
        other
            .binding()
            .retain_research_document(1, 0, document(), deadline)
            .await
            .is_err()
    );
}
