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
async fn script(query: &str, responses: Vec<Response>) -> (ResearchReferenceReview, Vec<String>) {
    let mut responses = VecDeque::from(responses);
    let mut calls = Vec::new();
    let result = run(query, |e| {
        calls.push(match e {
            Endpoint::Repositories(q) => format!("query:{q}"),
            Endpoint::Readme(n) => format!("readme:{n}"),
        });
        ready(responses.pop_front().expect("no extra request"))
    })
    .await;
    (result, calls)
}
#[tokio::test]
async fn review_keeps_complete_oversized_rejected_owners_but_never_promotes_their_previews() {
    let first = "Game class catalog, not motion instructions.\n".repeat(150);
    let second = "Other complete oversized source.\n".repeat(170);
    let (review, calls) = script(
        "original topic",
        vec![page(), ok(first.as_bytes()), ok(second.as_bytes())],
    )
    .await;
    let (outcome, documents) = review.into_parts();
    let failure = outcome.expect_err("original reference rejection");
    assert_eq!(failure.kind(), Kind::NoRetainableReadme);
    assert_eq!(calls.len(), 3);
    assert_eq!(documents.len(), 2);
    for (expected, rejected) in [first, second].iter().zip(documents) {
        let (index, document) = rejected.into_parts();
        assert!(index < 2);
        assert_eq!(
            document.metadata().content_sha256(),
            kinetra_protocol::learning_content_digest(expected)
        );
        let preview = document
            .read_slice(document.metadata().handle(), 0, 512)
            .expect("preview");
        assert!(preview.content_utf8().len() <= 512 && !preview.reaches_end());
    }
    let d = serde_json::to_value(failure.diagnostics()).expect("original diagnostics");
    assert_eq!(d["version"], 1);
    assert_eq!(d["maximum_complete_document_bytes"], 4096);
}
#[tokio::test]
async fn review_preserves_second_candidate_index_and_does_not_keep_partial_or_invalid_sources() {
    let large = "complete second rejected source\n".repeat(180);
    let (review, calls) = script("topic", vec![page(), ok(&[0xff]), ok(large.as_bytes())]).await;
    let (result, mut documents) = review.into_parts();
    assert!(result.is_err());
    assert_eq!(calls.len(), 3);
    assert_eq!(documents.len(), 1);
    let (index, document) = documents.pop().expect("second").into_parts();
    assert_eq!(index, 1);
    assert!(
        document
            .metadata()
            .source_url()
            .ends_with("/owner/second/readme")
    );
    let (review, _) = script(
        "topic",
        vec![
            page(),
            Response {
                http: None,
                body: Err(ResearchError::Capacity),
            },
            ok(&[0xff]),
        ],
    )
    .await;
    assert!(review.into_parts().1.is_empty());
}
#[tokio::test]
async fn review_retains_original_small_reference_after_large_first_without_more_requests() {
    let large = "rejected first source\n".repeat(250);
    let (review, calls) = script(
        "topic in:readme",
        vec![
            page(),
            ok(large.as_bytes()),
            ok(b"Complete small motion source"),
        ],
    )
    .await;
    let (result, documents) = review.into_parts();
    let reference = result.expect("original second reference");
    assert_eq!(reference.content, "Complete small motion source");
    assert!(!reference.truncated);
    assert_eq!(
        reference.source_url,
        "https://api.github.com/repos/owner/second/readme"
    );
    assert_eq!(
        calls,
        vec![
            "query:topic in:readme",
            "readme:owner/first",
            "readme:owner/second"
        ]
    );
    assert_eq!(documents.len(), 1);
    assert_eq!(
        documents.into_iter().next().expect("first").into_parts().0,
        0
    );
}
#[tokio::test]
async fn review_invalid_query_performs_no_request_or_document_retention() {
    let (review, calls) = script("bad\nquery", vec![]).await;
    let (outcome, documents) = review.into_parts();
    assert_eq!(outcome.expect_err("query").kind(), Kind::InvalidQuery);
    assert!(calls.is_empty() && documents.is_empty());
}

#[tokio::test]
async fn accepted_ordinal_counts_invalid_prior_candidate_instead_of_retained_owners() {
    let (review, calls) = script(
        "original query",
        vec![page(), ok(&[0xff]), ok(b"Complete small actual text")],
    )
    .await;
    assert_eq!(review.accepted_candidate_index(), Some(1));
    let (reference, rejected) = review.into_parts();
    assert!(reference.is_ok());
    assert!(rejected.is_empty());
    assert_eq!(calls.len(), 3);
}
