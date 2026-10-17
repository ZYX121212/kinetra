use super::*;
use crate::{
    ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityId, CapabilityId, ClockDomain,
    CommandSafetyDecision, ExecutionId, ExecutionPermit, FrameId, IntentId, IntentSafetyDecision,
    MotionAction, MotionObservation, OrphanBehavior, PermitStateEvidence, PermitUseLimit,
    PermitValidity, PlanarPose, PlanarVelocity, PrincipalId, SafetyEvaluation, StateSourceId,
    StateVersion,
};

const ACTION: ActionId = ActionId::from_u128(1);
const AUTHORITY: AuthorityId = AuthorityId::from_u128(2);
const CAPABILITY: CapabilityId = CapabilityId::from_u128(3);
const DEVICE: DeviceId = DeviceId::from_u128(4);
const EXECUTION: ExecutionId = ExecutionId::from_u128(5);
const INTENT: IntentId = IntentId::from_u128(6);
const PRINCIPAL: PrincipalId = PrincipalId::from_u128(7);
const SOURCE: StateSourceId = StateSourceId::from_u128(8);
const MAP: FrameId = FrameId::from_u128(9);
const BODY: FrameId = FrameId::from_u128(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TestVerification {
    conclusion: VerificationConclusion,
    verified_at: Timestamp,
}

impl VerificationEvidence for TestVerification {
    fn verified_at(&self) -> Timestamp {
        self.verified_at
    }

    fn conclusion(&self) -> VerificationConclusion {
        self.conclusion
    }
}

fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::monotonic(1).expect("clock identity is non-zero"),
        nanos,
    )
}

fn action_evidence() -> PermittedActionEvidence {
    let intent_decision = IntentSafetyDecision::Allow {
        intent: 1_u8,
        evaluation: SafetyEvaluation::new(time(10), SOURCE, StateVersion::new(1)),
    };
    let permit_evidence = PermitStateEvidence::from_intent_decision(&intent_decision)
        .expect("allowed intent produces evidence");
    let authority_evaluation = AuthorityEvaluation::new(
        AUTHORITY,
        PRINCIPAL,
        CAPABILITY,
        DEVICE,
        time(15),
        time(100),
    )
    .expect("test authority validity is coherent");
    let authority = AuthorityDecision::Allow {
        evaluation: authority_evaluation,
    }
    .into_grant()
    .expect("allowed authority produces a grant");
    let limit = PermitUseLimit::new(1).expect("one use is valid");
    let validity = PermitValidity::new(time(20), time(100), limit).expect("validity is coherent");
    let mut permit = ExecutionPermit::issue(
        EXECUTION,
        INTENT,
        authority,
        OrphanBehavior::ControlledStop,
        validity,
        permit_evidence,
    )
    .expect("issuance follows authority and intent safety");
    let approved = CommandSafetyDecision::Allow {
        action: MotionAction::Stop,
        evaluation: SafetyEvaluation::new(time(30), SOURCE, StateVersion::new(2)),
    }
    .into_approved(ACTION)
    .expect("allow decision is command-safe");

    permit
        .authorize(approved, time(40))
        .expect("permit use is causally valid")
        .evidence()
}

fn acknowledgement(action_id: ActionId, device_id: DeviceId) -> DeviceDispatchAck {
    DeviceDispatchAck::new(device_id, EXECUTION, INTENT, action_id, time(50), time(60))
        .expect("acknowledgement follows dispatch")
}

fn observation(device_id: DeviceId, observed_at: Timestamp) -> MotionObservation {
    let pose = PlanarPose::new(MAP, 1.0, 0.0, 0.0).expect("test pose is valid");
    MotionObservation::new(
        device_id,
        observed_at,
        pose,
        PlanarVelocity::stationary(BODY),
    )
}

fn verification(at: u64, conclusion: VerificationConclusion) -> TestVerification {
    TestVerification {
        conclusion,
        verified_at: time(at),
    }
}

#[test]
fn test_receipt_preserves_verified_causal_chain() {
    let receipt = ExecutionReceipt::new(
        action_evidence(),
        acknowledgement(ACTION, DEVICE),
        observation(DEVICE, time(70)),
        verification(80, VerificationConclusion::Verified),
        time(90),
    )
    .expect("all receipt evidence is causally coherent");

    assert_eq!(receipt.action_evidence().action_id(), ACTION);
    assert_eq!(receipt.acknowledgement().execution_id(), EXECUTION);
    assert_eq!(receipt.observation().device_id(), DEVICE);
    assert_eq!(receipt.conclusion(), VerificationConclusion::Verified);
    assert_eq!(receipt.recorded_at(), time(90));
}

#[test]
fn test_receipt_distinguishes_outcome_mismatch() {
    let receipt = ExecutionReceipt::new(
        action_evidence(),
        acknowledgement(ACTION, DEVICE),
        observation(DEVICE, time(70)),
        verification(80, VerificationConclusion::OutcomeMismatch),
        time(90),
    )
    .expect("mismatch is a coherent terminal outcome");

    assert_eq!(
        receipt.conclusion(),
        VerificationConclusion::OutcomeMismatch
    );
}

#[test]
fn test_receipt_rejects_mismatched_action_identity() {
    let other_action = ActionId::from_u128(99);

    assert_eq!(
        ExecutionReceipt::new(
            action_evidence(),
            acknowledgement(other_action, DEVICE),
            observation(DEVICE, time(70)),
            verification(80, VerificationConclusion::Verified),
            time(90),
        ),
        Err(ExecutionReceiptError::EvidenceMismatch {
            field: ReceiptEvidenceField::Action,
            expected: ACTION.as_u128(),
            actual: other_action.as_u128(),
        })
    );
}

#[test]
fn test_receipt_rejects_observation_from_another_device() {
    let other_device = DeviceId::from_u128(99);

    assert_eq!(
        ExecutionReceipt::new(
            action_evidence(),
            acknowledgement(ACTION, DEVICE),
            observation(other_device, time(70)),
            verification(80, VerificationConclusion::Verified),
            time(90),
        ),
        Err(ExecutionReceiptError::ObservationDeviceMismatch {
            acknowledged_device: DEVICE,
            observed_device: other_device,
        })
    );
}

#[test]
fn test_receipt_rejects_verification_before_observation() {
    assert!(matches!(
        ExecutionReceipt::new(
            action_evidence(),
            acknowledgement(ACTION, DEVICE),
            observation(DEVICE, time(70)),
            verification(69, VerificationConclusion::Verified),
            time(90),
        ),
        Err(ExecutionReceiptError::InvalidTime {
            relation: ReceiptTimeRelation::VerificationAfterObservation,
            ..
        })
    ));
}
