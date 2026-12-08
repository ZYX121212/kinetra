//! Scripted transport observations; no actual retrieval or source authentication claims.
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
fn failed(status: Option<u16>, declared: Option<u64>, error: ResearchError) -> Response {
    Response {
        http: status.map(|status| HttpObservation {
            status,
            declared_bytes: declared,
            drained_bytes: None,
            utf8_body_sha256: None,
            fully_drained: false,
        }),
        body: Err(error),
    }
}
fn two() -> Response {
    ok(br#"{"items":[{"private":false,"full_name":"owner/one"},{"private":false,"full_name":"owner/two"}],"total_count":2,"incomplete_results":false}"#)
}
async fn scripted(
    query: &str,
    responses: Vec<Response>,
) -> (
    Result<FetchedLearningReference, ResearchFailure>,
    Vec<String>,
) {
    let mut responses = VecDeque::from(responses);
    let mut calls = Vec::new();
    let result = run(query, |endpoint| {
        calls.push(match endpoint {
            Endpoint::Repositories(query) => format!("query:{query}"),
            Endpoint::Readme(name) => format!("readme:{name}"),
        });
        ready(
            responses
                .pop_front()
                .expect("no extra request or hidden retry"),
        )
    })
    .await;
    if let Err(failure) = &result {
        retain_scripted(query, &calls, failure);
    }
    (result, calls)
}
fn retain_scripted(query: &str, calls: &[String], failure: &ResearchFailure) {
    use std::io::Write;
    let Some(directory) = std::env::var_os("KINETRA_RESEARCH_DIAGNOSTICS_EVIDENCE") else {
        return;
    };
    let directory = std::path::PathBuf::from(directory);
    std::fs::create_dir_all(&directory).expect("controlled evidence directory");
    let value = serde_json::json!({"controlled_transport":true,"actual_http":false,"query":query,"calls":calls,
        "legacy_category":format!("{:?}",failure.category()),"reason":failure.to_string(),"diagnostics":failure.diagnostics()});
    let text = value.to_string();
    let file = directory.join(format!(
        "{}.json",
        kinetra_protocol::learning_content_digest(&text)
    ));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)
    {
        Ok(mut f) => f
            .write_all(text.as_bytes())
            .expect("original controlled case"),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => assert_eq!(
            std::fs::read_to_string(file).expect("same immutable case"),
            text
        ),
        Err(e) => panic!("controlled evidence publication: {e}"),
    }
}
#[tokio::test]
async fn observed_invalid_queries_make_no_requests_and_keep_observations_unknown() {
    for query in [String::new(), "x".repeat(257), "line\nbreak".into()] {
        let (result, calls) = scripted(&query, vec![]).await;
        let failure = result.expect_err("invalid query");
        assert_eq!(failure.kind(), Kind::InvalidQuery);
        assert_eq!(failure.category(), ResearchError::Query);
        assert!(calls.is_empty());
        let d = serde_json::to_value(failure.diagnostics()).expect("diagnostics");
        assert!(d["repository_page"]["http"].is_null());
        assert!(d["repository_page"]["returned_items"].is_null());
    }
}
#[tokio::test]
async fn observed_empty_page_preserves_exact_query_and_page_only_absence() {
    let query = "original topic and constraints";
    let (result, calls) = scripted(
        query,
        vec![ok(
            br#"{"items":[],"total_count":0,"incomplete_results":false}"#,
        )],
    )
    .await;
    let failure = result.expect_err("empty page");
    assert_eq!(failure.kind(), Kind::NoEligibleRepository);
    assert_eq!(calls, vec![format!("query:{query}")]);
    let d = serde_json::to_value(failure.diagnostics()).expect("diagnostics");
    assert_eq!(d["repository_page"]["returned_items"], 0);
    assert_eq!(d["repository_page"]["eligible_public_candidates"], 0);
    assert_eq!(d["repository_page"]["reported_total_count"], 0);
    assert_eq!(d["repository_page"]["reported_incomplete_results"], false);
    assert_eq!(d["execution_authority"], false);
    assert_eq!(d["producer_authenticated"], false);
    assert!(failure.to_string().contains("1-3 topic keywords"));
    assert!(failure.to_string().contains("this page"));
    assert!(failure.to_string().len() <= 256);
}
#[tokio::test]
async fn observed_malformed_and_ineligible_pages_are_distinct_without_path_requests() {
    for bytes in [
        b"not json".as_slice(),
        br#"{"items":[{},{},{}]}"#.as_slice(),
    ] {
        let (result, calls) = scripted("topic", vec![ok(bytes)]).await;
        let failure = result.expect_err("malformed page");
        assert_eq!(failure.kind(), Kind::MalformedRepositoryPage);
        assert_eq!(calls.len(), 1);
        assert!(serde_json::to_value(failure.diagnostics()).expect("diagnostics")["repository_page"]["returned_items"].is_null());
    }
    let (result,calls)=scripted("topic",vec![ok(br#"{"items":[{"private":true,"full_name":"private/repo"},{"private":false,"full_name":"../secret"}]}"#)]).await;
    let failure = result.expect_err("no eligible public page candidates");
    assert_eq!(failure.kind(), Kind::NoEligibleRepository);
    assert_eq!(calls.len(), 1);
    let d = serde_json::to_value(failure.diagnostics()).expect("diagnostics");
    assert_eq!(d["repository_page"]["returned_items"], 2);
    assert_eq!(d["repository_page"]["eligible_public_candidates"], 0);
    assert!(d["repository_page"]["reported_total_count"].is_null());
}
#[tokio::test]
async fn observed_oversized_first_candidate_does_not_hide_complete_second_reference() {
    let complete = "Entire bounded UTF-8 reference 界.\n";
    let (result, calls) = scripted(
        "unchanged query",
        vec![
            two(),
            ok("x".repeat(4097).as_bytes()),
            ok(complete.as_bytes()),
        ],
    )
    .await;
    let reference = result.expect("second complete document");
    assert_eq!(
        calls,
        vec![
            "query:unchanged query",
            "readme:owner/one",
            "readme:owner/two"
        ]
    );
    assert_eq!(reference.content, complete);
    assert_eq!(
        reference.digest,
        kinetra_protocol::learning_content_digest(complete)
    );
    assert_eq!(
        reference.source_url,
        "https://api.github.com/repos/owner/two/readme"
    );
    assert!(!reference.truncated);
    reference.validate().expect("original wire bound");
}
#[tokio::test]
async fn observed_unretained_readmes_keep_sizes_utf8_and_drain_facts_without_bodies() {
    let secret = "remote-body-that-must-not-appear-in-diagnostics".repeat(100);
    let (result, calls) = scripted(
        "topic",
        vec![two(), ok(secret.as_bytes()), ok(&[0xff, 0xfe])],
    )
    .await;
    let failure = result.expect_err("no entire bounded document");
    assert_eq!(failure.kind(), Kind::NoRetainableReadme);
    assert_eq!(failure.category(), ResearchError::Content);
    assert_eq!(calls.len(), 3);
    let d = serde_json::to_value(failure.diagnostics()).expect("diagnostics");
    assert_eq!(d["readmes"].as_array().expect("at most two").len(), 2);
    assert_eq!(d["readmes"][0]["outcome"], "TooLargeForCompleteRetention");
    assert_eq!(d["readmes"][0]["http"]["drained_bytes"], secret.len());
    assert_eq!(d["readmes"][1]["outcome"], "InvalidUtf8");
    assert_eq!(d["readmes"][1]["http"]["fully_drained"], true);
    assert!(d["readmes"][1]["http"]["utf8_body_sha256"].is_null());
    assert!(!d.to_string().contains("remote-body-that-must-not-appear"));
    assert!(failure.to_string().len() <= 256);
}
#[tokio::test]
async fn observed_http_transport_and_capacity_remain_distinct_and_unknown_is_not_zero() {
    for (response, kind) in [
        (
            failed(Some(429), None, ResearchError::Unavailable),
            Kind::HttpStatus,
        ),
        (
            failed(Some(429), Some(65537), ResearchError::Unavailable),
            Kind::HttpStatus,
        ),
        (
            failed(None, None, ResearchError::Unavailable),
            Kind::Transport,
        ),
        (
            failed(Some(200), Some(65537), ResearchError::Unavailable),
            Kind::ResponseTooLarge,
        ),
        (
            failed(Some(200), None, ResearchError::Capacity),
            Kind::ResponseTooLarge,
        ),
    ] {
        let (result, calls) = scripted("topic", vec![response]).await;
        let failure = result.expect_err("failed page");
        assert_eq!(failure.kind(), kind);
        assert_eq!(calls.len(), 1);
        assert!(failure.to_string().len() <= 256);
        let d = serde_json::to_value(failure.diagnostics()).expect("diagnostics");
        assert!(d["repository_page"]["returned_items"].is_null());
        if !d["repository_page"]["http"].is_null() {
            assert!(d["repository_page"]["http"]["drained_bytes"].is_null());
            assert_eq!(d["repository_page"]["http"]["fully_drained"], false);
        }
    }
}
#[tokio::test]
async fn observed_readme_transport_failure_can_use_only_the_original_second_alternative() {
    let (result, calls) = scripted(
        "topic",
        vec![
            two(),
            failed(None, None, ResearchError::Unavailable),
            ok(b"finite complete reference"),
        ],
    )
    .await;
    assert!(result.is_ok());
    assert_eq!(calls.len(), 3);
    let (result, calls) = scripted(
        "topic",
        vec![two(), ok(b"first complete"), ok(b"must not fetch")],
    )
    .await;
    assert_eq!(result.expect("first candidate").content, "first complete");
    assert_eq!(calls.len(), 2);
}

#[tokio::test]
async fn observed_empty_http_rejected_and_oversized_readmes_stay_separate() {
    for (second, outcome) in [
        (ok(b" \n\t"), "Empty"),
        (
            failed(Some(404), Some(10), ResearchError::Unavailable),
            "HttpStatus",
        ),
        (
            failed(Some(200), Some(65537), ResearchError::Unavailable),
            "ResponseTooLarge",
        ),
    ] {
        let (result, calls) = scripted(
            "topic",
            vec![
                two(),
                failed(None, None, ResearchError::Unavailable),
                second,
            ],
        )
        .await;
        let failure = result.expect_err("no complete reference");
        assert_eq!(failure.kind(), Kind::NoRetainableReadme);
        assert_eq!(calls.len(), 3);
        let d = serde_json::to_value(failure.diagnostics()).expect("diagnostics");
        assert_eq!(d["readmes"][0]["outcome"], "Transport");
        assert_eq!(d["readmes"][1]["outcome"], outcome);
        assert_eq!(d["maximum_candidates"], 2);
        assert_eq!(d["maximum_response_bytes"], 65536);
        assert_eq!(d["maximum_complete_document_bytes"], 4096);
    }
}

#[tokio::test]
async fn observed_repository_qualifier_is_original_query_data_not_a_backend_rewrite() {
    let query = "movement idea in:readme";
    let (result, calls) = scripted(query, vec![ok(br#"{"items":[]}"#)]).await;
    assert_eq!(
        result.expect_err("empty page").kind(),
        Kind::NoEligibleRepository
    );
    assert_eq!(calls, vec![format!("query:{query}")]);
}

#[tokio::test]
async fn model_chosen_size_qualifier_is_sent_unchanged_and_never_guarantees_or_expands_retention() {
    let query = "movement pattern in:readme size:<4";
    let (result, calls) = scripted(
        query,
        vec![two(), ok(b"Complete bounded movement reference")],
    )
    .await;
    let document = result.expect("whole actual scripted document");
    assert_eq!(
        calls,
        vec![format!("query:{query}"), "readme:owner/one".into()]
    );
    assert_eq!(document.content, "Complete bounded movement reference");
    assert!(!document.truncated);
    assert_eq!(
        document.source_url,
        "https://api.github.com/repos/owner/one/readme"
    );

    let too_large = vec![b'x'; super::super::COMPLETE_CONTENT_LIMIT + 1];
    let (result, calls) = scripted(query, vec![two(), ok(&too_large), ok(&too_large)]).await;
    let failure = result.expect_err("size qualifier is not a document-size guarantee");
    assert_eq!(
        calls,
        vec![
            format!("query:{query}"),
            "readme:owner/one".into(),
            "readme:owner/two".into()
        ]
    );
    assert_eq!(failure.kind(), Kind::NoRetainableReadme);
    assert_eq!(
        failure.recovery_guidance().strategy(),
        crate::ResearchRecoveryStrategy::PreferSmallerRepositories
    );
}
