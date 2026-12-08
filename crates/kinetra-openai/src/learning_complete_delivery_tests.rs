//! Reopen the unmodified real r60 cancellation; no provider, new task or motion.
use crate::{BrainClosedHistory, BrainRecord, BrainRecordKind, BrainRecordScope};
use kinetra_core::{ClockId, MemoryScope, RobotId, TaskBudgetContract};
use runifold::model::{ContentPart, ModelResponse};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
struct Original {
    directory: PathBuf,
    data: Value,
}
impl Original {
    fn reopen() -> Self {
        let data: Value = serde_json::from_str(include_str!(
            "learning_complete_delivery_actual_cancel.json"
        ))
        .expect("original r60");
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "kinetra-r60-full-delivery-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir(&directory).expect("exclusive fixture");
        for (name, raw) in data["model_files"].as_object().expect("files") {
            assert!(
                std::path::Path::new(name)
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_)))
            );
            let text = raw.as_str().expect("original UTF8");
            assert_eq!(
                kinetra_protocol::learning_content_digest(text),
                data["sha256"][name]
            );
            let p = directory.join(name);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("directories");
            std::fs::write(p, text).expect("original bytes");
        }
        Self { directory, data }
    }
    fn history(&self) -> (BrainClosedHistory, kinetra_core::DanceTaskDeclaration) {
        let original = crate::learning_context_declaration(
            self.data["model_files"]["learning-wires/bootstrap-00.wire.json"]
                .as_str()
                .expect("bootstrap"),
        )
        .expect("task");
        let header: Value = serde_json::from_str(
            self.data["model_files"]["root.json"]
                .as_str()
                .expect("root"),
        )
        .expect("header");
        let scope = BrainRecordScope::new(original.identity().id(), original.identity().session())
            .expect("scope");
        let clock = ClockId::new(
            u128::from_str_radix(header["clock"].as_str().expect("clock"), 16).expect("hex"),
        )
        .expect("clock ID");
        let root =
            BrainRecord::read(&self.directory.join("root.json"), scope, clock).expect("root");
        let close =
            BrainRecord::read(&self.directory.join("close.json"), scope, clock).expect("close");
        assert_eq!(root.payload()["message_window_profile"]["version"], 41);
        (
            BrainClosedHistory::read_from(&root, &close, &self.directory, scope, clock)
                .expect("closed original"),
            original,
        )
    }
    fn wires(&self, kind: &str) -> Vec<String> {
        self.data["model_files"]
            .as_object()
            .expect("files")
            .iter()
            .filter(|(k, _)| {
                k.starts_with(&format!("learning-wires/{kind}-")) && k.ends_with(".wire.json")
            })
            .map(|(_, v)| v.as_str().expect("raw").to_owned())
            .collect()
    }
}
impl Drop for Original {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}
#[test]
fn complete_real_r60_context_evidence_and_memory_delivery_reopens_without_rewriting_cancel() {
    let fixture = Original::reopen();
    let (history, original) = fixture.history();
    let proof = history.verify().expect("original20 inputs and decisions");
    assert_eq!(
        (proof.accepted_decisions(), proof.reserved_tokens()),
        (20, 200_000)
    );
    let contexts = fixture.wires("context");
    let reads = fixture.wires("evidence");
    let memory = fixture.wires("memory");
    let scope = MemoryScope::new(
        original.identity().principal(),
        RobotId::new(77).expect("robot"),
    )
    .expect("memory scope");
    let delivery = history
        .verify_learning_evidence_results(&original, &contexts, &reads, Some((scope, &memory)))
        .expect("full original replies or exact compact views");
    assert_eq!(
        (
            delivery.contexts(),
            delivery.reads(),
            delivery.available_slices(),
            delivery.memory_reads()
        ),
        (4, 9, 8, 1)
    );
    if let Some(path) = std::env::var_os("KINETRA_COMPLETE_DELIVERY_EVIDENCE") {
        std::fs::write(path,json!({"verified":true,"original_profile":41,"accepted_decisions":20,"original_reserved_tokens":200_000,"contexts":delivery.contexts(),"reads":delivery.reads(),"available_slices":delivery.available_slices(),"memory_reads":delivery.memory_reads(),"cancelled_task_not_resumed":true,"provider_calls":0,"new_reservations":0,"motion":false}).to_string()).expect("evidence");
    }
}
#[test]
fn full_reply_fallback_still_refuses_changed_bytes_and_foreign_call_identity() {
    let fixture = Original::reopen();
    let (history, _) = fixture.history();
    let response: ModelResponse = serde_json::from_value(
        history
            .record(10, BrainRecordKind::Response)
            .expect("response")
            .payload()
            .clone(),
    )
    .expect("response value");
    let call = response
        .content
        .iter()
        .find_map(|p| {
            if let ContentPart::ToolCall(c) = p {
                Some(c)
            } else {
                None
            }
        })
        .expect("evidence call");
    let raw = history
        .record(10, BrainRecordKind::ToolResult)
        .expect("original")
        .payload()["original_result"]
        .as_str()
        .expect("raw");
    crate::learning_memory_history::require_next(&history, 10, call, raw)
        .expect("entire original reply");
    let mut changed: Value = serde_json::from_str(raw).expect("reply");
    changed["worker_reply"]["evidence"]["content_utf8"] = json!("foreign bytes");
    assert!(
        crate::learning_memory_history::require_next(&history, 10, call, &changed.to_string())
            .is_err()
    );
    let mut foreign = call.clone();
    foreign.id.push_str("foreign");
    assert!(crate::learning_memory_history::require_next(&history, 10, &foreign, raw).is_err());
}
