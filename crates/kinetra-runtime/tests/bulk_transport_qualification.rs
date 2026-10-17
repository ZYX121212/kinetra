//! Candidate-neutral qualification tests for the V0.4.3 bulk transport boundary.
//!
//! These tests deliberately use the existing in-process pool as a stand-in for
//! a platform adapter. They exercise Kinetra identity, lease, digest, receipt,
//! and cleanup contracts without claiming that an OS mapping or zero-copy
//! transport has been qualified.

use kinetra_core::{
    BulkDataKind, BulkDataNamespace, BulkDataPoolGeneration, BulkDataSchemaRevision, BulkDataShape,
    BulkDataTransportFallbackReason, BulkDataTransportReceipt, BulkDataTransportValidationError,
    ClockDomain, RuntimeGenerationId, StateSourceId, StateVersion, Timestamp,
};
use kinetra_runtime::{
    BulkDataCleanupOutcome, BulkDataPool, BulkDataRegistryError, BulkDataSegmentRegistry,
    BulkDataSegmentState,
};

const PAYLOAD: &[u8] = b"kinetra-bulk-fixture";

struct Fixture {
    pool: BulkDataPool<1, 64>,
    registry: BulkDataSegmentRegistry<1>,
    reference: kinetra_core::BulkDataTransportReference,
    runtime_generation: RuntimeGenerationId,
    namespace: BulkDataNamespace,
    pool_generation: BulkDataPoolGeneration,
    observed_at: Timestamp,
    valid_until: Timestamp,
}

fn fixture() -> Fixture {
    let clock = ClockDomain::monotonic(201).expect("test clock identity must be non-zero");
    let observed_at = Timestamp::from_nanos(clock, 10);
    let valid_until = Timestamp::from_nanos(clock, 1_000);
    let source = StateSourceId::from_u128(202);
    let mut pool =
        BulkDataPool::<1, 64>::new(BulkDataKind::Tensor, source).expect("pool must initialize");
    let descriptor = {
        let mut write = pool.acquire().expect("one fixed slot must be available");
        write
            .write_payload(PAYLOAD)
            .expect("fixture payload fits the fixed slot");
        write
            .publish(
                BulkDataSchemaRevision::new(1).expect("schema revision must be non-zero"),
                BulkDataShape::new(
                    1,
                    [
                        u32::try_from(PAYLOAD.len()).expect("fixture length fits shape dimension"),
                        0,
                        0,
                        0,
                    ],
                )
                .expect("fixture shape must be valid"),
                observed_at,
                valid_until,
                StateVersion::new(1),
                None,
            )
            .expect("fixture descriptor must be valid")
    };
    let namespace = BulkDataNamespace::new(203).expect("namespace must be non-zero");
    let runtime_generation = RuntimeGenerationId::new(204).expect("generation must be non-zero");
    let pool_generation = BulkDataPoolGeneration::new(205).expect("generation must be non-zero");
    let reference = kinetra_core::BulkDataTransportReference::new(
        namespace,
        runtime_generation,
        pool_generation,
        descriptor,
    );
    let mut registry =
        BulkDataSegmentRegistry::<1>::new().expect("registry capacity must be non-zero");
    registry
        .register(reference, observed_at)
        .expect("fresh publication must register");
    Fixture {
        pool,
        registry,
        reference,
        runtime_generation,
        namespace,
        pool_generation,
        observed_at,
        valid_until,
    }
}

fn at(fixture: &Fixture, nanos: u64) -> Timestamp {
    Timestamp::from_nanos(fixture.observed_at.domain(), nanos)
}

#[test]
fn borrowed_path_binds_identity_and_receipt_to_the_same_publication() {
    let mut fixture = fixture();
    fixture
        .registry
        .retain_reader(
            fixture.reference,
            fixture.namespace,
            fixture.runtime_generation,
            fixture.pool_generation,
            at(&fixture, 20),
        )
        .expect("matching identity must retain a reader lease");

    let view = fixture
        .pool
        .read(fixture.reference.descriptor(), at(&fixture, 20))
        .expect("fresh exact descriptor must expose an immutable view");
    assert_eq!(view.bytes(), PAYLOAD);
    let receipt = BulkDataTransportReceipt::borrowed(
        fixture.reference,
        fixture.reference.descriptor().digest(),
        at(&fixture, 20),
    )
    .expect("matching digest must produce borrowed evidence");
    assert!(receipt.matches_reference(fixture.reference));

    drop(view);
    assert_eq!(
        fixture
            .registry
            .release_reader(fixture.reference, at(&fixture, 21)),
        Ok(None)
    );
    assert_eq!(fixture.registry.reader_count(fixture.reference), Ok(0));
}

#[test]
fn copied_fallback_is_bounded_and_records_copy_semantics() {
    let mut fixture = fixture();
    fixture
        .registry
        .retain_reader(
            fixture.reference,
            fixture.namespace,
            fixture.runtime_generation,
            fixture.pool_generation,
            at(&fixture, 20),
        )
        .expect("matching identity must retain a reader lease");

    let view = fixture
        .pool
        .read(fixture.reference.descriptor(), at(&fixture, 20))
        .expect("fresh exact descriptor must expose a view for bounded copy");
    let mut scratch = [0_u8; 64];
    let length = view.bytes().len();
    scratch[..length].copy_from_slice(view.bytes());
    assert_eq!(&scratch[..length], PAYLOAD);
    let receipt = BulkDataTransportReceipt::copied(
        fixture.reference,
        fixture.reference.descriptor().digest(),
        at(&fixture, 20),
    )
    .expect("matching digest must produce copied evidence");
    assert!(matches!(
        receipt.outcome(),
        kinetra_core::BulkDataTransportOutcome::Copied { .. }
    ));

    drop(view);
    fixture
        .registry
        .release_reader(fixture.reference, at(&fixture, 21))
        .expect("reader release must be recorded");
}

#[test]
fn identity_failure_happens_before_any_reader_lease_or_mapping_attempt() {
    let mut fixture = fixture();
    let wrong_namespace = BulkDataNamespace::new(999).expect("namespace must be non-zero");
    let error = fixture.registry.retain_reader(
        fixture.reference,
        wrong_namespace,
        fixture.runtime_generation,
        fixture.pool_generation,
        at(&fixture, 20),
    );
    assert_eq!(
        error,
        Err(BulkDataRegistryError::Validation(
            BulkDataTransportValidationError::NamespaceMismatch
        ))
    );
    assert_eq!(fixture.registry.reader_count(fixture.reference), Ok(0));
    assert_eq!(fixture.pool.published_count(), 1);
}

#[test]
fn publisher_loss_defers_cleanup_and_emits_explicit_unavailable_evidence() {
    let mut fixture = fixture();
    fixture
        .registry
        .retain_reader(
            fixture.reference,
            fixture.namespace,
            fixture.runtime_generation,
            fixture.pool_generation,
            at(&fixture, 20),
        )
        .expect("matching identity must retain a reader lease");
    let immediate = fixture
        .registry
        .mark_publisher_lost(fixture.runtime_generation, at(&fixture, 30))
        .expect("publisher loss must be recorded");
    assert!(immediate.is_empty());
    assert_eq!(
        fixture.registry.state(fixture.reference),
        Ok(BulkDataSegmentState::PublisherLost)
    );
    assert_eq!(
        fixture.registry.last_observed_at(fixture.reference),
        Ok(at(&fixture, 30))
    );

    let timeout_receipt = BulkDataTransportReceipt::fallback(
        fixture.reference,
        BulkDataTransportFallbackReason::LeaseTimeout,
        at(&fixture, 40),
    )
    .expect("lease timeout must be replayable evidence");
    assert!(matches!(
        timeout_receipt.outcome(),
        kinetra_core::BulkDataTransportOutcome::Fallback {
            reason: BulkDataTransportFallbackReason::LeaseTimeout,
            ..
        }
    ));
    let cleanup = fixture
        .registry
        .mark_reader_lost(fixture.reference, at(&fixture, 40))
        .expect("proven reader loss must be recorded");
    assert_eq!(cleanup, Some(fixture.reference));
    fixture
        .registry
        .record_cleanup(
            fixture.reference,
            BulkDataCleanupOutcome::Unavailable,
            at(&fixture, 50),
        )
        .expect("unsupported cleanup must remain retryable");
    assert_eq!(
        fixture.registry.cleanup_candidates().reference(0),
        Some(fixture.reference)
    );
    assert_eq!(
        fixture
            .registry
            .cleanup_candidates()
            .iter()
            .collect::<Vec<_>>(),
        vec![fixture.reference]
    );

    let receipt = BulkDataTransportReceipt::fallback(
        fixture.reference,
        BulkDataTransportFallbackReason::CleanupUnavailable,
        fixture.valid_until,
    )
    .expect("cleanup failure at the validity boundary is replayable");
    assert!(matches!(
        receipt.outcome(),
        kinetra_core::BulkDataTransportOutcome::Fallback {
            reason: BulkDataTransportFallbackReason::CleanupUnavailable,
            ..
        }
    ));
}

#[test]
fn reader_loss_on_live_publication_does_not_authorize_cleanup() {
    let mut fixture = fixture();
    fixture
        .registry
        .retain_reader(
            fixture.reference,
            fixture.namespace,
            fixture.runtime_generation,
            fixture.pool_generation,
            at(&fixture, 20),
        )
        .expect("matching identity must retain a reader lease");
    assert_eq!(
        fixture
            .registry
            .mark_reader_lost(fixture.reference, at(&fixture, 30)),
        Ok(None)
    );
    assert_eq!(
        fixture.registry.state(fixture.reference),
        Ok(BulkDataSegmentState::Published)
    );
    assert!(fixture.registry.cleanup_candidates().is_empty());
}

#[test]
fn expired_reference_cannot_be_retained_after_the_validity_window() {
    let mut fixture = fixture();
    let error = fixture.registry.retain_reader(
        fixture.reference,
        fixture.namespace,
        fixture.runtime_generation,
        fixture.pool_generation,
        fixture.valid_until,
    );
    assert_eq!(
        error,
        Err(BulkDataRegistryError::Validation(
            BulkDataTransportValidationError::Expired
        ))
    );
    assert_eq!(fixture.registry.reader_count(fixture.reference), Ok(0));
}
