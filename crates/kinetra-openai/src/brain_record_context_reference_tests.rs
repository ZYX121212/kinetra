//! Resealed, internally consistent Context/model/Worker history must still link original Memory.
use super::*;
use kinetra_core::{
    ContextMemory, ContextMemoryData, ContextPacket, ContextPacketInput, ContextRecordReference,
};
use kinetra_protocol::{AgentContextQueryResponse, ContextArchive, ContextQueryOutcome};
fn altered(archive: &ContextQueryArchive) -> ContextQueryArchive {
    let ContextQueryOutcome::Response(response) = archive.outcome() else {
        panic!("original available Context");
    };
    let packet = response.archive().recorded_packet();
    let memory = packet.memory();
    let reference = memory.reference().expect("original nested Memory query");
    let mut digest = reference.digest();
    digest.rotate_left(1);
    assert_ne!(digest, reference.digest());
    let changed = ContextMemory::new(ContextMemoryData {
        charge: memory.charge().expect("original paid query"),
        query: memory.query().expect("original query"),
        reference: ContextRecordReference::new(reference.cause(), reference.version(), digest)
            .expect("structurally valid reference"),
        queried_at: memory.queried_at().expect("original completion"),
        loaded_generation: memory.loaded_generation().expect("original load"),
        checked_generation: memory.checked_generation().expect("current read"),
        entries: memory.entries(),
        omitted: memory.omitted_count(),
        exclusions: memory.exclusions(),
    })
    .expect("valid historical domain contract, not integrity of referenced query");
    let world = packet
        .world()
        .iter()
        .map(|entity| entity.selection())
        .collect::<Vec<_>>();
    let bulk = packet
        .bulk()
        .iter()
        .map(|entry| entry.descriptor())
        .collect::<Vec<_>>();
    let packet = ContextPacket::new(ContextPacketInput {
        id: packet.id(),
        original: packet.original(),
        scope: packet.scope(),
        at: packet.assembled_at(),
        conditions: packet.conditions(),
        retention_now: packet.retention_now(),
        control_frame: packet.control_frame(),
        minimum_confidence: packet.minimum_confidence(),
        scene_revision: packet.scene_revision(),
        progress: packet.progress().clone(),
        robot: packet.robot().cloned(),
        world: &world,
        capabilities: packet.capabilities(),
        receipts: packet.receipts(),
        bulk: &bulk,
        memory: changed,
        omissions: packet.omissions(),
    })
    .expect("complete resealed Context contract");
    ContextQueryArchive::new(ContextQueryOutcome::Response(Box::new(
        AgentContextQueryResponse::new(
            response.request().clone(),
            response.ordinal(),
            response.wall_elapsed(),
            ContextArchive::new(packet),
        )
        .expect("complete valid query"),
    )))
}
fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .flat_map(|byte| {
            let digits = b"0123456789abcdef";
            [
                char::from(digits[usize::from(byte >> 4)]),
                char::from(digits[usize::from(byte & 15)]),
            ]
        })
        .collect()
}
pub(super) fn refuse_resealed_nested_reference(
    f: &Fixture,
    close: &TaskCommandCloseRecord,
    records: &[TaskCommandRecord],
    original: &TaskDeclaration,
    scope: MemoryScope,
    queries: &[MemoryQueryArchive],
    contexts: &[ContextQueryArchive],
) {
    let (selected, attempt, response, old) = selected(f, records, original, scope, contexts);
    let replacement = altered(&contexts[selected]);
    let bytes = replacement.encode().expect("canonical replacement query");
    assert_eq!(
        ContextQueryArchive::decode_with_digest(&bytes)
            .expect("reopened valid archive")
            .0,
        replacement
    );
    let mut changed_records = records.to_vec();
    let record = &changed_records[response];
    let E::Response { bytes: raw, .. } = record.event() else {
        panic!("actual response");
    };
    let mut bridge: serde_json::Value =
        serde_json::from_str(raw).expect("complete original bridge");
    bridge["context_query_archive_hex"] = json!(hex(&bytes));
    let raw = bridge.to_string();
    let feedback =
        crate::context_tool_feedback(&raw, original, scope).expect("valid replacement projection");
    assert_eq!(
        old.len(),
        feedback.len(),
        "same original message estimates; only nested digest is resealed"
    );
    changed_records[response] = TaskCommandRecord::new(
        record.scope(),
        record.sequence(),
        record.input_index(),
        record.received_at(),
        record.recorded_at(),
        E::Response {
            bytes: raw,
            original_input: None,
        },
    )
    .expect("valid resealed Worker stage");
    super::super::super::super::history_tests::repair(
        f,
        &format!("attempt-{attempt:02}-tool-result.json"),
        |frame| {
            frame.payload["original_result"] = json!(feedback);
        },
    );
    for index in attempt + 1..history(f).closure().attempts() {
        super::super::super::super::history_tests::repair(
            f,
            &format!("attempt-{index:02}-request.json"),
            |frame| {
                super::super::super::super::history_tests::refresh_window_from_journal(f, frame);
            },
        );
    }
    let mut independent = contexts.to_vec();
    independent[selected] = replacement;
    let h = history(f);
    h.verify_worker_feedback(close, &changed_records)
        .expect("internally consistent model/Worker/action history remains valid");
    assert!(
        h.verify_worker_context_observations(
            close,
            &changed_records,
            original,
            scope,
            queries,
            &independent
        )
        .is_err(),
        "matching resealed Context/model/Worker bytes cannot replace original Memory reference"
    );
}

fn selected(
    f: &Fixture,
    records: &[TaskCommandRecord],
    original: &TaskDeclaration,
    scope: MemoryScope,
    contexts: &[ContextQueryArchive],
) -> (usize, u16, usize, String) {
    let selected = contexts
        .iter()
        .position(|archive| match archive.outcome() {
            ContextQueryOutcome::Response(r) => {
                r.archive().recorded_packet().memory().reference().is_some()
            }
            ContextQueryOutcome::Rejected(_) => false,
        })
        .expect("actual delivered Context with original nested reference");
    let encoded = hex(&contexts[selected].encode().expect("original Context"));
    let response = records.iter().position(|r| match r.event() {
        E::Response { bytes, original_input: None } => serde_json::from_str::<serde_json::Value>(bytes).expect("original bridge")["context_query_archive_hex"] == encoded,
        _ => false,
    }).expect("exact original Worker delivery");
    let E::Response { bytes, .. } = records[response].event() else {
        panic!("original response")
    };
    let old = crate::context_tool_feedback(bytes, original, scope).expect("original projection");
    let attempts = history(f).closure().attempts();
    let matching = (0..attempts)
        .filter(|attempt| {
            f.read(&format!("attempt-{attempt:02}-tool-result.json"))
                .payload()["original_result"]
                == old
        })
        .collect::<Vec<_>>();
    assert_eq!(matching.len(), 1, "exact selected model result");
    (selected, matching[0], response, old)
}
