use super::*;
use runifold::model::ToolSpec;
fn fixture() -> (Vec<Message>, ModelRequest) {
    let source: Value = serde_json::from_str(include_str!(
        "learning_evidence_actual_window22_messages.json"
    ))
    .expect("r19");
    (
        serde_json::from_value(source["original_messages"].clone()).expect("messages"),
        serde_json::from_value(source["recorded_v22_request"].clone()).expect("request"),
    )
}
fn build(messages: &[Message], mut request: ModelRequest) -> ModelRequest {
    let (projected, manifest) = history(messages).expect("history");
    request.messages = projected;
    request.metadata.insert(super::super::KEY.into(), manifest);
    attach(&mut request, messages).expect("attach");
    request
}
#[test]
fn query_contract_matches_configured_backend_at_current_function_without_changing_schema_or_query()
{
    let (messages, template) = fixture();
    let messages = messages[..4].to_vec();
    let (old_messages, old_manifest) =
        super::super::compact_decision_state::history(&messages).expect("legacy");
    let mut old = template.clone();
    old.messages = old_messages;
    old.metadata.insert(super::super::KEY.into(), old_manifest);
    let mut tools = old.tools.clone();
    for name in ["search_references", "read_memory"] {
        if !tools.iter().any(|t| t.name == name) {
            let values = crate::AllowedTools::new(&[if name == "read_memory" {
                crate::ToolKind::ReadMemory
            } else {
                crate::ToolKind::SearchReferences
            }])
            .expect("tool");
            tools.extend(values.schemas().into_iter().map(|schema| ToolSpec {
                name: name.into(),
                description: String::new(),
                input_schema: schema["parameters"].clone(),
                output_schema: None,
                metadata: std::collections::BTreeMap::new(),
            }));
        }
    }
    old.tools = tools;
    old.tool_choice = runifold::model::ToolChoice::Required;
    // Regenerate the prior current offer for this controlled original tool surface.
    old.messages.truncate(3);
    super::super::decision_state::attach(&mut old, &messages).expect("legacy offer");
    let request = build(&messages, old.clone());
    assert_eq!(request.messages, old.messages);
    assert_eq!(request.tool_choice, old.tool_choice);
    assert_eq!(request.generation, old.generation);
    for (a, b) in request.tools.iter().zip(&old.tools) {
        let mut expected = b.clone();
        expected.description = a.description.clone();
        assert_eq!(*a, expected);
    }
    let search = request
        .tools
        .iter()
        .find(|t| t.name == "search_references")
        .expect("search");
    let caps = capabilities().expect("configured");
    assert!(
        search.description.contains(
            caps["readme_content_qualifier"]
                .as_str()
                .expect("qualifier")
        )
    );
    assert!(search.description.contains("not general web search"));
    assert!(search.description.contains("4096 bytes"));
    assert!(search.description.contains("sent unchanged"));
    assert!(
        search
            .description
            .contains("repository KB, not README bytes")
    );
    let memory = request
        .tools
        .iter()
        .find(|t| t.name == "read_memory")
        .expect("memory");
    assert!(memory.description.contains("COMPLETE literal substring"));
    assert!(memory.description.contains("cold Expired refusal"));
    assert!(request.tools.iter().all(
        |t| !t.description.contains("Geonhee") && !t.description.contains("stopped-motion-v1")
    ));
    let (expected, manifest) = view(&request, &messages).expect("derive");
    assert_eq!(expected, request.messages);
    assert_eq!(manifest, request.metadata[super::super::KEY]);
    crate::brain::input_budget::request_record(&request).expect("original input guard");
    if let Some(path) = std::env::var_os("KINETRA_QUERY_CONTRACT_EVIDENCE") {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .expect("exclusive controlled evidence");
        let value = json!({"controlled":true,"actual_provider":false,"configured_contract":caps,"original_messages":messages,"legacy_request":old,"current_request":request,"execution_authority":false});
        file.write_all(
            serde_json::to_string(&value)
                .expect("controlled JSON")
                .as_bytes(),
        )
        .expect("save controlled evidence");
    }
}
#[test]
fn query_contract_refuses_description_metadata_schema_and_resealed_proof_substitution() {
    let (messages, template) = fixture();
    let request = build(&messages, template);
    for variant in 0..4 {
        let mut changed = request.clone();
        match variant {
            0 => changed.tools[0].description.push_str(" forged permission"),
            1 => {
                changed.tools[0]
                    .metadata
                    .insert("authority".into(), json!(true));
            }
            2 => changed.tools[0].output_schema = Some(json!({})),
            _ => {
                changed.metadata.get_mut(super::super::KEY).expect("proof")["query_contract"]["configured_research_contract_sha256"] =
                    json!("forged");
            }
        }
        let result = view(&changed, &messages);
        if let Ok((expected, proof)) = result {
            assert!(super::super::compare_request(&changed, &expected, Some(&proof)).is_err());
        }
    }
}
