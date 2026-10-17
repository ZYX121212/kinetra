//! Deployment wire integrity, resource provenance, and causal replay contracts.

use kinetra_core::*;
use kinetra_protocol::{
    DeploymentJournalError, MAX_DEPLOYMENT_JOURNAL_BYTES, ModelDeploymentJournal,
    decode_model_deployment_receipt, deployment_wire as dto, encode_model_deployment_receipt,
};
use prost::Message;
use sha2::{Digest, Sha256};
use std::io;

fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::monotonic(1).unwrap(), nanos)
}
fn requirement() -> ModelResourceRequirement {
    ModelResourceRequirement::new(
        ResourceId::from_u128(3),
        ResourceGeneration::new(2).unwrap(),
        ResourceCapacity::new(8 * 1024 * 1024 * 1024).unwrap(),
    )
}
fn receipt(
    index: u128,
    action: ModelDeploymentAction,
    before: ModelDeploymentSnapshot,
    after: ModelDeploymentSnapshot,
    outcome: ModelDeploymentOutcome,
    admitted: bool,
) -> ModelDeploymentReceipt {
    let start = time(u64::try_from(index).unwrap() * 10);
    let end = time(start.as_nanos() + 2);
    let execution = ExecutionId::from_u128(index);
    let requirement = requirement();
    let evidence = admitted.then(|| {
        ModelDeploymentLeaseEvidence::new(
            requirement,
            execution,
            start,
            end,
            ResourceLease::from_request(
                ResourceRequest::new(
                    requirement.resource_id(),
                    requirement.generation(),
                    execution,
                    requirement.units(),
                    4,
                    start,
                    end,
                )
                .unwrap(),
                start,
            ),
        )
        .unwrap()
    });
    ModelDeploymentReceipt::new(
        CorrelationId::new(index).unwrap(),
        execution,
        ModelId::from_u128(1),
        action,
        before,
        after,
        start,
        end,
        evidence,
        outcome,
    )
    .unwrap()
}
fn initial() -> ModelDeploymentReceipt {
    let first = ModelRevision::new(1).unwrap();
    receipt(
        1,
        ModelDeploymentAction::InitialLoad { target: first },
        ModelDeploymentSnapshot::default(),
        ModelDeploymentSnapshot::new(Some(first), None).unwrap(),
        ModelDeploymentOutcome::Committed,
        true,
    )
}
fn journal() -> ModelDeploymentJournal<8> {
    let mut history = ModelDeploymentHistory::new(ModelId::from_u128(1), requirement()).unwrap();
    history.push(initial()).unwrap();
    ModelDeploymentJournal::new(
        EpisodeId::from_u128(7),
        RuntimeGenerationId::new(8).unwrap(),
        history,
        1,
    )
    .unwrap()
}
fn reseal(body: &dto::Journal) -> Vec<u8> {
    let body = body.encode_to_vec();
    dto::SealedJournal {
        sha256: Sha256::digest(&body).to_vec(),
        body,
    }
    .encode_to_vec()
}

#[test]
fn receipt_roundtrip_preserves_every_action_and_large_resource_units() {
    let first = ModelRevision::new(1).unwrap();
    let second = ModelRevision::new(2).unwrap();
    let one = ModelDeploymentSnapshot::new(Some(first), None).unwrap();
    let two = ModelDeploymentSnapshot::new(Some(second), Some(first)).unwrap();
    let rolled = ModelDeploymentSnapshot::new(Some(first), Some(second)).unwrap();
    let retained = ModelDeploymentSnapshot::new(None, Some(second)).unwrap();
    let items = [
        initial(),
        receipt(
            2,
            ModelDeploymentAction::Upgrade {
                from: first,
                target: second,
            },
            one,
            two,
            ModelDeploymentOutcome::Committed,
            true,
        ),
        receipt(
            3,
            ModelDeploymentAction::Rollback {
                failed: second,
                restored: first,
            },
            two,
            rolled,
            ModelDeploymentOutcome::Committed,
            true,
        ),
        receipt(
            4,
            ModelDeploymentAction::UnloadActive { target: first },
            rolled,
            retained,
            ModelDeploymentOutcome::Committed,
            true,
        ),
        receipt(
            5,
            ModelDeploymentAction::UnloadRollback { target: second },
            retained,
            ModelDeploymentSnapshot::default(),
            ModelDeploymentOutcome::Committed,
            true,
        ),
    ];
    let mut history =
        ModelDeploymentHistory::<8>::new(ModelId::from_u128(1), requirement()).unwrap();
    for item in items {
        assert_eq!(
            decode_model_deployment_receipt(encode_model_deployment_receipt(&item)).unwrap(),
            item
        );
        assert_eq!(
            item.lease().unwrap().lease().units().get(),
            8 * 1024 * 1024 * 1024
        );
        history.push(item).unwrap();
    }
    assert_eq!(history.snapshot(), ModelDeploymentSnapshot::default());
}

#[test]
fn every_rejection_and_backend_code_roundtrips_without_weakening_lease_rules() {
    use ModelDeploymentFailureReason as R;
    let empty = ModelDeploymentSnapshot::default();
    let action = ModelDeploymentAction::InitialLoad {
        target: ModelRevision::new(1).unwrap(),
    };
    let mut reasons = vec![
        (R::ResourceUnavailable, false),
        (R::CandidateValidationMismatch, true),
        (R::CandidateUnhealthy, true),
        (R::CandidateLifecycle, true),
        (R::CandidateCleanupIncomplete, true),
        (R::CandidateTime, true),
        (R::ActiveRevisionPresent, false),
        (R::ModelMismatch, false),
        (R::RevisionNotNewer, false),
        (R::RollbackSlotOccupied, false),
        (R::RollbackUnavailable, false),
        (R::ResourceReleaseFailed, true),
        (R::OperationDeadlineExceeded, true),
    ];
    for code in [
        ModelBackendFailureCode::ArtifactLoad,
        ModelBackendFailureCode::ArtifactDigestMismatch,
        ModelBackendFailureCode::SchemaMismatch,
        ModelBackendFailureCode::KnownAnswerMismatch,
        ModelBackendFailureCode::ExecutionTargetUnavailable,
        ModelBackendFailureCode::Inference,
        ModelBackendFailureCode::InvalidOutput,
        ModelBackendFailureCode::Cancellation,
    ] {
        reasons.extend([
            (R::CandidateBackend(code), true),
            (R::CandidateCleanupFailed(code), true),
            (R::UnloadBackend(code), true),
        ]);
    }
    for (reason, admitted) in reasons {
        let original = receipt(
            1,
            action,
            empty,
            empty,
            ModelDeploymentOutcome::Rejected(reason),
            admitted,
        );
        assert_eq!(
            decode_model_deployment_receipt(encode_model_deployment_receipt(&original)).unwrap(),
            original
        );
    }
}

fn cleanup_receipt(
    index: u128,
    revision: u64,
    outcome: ModelDeploymentOutcome,
) -> ModelDeploymentReceipt {
    let empty = ModelDeploymentSnapshot::default();
    receipt(
        index,
        ModelDeploymentAction::CleanupCandidate {
            target: ModelRevision::new(revision).unwrap(),
        },
        empty,
        empty,
        outcome,
        true,
    )
}

#[test]
fn cleanup_history_requires_retained_owner_and_committed_release() {
    let mut history =
        ModelDeploymentHistory::<8>::new(ModelId::from_u128(1), requirement()).unwrap();
    let cleanup = cleanup_receipt(2, 1, ModelDeploymentOutcome::Committed);
    assert_eq!(
        history.push(cleanup),
        Err(ModelDeploymentHistoryError::CandidateCleanup)
    );
    assert!(history.receipts().is_empty());
    let empty = ModelDeploymentSnapshot::default();
    let failed = receipt(
        1,
        ModelDeploymentAction::InitialLoad {
            target: ModelRevision::new(1).unwrap(),
        },
        empty,
        empty,
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateCleanupIncomplete),
        true,
    );
    history.push(failed).unwrap();
    assert_eq!(
        history.pending_candidate_revision(),
        Some(ModelRevision::new(1).unwrap())
    );
    assert_eq!(
        history.push(cleanup_receipt(2, 2, ModelDeploymentOutcome::Committed)),
        Err(ModelDeploymentHistoryError::CandidateCleanup)
    );
    let reload = receipt(
        2,
        initial().action(),
        empty,
        initial().after(),
        ModelDeploymentOutcome::Committed,
        true,
    );
    assert_eq!(
        history.push(reload),
        Err(ModelDeploymentHistoryError::CandidateCleanup)
    );
    assert_eq!(history.receipts(), &[failed]);
    let rejected = cleanup_receipt(
        2,
        1,
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateCleanupFailed(
            ModelBackendFailureCode::Cancellation,
        )),
    );
    history.push(rejected).unwrap();
    let journal = ModelDeploymentJournal::new(
        EpisodeId::from_u128(7),
        RuntimeGenerationId::new(8).unwrap(),
        history,
        2,
    )
    .unwrap();
    let encoded = journal.encode().unwrap();
    let restored = ModelDeploymentJournal::<8>::read_from(&mut encoded.as_slice()).unwrap();
    let mut history = restored.history().clone();
    assert_eq!(
        history.pending_candidate_revision(),
        Some(ModelRevision::new(1).unwrap())
    );
    let committed = cleanup_receipt(3, 1, ModelDeploymentOutcome::Committed);
    for item in [rejected, committed] {
        assert_eq!(
            decode_model_deployment_receipt(encode_model_deployment_receipt(&item)).unwrap(),
            item
        );
    }
    history.push(committed).unwrap();
    assert!(history.pending_candidate_revision().is_none());
    assert_eq!(
        history.push(cleanup_receipt(4, 1, ModelDeploymentOutcome::Committed)),
        Err(ModelDeploymentHistoryError::CandidateCleanup)
    );
    assert_eq!(history.receipts().len(), 3);
}

#[test]
fn cleanup_wire_rejects_selected_targets_missing_lease_and_extra_fields() {
    let original = cleanup_receipt(1, 1, ModelDeploymentOutcome::Committed);
    let encoded = encode_model_deployment_receipt(&original);
    let mut missing = encoded.clone();
    missing.evidence = None;
    assert!(decode_model_deployment_receipt(missing).is_err());
    let mut selected = encoded.clone();
    selected.before = encode_model_deployment_receipt(&initial()).after;
    selected.after = selected.before;
    assert!(decode_model_deployment_receipt(selected).is_err());
    let mut extra = encoded;
    extra.from_revision = Some(2);
    assert!(decode_model_deployment_receipt(extra).is_err());
    let failed = cleanup_receipt(
        1,
        1,
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateCleanupIncomplete),
    );
    let mut extra_code = encode_model_deployment_receipt(&failed);
    let Some(dto::receipt::Outcome::Rejected(rejection)) = extra_code.outcome.as_mut() else {
        panic!("rejection fixture");
    };
    rejection.backend_code = Some(1);
    assert!(decode_model_deployment_receipt(extra_code).is_err());
}

#[test]
fn cleanup_history_cannot_invent_candidate_from_an_inadmissible_load() {
    let one = initial().after();
    let first = one.active().unwrap();
    let second = ModelRevision::new(2).unwrap();
    let third = ModelRevision::new(3).unwrap();
    let rejected =
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateCleanupIncomplete);
    let mut history =
        ModelDeploymentHistory::<8>::new(ModelId::from_u128(1), requirement()).unwrap();
    history.push(initial()).unwrap();
    for action in [
        ModelDeploymentAction::InitialLoad { target: second },
        ModelDeploymentAction::Upgrade {
            from: third,
            target: second,
        },
    ] {
        assert_eq!(
            history.push(receipt(2, action, one, one, rejected, true)),
            Err(ModelDeploymentHistoryError::CandidateCleanup)
        );
    }
    let two = ModelDeploymentSnapshot::new(Some(second), Some(first)).unwrap();
    history
        .push(receipt(
            2,
            ModelDeploymentAction::Upgrade {
                from: first,
                target: second,
            },
            one,
            two,
            ModelDeploymentOutcome::Committed,
            true,
        ))
        .unwrap();
    assert_eq!(
        history.push(receipt(
            3,
            ModelDeploymentAction::Upgrade {
                from: second,
                target: third
            },
            two,
            two,
            rejected,
            true
        )),
        Err(ModelDeploymentHistoryError::CandidateCleanup)
    );
    assert_eq!(history.receipts().len(), 2);
    assert!(history.pending_candidate_revision().is_none());
}

#[test]
fn unfinished_stream_retains_cleanup_obligation_without_authorizing_restart() {
    use kinetra_protocol::{
        DeploymentStreamRecovery, DeploymentStreamStatus, DeploymentStreamWriter,
    };
    let empty = ModelDeploymentSnapshot::default();
    let failed = receipt(
        1,
        initial().action(),
        empty,
        empty,
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateCleanupIncomplete),
        true,
    );
    let mut bytes = Vec::new();
    {
        let mut writer = DeploymentStreamWriter::<_, 8>::new(
            &mut bytes,
            EpisodeId::from_u128(7),
            RuntimeGenerationId::new(8).unwrap(),
            ModelId::from_u128(1),
            requirement(),
        )
        .unwrap();
        writer.append(&failed, 1).unwrap();
    }
    let restored = DeploymentStreamRecovery::<8>::read_from(&mut bytes.as_slice()).unwrap();
    assert_eq!(restored.status(), DeploymentStreamStatus::Unfinished);
    assert_eq!(
        restored.history().pending_candidate_revision(),
        Some(ModelRevision::new(1).unwrap())
    );
    assert_eq!(restored.history().snapshot(), empty);
    assert!(restored.into_journal().is_err());
}

#[test]
fn equal_observed_timestamps_roundtrip_without_zero_length_admission() {
    let initial = initial();
    let mut wire = encode_model_deployment_receipt(&initial);
    wire.completed_at = wire.started_at.clone();
    let observed = decode_model_deployment_receipt(wire.clone()).unwrap();
    assert_eq!(observed.started_at(), observed.completed_at());
    let evidence = observed.lease().unwrap();
    assert!(
        ModelDeploymentLeaseEvidence::new_attempt(
            requirement(),
            observed.execution_id(),
            observed.started_at(),
            observed.completed_at(),
            evidence.lease()
        )
        .is_err()
    );
    assert!(
        ModelDeploymentReceipt::new(
            observed.correlation_id(),
            observed.execution_id(),
            observed.model_id(),
            observed.action(),
            observed.before(),
            observed.after(),
            observed.started_at(),
            observed.completed_at(),
            observed.lease(),
            observed.outcome()
        )
        .is_err()
    );
    let mut history = ModelDeploymentHistory::<8>::new(observed.model_id(), requirement()).unwrap();
    history.push(observed).unwrap();
    let journal = ModelDeploymentJournal::new(
        EpisodeId::from_u128(7),
        RuntimeGenerationId::new(8).unwrap(),
        history,
        1,
    )
    .unwrap();
    let bytes = journal.encode().unwrap();
    assert_eq!(
        ModelDeploymentJournal::<8>::read_from(&mut bytes.as_slice())
            .unwrap()
            .history()
            .receipts(),
        &[observed]
    );
    let mut wrong = wire.clone();
    wrong
        .evidence
        .as_mut()
        .unwrap()
        .lease
        .as_mut()
        .unwrap()
        .valid_until = wrong.started_at.clone();
    assert!(decode_model_deployment_receipt(wrong).is_err());
    let mut wrong = wire;
    wrong.completed_at.as_mut().unwrap().nanos = 9;
    assert!(decode_model_deployment_receipt(wrong).is_err());
}

#[test]
fn observed_overrun_survives_journal_without_authorizing_commit_or_false_deadline() {
    let snapshot = ModelDeploymentSnapshot::default();
    let original = receipt(
        1,
        ModelDeploymentAction::InitialLoad {
            target: ModelRevision::new(1).unwrap(),
        },
        snapshot,
        snapshot,
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::OperationDeadlineExceeded),
        true,
    );
    let mut wire = encode_model_deployment_receipt(&original);
    wire.completed_at.as_mut().unwrap().nanos = 20;
    let late = decode_model_deployment_receipt(wire.clone())
        .expect("actual completion may outlive admission");
    assert_eq!(late.completed_at(), time(20));
    assert_eq!(late.lease().unwrap().lease().valid_until(), time(12));
    assert_eq!(
        decode_model_deployment_receipt(encode_model_deployment_receipt(&late)).unwrap(),
        late
    );
    let mut history =
        ModelDeploymentHistory::<8>::new(ModelId::from_u128(1), requirement()).unwrap();
    history.push(late).unwrap();
    let encoded = ModelDeploymentJournal::new(
        EpisodeId::from_u128(7),
        RuntimeGenerationId::new(8).unwrap(),
        history,
        1,
    )
    .unwrap()
    .encode()
    .unwrap();
    let recovered = ModelDeploymentJournal::<8>::decode(&encoded).unwrap();
    assert_eq!(recovered.history().receipts(), &[late]);
    assert_eq!(recovered.history().snapshot(), snapshot);

    let mut forged = wire.clone();
    forged.outcome = Some(dto::receipt::Outcome::Committed(
        kinetra_protocol::wire::Empty {},
    ));
    forged.after.as_mut().unwrap().active = Some(1);
    assert!(decode_model_deployment_receipt(forged).is_err());
    let mut forged = wire.clone();
    forged.completed_at.as_mut().unwrap().nanos = 11;
    assert!(decode_model_deployment_receipt(forged).is_err());
    let mut forged = wire.clone();
    forged.evidence = None;
    assert!(decode_model_deployment_receipt(forged).is_err());
    let mut forged = wire.clone();
    forged
        .evidence
        .as_mut()
        .unwrap()
        .lease
        .as_mut()
        .unwrap()
        .execution_id = 99_u128.to_be_bytes().to_vec();
    assert!(decode_model_deployment_receipt(forged).is_err());
    let mut forged = wire;
    if let Some(dto::receipt::Outcome::Rejected(rejection)) = &mut forged.outcome {
        rejection.backend_code = Some(1);
    }
    assert!(decode_model_deployment_receipt(forged).is_err());
}

#[test]
fn forged_action_lease_and_outcome_fail_domain_decoding() {
    let mut changed = encode_model_deployment_receipt(&initial());
    changed.from_revision = Some(9);
    assert!(decode_model_deployment_receipt(changed).is_err());
    let mut changed = encode_model_deployment_receipt(&initial());
    changed
        .evidence
        .as_mut()
        .unwrap()
        .lease
        .as_mut()
        .unwrap()
        .execution_id = 55_u128.to_be_bytes().to_vec();
    assert!(decode_model_deployment_receipt(changed).is_err());
    let mut changed = encode_model_deployment_receipt(&initial());
    changed.action = 999;
    assert!(decode_model_deployment_receipt(changed).is_err());
    let mut changed = encode_model_deployment_receipt(&initial());
    changed.outcome = None;
    assert!(decode_model_deployment_receipt(changed).is_err());
}

#[test]
fn journal_roundtrip_reconstructs_identity_and_final_selection() {
    let original = journal();
    let encoded = original.encode().unwrap();
    let restored = ModelDeploymentJournal::<8>::read_from(&mut encoded.as_slice()).unwrap();
    assert_eq!(restored.episode_id(), original.episode_id());
    assert_eq!(restored.generation(), original.generation());
    assert_eq!(restored.history().receipts(), original.history().receipts());
    assert_eq!(restored.history().snapshot(), original.history().snapshot());
}

#[test]
fn replayed_history_attributes_use_to_initial_upgrade_and_rollback_operations() {
    let first = ModelRevision::new(1).unwrap();
    let second = ModelRevision::new(2).unwrap();
    let one = ModelDeploymentSnapshot::new(Some(first), None).unwrap();
    let two = ModelDeploymentSnapshot::new(Some(second), Some(first)).unwrap();
    let restored = ModelDeploymentSnapshot::new(Some(first), Some(second)).unwrap();
    let mut history =
        ModelDeploymentHistory::<8>::new(ModelId::from_u128(1), requirement()).unwrap();
    for operation in [
        initial(),
        receipt(
            2,
            ModelDeploymentAction::Upgrade {
                from: first,
                target: second,
            },
            one,
            two,
            ModelDeploymentOutcome::Committed,
            true,
        ),
        receipt(
            3,
            ModelDeploymentAction::Rollback {
                failed: second,
                restored: first,
            },
            two,
            restored,
            ModelDeploymentOutcome::Committed,
            true,
        ),
        receipt(
            4,
            ModelDeploymentAction::UnloadActive { target: first },
            restored,
            ModelDeploymentSnapshot::new(None, Some(second)).unwrap(),
            ModelDeploymentOutcome::Committed,
            true,
        ),
    ] {
        history.push(operation).unwrap();
    }
    let encoded = ModelDeploymentJournal::new(
        EpisodeId::from_u128(7),
        RuntimeGenerationId::new(8).unwrap(),
        history,
        4,
    )
    .unwrap()
    .encode()
    .unwrap();
    let restored = ModelDeploymentJournal::<8>::decode(&encoded).unwrap();
    for (revision, start, end, activation) in
        [(first, 12, 19, 1), (second, 22, 29, 2), (first, 32, 39, 3)]
    {
        assert_eq!(
            restored
                .history()
                .validate_active_interval(ModelId::from_u128(1), revision, time(start), time(end))
                .unwrap()
                .execution_id(),
            ExecutionId::from_u128(activation)
        );
    }
    for (revision, start, end, expected) in [
        (first, 1, 9, ModelDeploymentUseError::RevisionNotActive),
        (first, 10, 11, ModelDeploymentUseError::LifecycleOverlap),
        (first, 19, 20, ModelDeploymentUseError::LifecycleOverlap),
        (first, 19, 39, ModelDeploymentUseError::LifecycleOverlap),
        (first, 22, 29, ModelDeploymentUseError::RevisionNotActive),
        (second, 32, 39, ModelDeploymentUseError::RevisionNotActive),
        (first, 42, 43, ModelDeploymentUseError::RevisionNotActive),
        (first, 19, 12, ModelDeploymentUseError::Time),
    ] {
        assert_eq!(
            restored.history().validate_active_interval(
                ModelId::from_u128(1),
                revision,
                time(start),
                time(end)
            ),
            Err(expected)
        );
    }
}

#[test]
fn deployment_use_rejects_identity_clock_and_failed_lifecycle_overlap() {
    let mut history = journal().history().clone();
    let first = ModelRevision::new(1).unwrap();
    let current = history.snapshot();
    history
        .push(receipt(
            2,
            ModelDeploymentAction::UnloadActive { target: first },
            current,
            current,
            ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::ResourceUnavailable),
            false,
        ))
        .unwrap();
    assert_eq!(
        history.validate_active_interval(ModelId::from_u128(99), first, time(12), time(19)),
        Err(ModelDeploymentUseError::Model)
    );
    let other = Timestamp::from_nanos(ClockDomain::monotonic(2).unwrap(), 12);
    assert_eq!(
        history.validate_active_interval(ModelId::from_u128(1), first, other, other),
        Err(ModelDeploymentUseError::Time)
    );
    assert_eq!(
        history.validate_active_interval(ModelId::from_u128(1), first, time(12), other),
        Err(ModelDeploymentUseError::Time)
    );
    assert_eq!(
        history.validate_active_interval(ModelId::from_u128(1), first, time(19), time(22)),
        Err(ModelDeploymentUseError::LifecycleOverlap)
    );
    assert_eq!(
        history
            .validate_active_interval(ModelId::from_u128(1), first, time(22), time(22))
            .unwrap()
            .execution_id(),
        ExecutionId::from_u128(1)
    );
}

#[test]
fn deployment_schema_matches_its_frozen_digest() {
    assert_eq!(
        Sha256::digest(include_bytes!("../proto/deployment.proto")).as_slice(),
        kinetra_protocol::DEPLOYMENT_V1_SCHEMA_SHA256
    );
}

#[test]
fn every_truncated_prefix_and_checksum_change_rejects_the_entire_artifact() {
    let encoded = journal().encode().unwrap();
    for end in 0..encoded.len() {
        assert!(
            ModelDeploymentJournal::<8>::decode(&encoded[..end]).is_err(),
            "prefix {end} accepted"
        );
    }
    let mut broken = dto::SealedJournal::decode(encoded.as_slice()).unwrap();
    broken.body[0] ^= 1;
    assert!(matches!(
        ModelDeploymentJournal::<8>::decode(&broken.encode_to_vec()),
        Err(DeploymentJournalError::Checksum)
    ));
    let mut trailing = encoded;
    trailing.extend([0x18, 0x01]);
    assert!(matches!(
        ModelDeploymentJournal::<8>::decode(&trailing),
        Err(DeploymentJournalError::Encoding)
    ));
}

#[test]
fn checksum_valid_but_semantically_forged_journals_are_rejected() {
    let encoded = journal().encode().unwrap();
    let sealed = dto::SealedJournal::decode(encoded.as_slice()).unwrap();
    let body = dto::Journal::decode(sealed.body.as_slice()).unwrap();
    let mut changed = body.clone();
    changed.version = 2;
    assert!(matches!(
        ModelDeploymentJournal::<8>::decode(&reseal(&changed)),
        Err(DeploymentJournalError::Version(2))
    ));
    let mut changed = body.clone();
    changed.receipt_count = 2;
    assert!(matches!(
        ModelDeploymentJournal::<8>::decode(&reseal(&changed)),
        Err(DeploymentJournalError::Incomplete)
    ));
    let mut changed = body.clone();
    changed.coordinator.as_mut().unwrap().generation = 3;
    assert!(matches!(
        ModelDeploymentJournal::<8>::decode(&reseal(&changed)),
        Err(DeploymentJournalError::History(
            ModelDeploymentHistoryError::Resource
        ))
    ));
    let mut changed = body;
    changed.receipts.push(changed.receipts[0].clone());
    changed.receipt_count = 2;
    assert!(matches!(
        ModelDeploymentJournal::<8>::decode(&reseal(&changed)),
        Err(DeploymentJournalError::History(_))
    ));
}

#[test]
fn missing_history_and_size_limits_fail_before_accepting_output() {
    let empty = ModelDeploymentHistory::<8>::new(ModelId::from_u128(1), requirement()).unwrap();
    assert!(matches!(
        ModelDeploymentJournal::new(
            EpisodeId::from_u128(7),
            RuntimeGenerationId::new(8).unwrap(),
            empty,
            1
        ),
        Err(DeploymentJournalError::Incomplete)
    ));
    assert!(matches!(
        ModelDeploymentJournal::<0>::decode(&journal().encode().unwrap()),
        Err(DeploymentJournalError::Bounds)
    ));
    let oversized = vec![0; MAX_DEPLOYMENT_JOURNAL_BYTES + 1];
    assert!(matches!(
        ModelDeploymentJournal::<8>::read_from(&mut oversized.as_slice()),
        Err(DeploymentJournalError::Bounds)
    ));
}

#[test]
fn excessive_empty_nested_receipts_are_rejected_before_dto_allocation() {
    // Journal.receipts is field six. Each empty nested message occupies two
    // bytes on wire but would allocate an entire Receipt in an unchecked Vec.
    let body = [0x32, 0x00].repeat(9);
    let sealed = dto::SealedJournal {
        sha256: Sha256::digest(&body).to_vec(),
        body,
    }
    .encode_to_vec();
    assert!(matches!(
        ModelDeploymentJournal::<8>::decode(&sealed),
        Err(DeploymentJournalError::Bounds)
    ));
}

#[test]
fn source_failure_does_not_expose_a_partial_history() {
    struct BrokenSource;
    impl io::Read for BrokenSource {
        fn read(&mut self, _bytes: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("injected read failure"))
        }
    }
    assert!(matches!(
        ModelDeploymentJournal::<8>::read_from(&mut BrokenSource),
        Err(DeploymentJournalError::Io(_))
    ));
}

#[test]
fn oversized_source_is_not_drained_past_the_limit() {
    let source = vec![0; MAX_DEPLOYMENT_JOURNAL_BYTES + 128];
    let mut reader = io::Cursor::new(source);
    assert!(matches!(
        ModelDeploymentJournal::<8>::read_from(&mut reader),
        Err(DeploymentJournalError::Bounds)
    ));
    assert_eq!(reader.position(), MAX_DEPLOYMENT_JOURNAL_BYTES as u64 + 1);
}

#[test]
fn history_errors_leave_previous_selection_and_receipts_intact() {
    let mut history =
        ModelDeploymentHistory::<2>::new(ModelId::from_u128(1), requirement()).unwrap();
    history.push(initial()).unwrap();
    let snapshot = history.snapshot();
    let action = ModelDeploymentAction::UnloadActive {
        target: ModelRevision::new(1).unwrap(),
    };
    let duplicate = receipt(
        1,
        action,
        snapshot,
        snapshot,
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::ResourceUnavailable),
        false,
    );
    assert_eq!(
        history.push(duplicate),
        Err(ModelDeploymentHistoryError::Duplicate)
    );
    let mut out_of_order = encode_model_deployment_receipt(&duplicate);
    out_of_order.execution_id = 2_u128.to_be_bytes().to_vec();
    out_of_order.correlation_id = 2_u128.to_be_bytes().to_vec();
    let early = decode_model_deployment_receipt(out_of_order).unwrap();
    assert_eq!(history.push(early), Err(ModelDeploymentHistoryError::Time));
    assert_eq!(history.snapshot(), snapshot);
    assert_eq!(history.receipts(), &[initial()]);
}

#[test]
fn partial_write_failure_is_reported_without_retry() {
    struct BrokenSink {
        bytes: Vec<u8>,
    }
    impl io::Write for BrokenSink {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if !self.bytes.is_empty() {
                return Err(io::Error::other("injected storage failure"));
            }
            self.bytes.extend_from_slice(&bytes[..3]);
            Ok(3)
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("flush failure"))
        }
    }
    let mut broken = BrokenSink { bytes: Vec::new() };
    assert!(matches!(
        journal().write_to(&mut broken),
        Err(DeploymentJournalError::Io(_))
    ));
    assert!(ModelDeploymentJournal::<8>::decode(&broken.bytes).is_err());
}

#[test]
fn flush_failure_does_not_claim_storage_success() {
    struct FlushFailure;
    impl io::Write for FlushFailure {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("injected flush failure"))
        }
    }
    assert!(matches!(
        journal().write_to(&mut FlushFailure),
        Err(DeploymentJournalError::Io(_))
    ));
}
