use super::super::observation::HttpObservation;
use super::*;
use std::{collections::VecDeque, future::ready};
fn ok(bytes: &[u8]) -> Response {
    Response {
        http: Some(HttpObservation {
            status: 200,
            declared_bytes: Some(bytes.len() as u64),
            drained_bytes: Some(bytes.len()),
            utf8_body_sha256: std::str::from_utf8(bytes)
                .ok()
                .map(kinetra_protocol::learning_content_digest),
            fully_drained: true,
        }),
        body: Ok(bytes.to_vec()),
    }
}
fn page() -> Response {
    ok(br#"{"items":[{"private":false,"full_name":"owner/first"},{"private":false,"full_name":"owner/second"}],"total_count":2,"incomplete_results":false}"#)
}
async fn scripted(
    query: &str,
    responses: Vec<Response>,
) -> (
    Result<ResearchDocument, ResearchDocumentFetchFailure>,
    Vec<String>,
) {
    let mut pending = VecDeque::from(responses);
    let mut calls = Vec::new();
    let result = run(query, |endpoint| {
        calls.push(match endpoint {
            Endpoint::Repositories(q) => format!("query:{q}"),
            Endpoint::Readme(name) => format!("readme:{name}"),
        });
        ready(pending.pop_front().expect("finite original fetches"))
    })
    .await;
    (result, calls)
}
#[tokio::test]
async fn document_fetch_preserves_complete_large_text_query_url_and_handles_without_reference_promotion()
 {
    let query = "movement pattern in:readme size:<200";
    let text = "Raw complete movement reference\n".repeat(500);
    let (result, calls) = scripted(query, vec![page(), ok(text.as_bytes())]).await;
    let doc = result.expect("whole large document");
    assert!(doc.metadata().document_bytes() > 4096);
    assert_eq!(doc.metadata().query(), query);
    assert_eq!(
        doc.metadata().source_url(),
        "https://api.github.com/repos/owner/first/readme"
    );
    assert_eq!(
        doc.metadata().content_sha256(),
        kinetra_protocol::learning_content_digest(&text)
    );
    assert_eq!(
        calls,
        vec![format!("query:{query}"), "readme:owner/first".into()]
    );
    if let Some(path) = std::env::var_os("KINETRA_RESEARCH_DOCUMENT_EVIDENCE") {
        use std::io::Write;
        let mut slices = Vec::new();
        let mut offset = 0;
        loop {
            let slice = doc
                .read_slice(doc.metadata().handle(), offset, 512)
                .expect("source read");
            offset = slice.next_offset();
            let end = slice.reaches_end();
            slices.push(slice);
            if end {
                break;
            }
        }
        let value = serde_json::json!({"controlled_transport":true,"actual_http":false,"query":query,"calls":calls,"metadata":doc.metadata(),"slices":slices,"task_scope_bound":false,"model_calls":0,"new_execution":false});
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .expect("exclusive controlled document");
        f.write_all(value.to_string().as_bytes())
            .expect("save controlled source");
    }
}
#[tokio::test]
async fn document_fetch_rejects_invalid_queries_before_any_request() {
    for query in [String::new(), "x".repeat(257), "bad\nquery".to_owned()] {
        let (result, calls) = scripted(&query, vec![]).await;
        let error = result.expect_err("invalid query");
        assert!(calls.is_empty());
        assert_eq!(error.category(), ResearchError::Query);
        let d = serde_json::to_value(error.diagnostics()).expect("v2 diagnostics");
        assert_eq!(d["version"], 2);
        assert_eq!(d["maximum_complete_document_bytes"], 65536);
        assert_eq!(d["repository_page"]["http"], serde_json::Value::Null);
    }
}
#[tokio::test]
async fn document_fetch_only_uses_original_second_candidate_after_unusable_first() {
    let (result, calls) = scripted(
        "topic",
        vec![page(), ok(&[0xff]), ok(b"second complete source")],
    )
    .await;
    let doc = result.expect("original second source");
    assert_eq!(
        doc.metadata().source_url(),
        "https://api.github.com/repos/owner/second/readme"
    );
    assert_eq!(calls.len(), 3);
}
#[tokio::test]
async fn document_fetch_keeps_unknown_transport_and_oversized_complete_source_failures_bounded() {
    let (result, calls) = scripted(
        "topic",
        vec![
            page(),
            Response {
                http: None,
                body: Err(ResearchError::Unavailable),
            },
            ok(&vec![b'x'; 65537]),
        ],
    )
    .await;
    let failure = result.expect_err("no excerpt");
    assert_eq!(calls.len(), 3);
    let d = serde_json::to_value(failure.diagnostics()).expect("observed failures");
    assert_eq!(d["version"], 2);
    assert_eq!(d["maximum_response_bytes"], 65536);
    assert_eq!(d["maximum_complete_document_bytes"], 65536);
    assert_eq!(d["readmes"][0]["http"], serde_json::Value::Null);
    assert_eq!(d["readmes"][0]["outcome"], "Transport");
    assert_eq!(d["readmes"][1]["outcome"], "TooLargeForCompleteRetention");
    assert!(format!("{failure}").len() < 200);
    assert!(!d.to_string().contains(&"x".repeat(100)));
}
#[tokio::test]
async fn document_fetch_page_failure_never_contacts_readmes_or_hides_original_status() {
    let (result, calls) = scripted(
        "topic",
        vec![Response {
            http: Some(HttpObservation {
                status: 429,
                declared_bytes: None,
                drained_bytes: None,
                utf8_body_sha256: None,
                fully_drained: false,
            }),
            body: Err(ResearchError::Unavailable),
        }],
    )
    .await;
    let failure = result.expect_err("page failure");
    assert_eq!(calls, vec!["query:topic"]);
    let d = serde_json::to_value(failure.diagnostics()).expect("diagnostics");
    assert_eq!(d["kind"], "HttpStatus");
    assert_eq!(d["repository_page"]["http"]["status"], 429);
    assert_eq!(
        d["repository_page"]["http"]["drained_bytes"],
        serde_json::Value::Null
    );
}
