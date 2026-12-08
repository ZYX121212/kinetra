//! Typed selection surface only; no implicit dispatch or access/actuator authority.
use super::*;
fn selection() -> Value {
    json!({"context_id":format!("{:032x}",7),"source_index":2,"source_sha256":vec![9;32],"offset":13,"maximum_bytes":257})
}
#[test]
fn evidence_tool_preserves_closed_typed_selection_and_exact_schema() {
    let tools = AllowedTools::new(&[ToolKind::ReadEvidence]).expect("explicit tool");
    let arguments = selection();
    let call = tools
        .parse(
            "read_evidence",
            &arguments.to_string(),
            "original-evidence-call",
        )
        .expect("typed read");
    let ToolArguments::ReadEvidence(request) = call.arguments() else {
        panic!("typed evidence request")
    };
    assert_eq!(
        serde_json::to_value(request).expect("canonical request"),
        arguments
    );
    assert_eq!(call.call_id(), "original-evidence-call");
    let schema = &tools.schemas()[0];
    assert_eq!(schema["name"], "read_evidence");
    assert_eq!(schema["parameters"]["additionalProperties"], false);
    assert_eq!(
        schema["parameters"]["required"]
            .as_array()
            .expect("all selection fields")
            .len(),
        5
    );
    assert_eq!(
        schema["parameters"]["properties"]["maximum_bytes"]["maximum"],
        4096
    );
    assert_eq!(
        schema["parameters"]["properties"]["offset"]["maximum"],
        kinetra_protocol::MAX_LEARNING_CONTEXT_REPLY_BYTES
    );
}
#[test]
fn evidence_tool_denies_paths_authority_ambiguous_or_unbounded_selections() {
    let tools = AllowedTools::new(&[ToolKind::ReadEvidence]).expect("explicit tool");
    for (name, value) in [
        ("context_id", json!("A".repeat(32))),
        ("context_id", json!("0".repeat(32))),
        ("source_index", json!(16)),
        ("source_index", json!(-1)),
        ("source_sha256", json!(vec![0; 32])),
        ("source_sha256", json!(vec![1; 33])),
        ("source_sha256", json!(vec![256; 32])),
        ("offset", json!(262_145)),
        ("offset", json!(-1)),
        ("maximum_bytes", json!(0)),
        ("maximum_bytes", json!(4097)),
        ("maximum_bytes", json!(1.5)),
    ] {
        let mut invalid = selection();
        invalid[name] = value;
        assert!(
            tools
                .parse("read_evidence", &invalid.to_string(), "read")
                .is_err(),
            "{name}"
        );
    }
    for extra in [
        "path",
        "url",
        "principal",
        "robot",
        "permit",
        "execution_authority",
    ] {
        let mut invalid = selection();
        invalid[extra] = json!("not allowed");
        assert!(
            tools
                .parse("read_evidence", &invalid.to_string(), "read")
                .is_err()
        );
    }
    for field in [
        "context_id",
        "source_index",
        "source_sha256",
        "offset",
        "maximum_bytes",
    ] {
        let mut invalid = selection();
        invalid.as_object_mut().expect("object").remove(field);
        assert!(
            tools
                .parse("read_evidence", &invalid.to_string(), "read")
                .is_err()
        );
    }
    let ambiguous = selection().to_string().replacen('{', "{\"offset\":0,", 1);
    assert!(tools.parse("read_evidence", &ambiguous, "read").is_err());
    assert!(
        AllowedTools::new(&[ToolKind::ReadContext])
            .expect("old tool")
            .parse("read_evidence", &selection().to_string(), "read")
            .is_err()
    );
}
#[test]
fn legacy_learning_profiles_cannot_silently_enable_new_evidence_tool() {
    use crate::brain_record::profile::Mode;
    let tools = AllowedTools::new(&[ToolKind::ReadContext, ToolKind::ReadEvidence])
        .expect("explicit new surface");
    for mode in [
        Mode::Learning,
        Mode::LearningMemory,
        Mode::LearningMemoryCompact,
        Mode::LearningContext,
        Mode::LearningContextWindow,
        Mode::LearningContextRecovery,
    ] {
        assert!(
            mode.check_tools(&tools).is_err(),
            "old profile must refuse new tool"
        );
    }
}
