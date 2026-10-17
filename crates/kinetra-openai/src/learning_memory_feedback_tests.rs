//! CP62 prepared sources plus explicitly reconstructed bootstrap/wire metadata; no model claim.
use super::*;
const BOOTSTRAP: &str = include_str!("learning_memory_bootstrap.json");
const FIRST: &str = include_str!("learning_memory_first.json");
const FAILURE: &str = include_str!("learning_memory_failure.json");
fn binding() -> LearningMemoryBinding {
    LearningMemoryBinding::from_bootstrap(BOOTSTRAP, RobotId::new(77).expect("operator robot"))
        .expect("original binding")
}
#[test]
fn compact_projection_keeps_decoded_history_and_original_digest_without_duplicate_bytes() {
    let terms = MemorySearchTerms::new("stopped-motion-v1").expect("terms");
    let original = primed().project(FAILURE, &terms).expect("v1 projection");
    let compact = primed()
        .project_compact(FAILURE, &terms)
        .expect("v2 projection");
    let mut original_value: Value = serde_json::from_str(&original).expect("original");
    let compact_value: Value = serde_json::from_str(&compact).expect("compact");
    let removed = original_value["learning_memory"]["receipt"]
        .as_object_mut()
        .expect("receipt")
        .remove("memory_archive_hex")
        .expect("original full encoded archive");
    original_value["projection_profile"] = json!("learning-memory-compact-v2");
    assert_eq!(original_value, compact_value);
    assert!(removed.as_str().expect("hex").len() > 3000);
    assert!(compact.len() + 3000 < original.len());
    // Corrupt archives are still checked before omission and do not advance counters.
    let mut corrupted: Value = serde_json::from_str(FAILURE).expect("source");
    reseal(&mut corrupted, |v| v["memory_archive_hex"] = json!("00"));
    let mut b = primed();
    assert!(b.project_compact(&corrupted.to_string(), &terms).is_err());
    assert!(b.project_compact(FAILURE, &terms).is_ok());
    assert!(b.project_compact(FAILURE, &terms).is_err());
    println!(
        "learning_memory_compact_v2 complete_decoded_history=true original_digest=true duplicate_hex_omitted=true corrupt_source=refused counters_atomic=true original_limits=true provider=none"
    );
}
fn primed() -> LearningMemoryBinding {
    let mut b = binding();
    b.project(FIRST, &MemorySearchTerms::new("World").expect("terms"))
        .expect("first original charge");
    b
}
fn reseal(wire: &mut Value, change: impl FnOnce(&mut Value)) {
    let mut payload: Value = serde_json::from_str(
        wire["memory_query_archive"]["payload"]
            .as_str()
            .expect("payload"),
    )
    .expect("receipt");
    change(&mut payload);
    let text = serde_json::to_string(&payload).expect("canonical");
    wire["memory_query_archive"]["payload"] = json!(text);
    wire["memory_query_archive"]["sha256"] = json!(digest(text.as_bytes()).expect("SHA"));
    let envelope = wire["memory_query_archive"].clone();
    let status = wire["status"].clone();
    payload
        .as_object_mut()
        .expect("object")
        .remove("memory_archive_hex");
    payload["memory_query_archive"] = envelope;
    payload["status"] = status;
    *wire = payload;
}
#[test]
fn learning_memory_projection_keeps_original_failure_scope_time_and_all_metadata_without_authority()
{
    let mut b = primed();
    let result = b
        .project(
            FAILURE,
            &MemorySearchTerms::new("stopped-motion-v1").expect("terms"),
        )
        .expect("full original failure");
    let value: Value = serde_json::from_str(&result).expect("projection");
    assert_eq!(
        value["learning_memory"]["snapshot"]["records"][0]["evidence"],
        3
    );
    assert_eq!(
        value["learning_memory"]["snapshot"]["records"][0]["sources"][0]["recorded_at"]["nanos"],
        8_505_413_665_u64
    );
    assert_eq!(value["learning_memory"]["receipt"]["memory_ordinal"], 2);
    assert_eq!(value["learning_memory"]["receipt"]["query_ordinal"], 3);
    assert_eq!(value["historical_record"], true);
    assert_eq!(value["execution_authority"], false);
    assert_eq!(value["current_observation"], false);
    assert_eq!(value["producer_authenticated"], false);
    assert!(
        b.project(
            FAILURE,
            &MemorySearchTerms::new("stopped-motion-v1").expect("terms")
        )
        .is_err()
    );
    println!(
        "learning_memory_projection original_failure=true original_scope_time=true complete_snapshot=true no_current_observation=true no_authority=true repeated_charge=refused provider=none"
    );
}
#[test]
fn learning_memory_projection_rejects_resealed_task_budget_time_scope_charge_and_permission_changes_atomically()
 {
    let changes: [fn(&mut Value); 10] = [
        |v| v["task_id"] = json!(format!("{:032x}", 99)),
        |v| v["robot_id"] = json!(format!("{:032x}", 78)),
        |v| v["original_limits"]["queries"] = json!(49),
        |v| v["query_id"] = json!(format!("{:032x}", 9)),
        |v| v["completed_at_nanos"] = v["deadline_nanos"].clone(),
        |v| v["body_version"] = json!(2),
        |v| v["execution_authority"] = json!(true),
        |v| v["caller_delivery_verified"] = json!(true),
        |v| v["query"] = json!("other"),
        |v| v["unexpected"] = json!(true),
    ];
    for change in changes {
        let mut b = primed();
        let mut wire: Value = serde_json::from_str(FAILURE).expect("wire");
        reseal(&mut wire, change);
        assert!(
            b.project(
                &wire.to_string(),
                &MemorySearchTerms::new("stopped-motion-v1").expect("terms")
            )
            .is_err()
        );
        assert!(
            b.project(
                FAILURE,
                &MemorySearchTerms::new("stopped-motion-v1").expect("terms")
            )
            .is_ok()
        );
    }
    println!(
        "learning_memory_projection_fault resealed_variants=10 binding_checked=true counters_atomic=true no_empty_fallback=true provider=none"
    );
}
#[test]
fn learning_memory_projection_refuses_ambiguous_payloads_inconsistent_wire_and_snapshot_scope() {
    let mut b = primed();
    let mut wire: Value = serde_json::from_str(FAILURE).expect("wire");
    wire["health"] = json!("Unavailable");
    assert!(
        b.project(
            &wire.to_string(),
            &MemorySearchTerms::new("stopped-motion-v1").expect("terms")
        )
        .is_err()
    );
    let mut wire: Value = serde_json::from_str(FAILURE).expect("wire");
    let text = wire["memory_query_archive"]["payload"]
        .as_str()
        .expect("payload")
        .replacen('{', "{\"health\":\"Available\",", 1);
    wire["memory_query_archive"]["payload"] = json!(text);
    wire["memory_query_archive"]["sha256"] = json!(digest(text.as_bytes()).expect("SHA"));
    assert!(
        b.project(
            &wire.to_string(),
            &MemorySearchTerms::new("stopped-motion-v1").expect("terms")
        )
        .is_err()
    );
    assert!(
        binding()
            .project(
                FAILURE,
                &MemorySearchTerms::new("stopped-motion-v1").expect("terms")
            )
            .is_err()
    );
    assert!(
        b.project(
            &" ".repeat(16385),
            &MemorySearchTerms::new("").expect("terms")
        )
        .is_err()
    );
}
#[test]
fn learning_memory_bootstrap_refuses_legacy_disabled_foreign_epoch_and_extended_limits() {
    for change in [
        |v: &mut Value| {
            v.as_object_mut().expect("object").remove("principal_id");
        },
        |v: &mut Value| v["memory_enabled"] = json!(false),
        |v: &mut Value| v["clock_id"] = json!(format!("{:032x}", 8)),
        |v: &mut Value| v["video_learning"] = json!(true),
    ] {
        let mut value: Value = serde_json::from_str(BOOTSTRAP).expect("fixture");
        change(&mut value);
        assert!(
            LearningMemoryBinding::from_bootstrap(
                &value.to_string(),
                RobotId::new(77).expect("robot")
            )
            .is_err()
        );
    }
}
