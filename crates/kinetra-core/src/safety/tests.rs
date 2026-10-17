use super::*;
use crate::ClockDomain;

const RULE: SafetyRuleId = SafetyRuleId::from_u128(5);
const SOURCE: StateSourceId = StateSourceId::from_u128(7);
const VERSION: StateVersion = StateVersion::new(11);

fn evaluation() -> SafetyEvaluation {
    SafetyEvaluation::new(
        Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("clock identity is non-zero"),
            100,
        ),
        SOURCE,
        VERSION,
    )
}

fn finding(reason: SafetyReason) -> SafetyFinding {
    SafetyFinding::new(RULE, reason, evaluation())
}

#[test]
fn test_safety_evaluation_preserves_state_and_time_evidence() {
    let evaluation = evaluation();

    assert_eq!(evaluation.evaluated_at().as_nanos(), 100);
    assert_eq!(evaluation.state_source(), SOURCE);
    assert_eq!(evaluation.state_version(), VERSION);
}

#[test]
fn test_safety_finding_identifies_rule_reason_and_evaluation() {
    let finding = finding(SafetyReason::VelocityLimit);

    assert_eq!(finding.rule_id(), RULE);
    assert_eq!(finding.reason(), SafetyReason::VelocityLimit);
    assert_eq!(finding.evaluation(), evaluation());
}

#[test]
fn test_intent_allow_permits_original_value_without_finding() {
    let decision = IntentSafetyDecision::Allow {
        evaluation: evaluation(),
        intent: 10_u8,
    };

    assert!(decision.is_permitted());
    assert_eq!(decision.permitted_intent(), Some(&10));
    assert_eq!(decision.evaluation(), evaluation());
    assert_eq!(decision.finding(), None);
}

#[test]
fn test_intent_clamp_permits_adjusted_value_with_finding() {
    let finding = finding(SafetyReason::WorkspaceLimit);
    let decision = IntentSafetyDecision::Clamp {
        intent: 8_u8,
        finding,
    };

    assert!(decision.is_permitted());
    assert_eq!(decision.permitted_intent(), Some(&8));
    assert_eq!(decision.finding(), Some(finding));
}

#[test]
fn test_intent_reject_does_not_expose_permitted_value() {
    let finding = finding(SafetyReason::Unauthorized);
    let decision = IntentSafetyDecision::<u8>::Reject { finding };

    assert!(!decision.is_permitted());
    assert_eq!(decision.permitted_intent(), None);
    assert_eq!(decision.finding(), Some(finding));
}

#[test]
fn test_command_allow_permits_original_action_without_finding() {
    let decision = CommandSafetyDecision::Allow {
        action: 20_u8,
        evaluation: evaluation(),
    };

    assert!(decision.is_permitted());
    assert_eq!(decision.permitted_action(), Some(&20));
    assert_eq!(decision.finding(), None);
}

#[test]
fn test_command_clamp_permits_adjusted_action_with_finding() {
    let finding = finding(SafetyReason::VelocityLimit);
    let decision = CommandSafetyDecision::Clamp {
        action: 4_u8,
        finding,
    };

    assert!(decision.is_permitted());
    assert_eq!(decision.permitted_action(), Some(&4));
    assert_eq!(decision.finding(), Some(finding));
}

#[test]
fn test_command_reject_does_not_expose_action() {
    let finding = finding(SafetyReason::InvalidCommand);
    let decision = CommandSafetyDecision::<u8>::Reject { finding };

    assert!(!decision.is_permitted());
    assert_eq!(decision.permitted_action(), None);
}

#[test]
fn test_command_interrupt_is_distinct_and_not_permitted() {
    let finding = finding(SafetyReason::EmergencyStop);
    let decision = CommandSafetyDecision::<u8>::Interrupt { finding };

    assert!(!decision.is_permitted());
    assert_eq!(decision.permitted_action(), None);
    assert_eq!(decision.finding(), Some(finding));
}

#[test]
fn test_allow_converts_to_safety_approved_action() {
    let action_id = ActionId::from_u128(30);
    let decision = CommandSafetyDecision::Allow {
        action: 20_u8,
        evaluation: evaluation(),
    };
    let approved = decision
        .into_approved(action_id)
        .expect("allow decision is dispatchable");

    assert_eq!(approved.action(), &20);
    assert_eq!(approved.action_id(), action_id);
    assert_eq!(approved.evaluation(), evaluation());
    assert_eq!(approved.finding(), None);
}

#[test]
fn test_clamp_converts_adjusted_action_with_finding() {
    let action_id = ActionId::from_u128(31);
    let finding = finding(SafetyReason::VelocityLimit);
    let decision = CommandSafetyDecision::Clamp {
        action: 4_u8,
        finding,
    };
    let approved = decision
        .into_approved(action_id)
        .expect("clamp decision remains dispatchable");

    assert_eq!(approved.action(), &4);
    assert_eq!(approved.finding(), Some(finding));
}

#[test]
fn test_reject_converts_to_blocked_without_action() {
    let finding = finding(SafetyReason::InvalidCommand);
    let decision = CommandSafetyDecision::<u8>::Reject { finding };

    assert_eq!(
        decision.into_approved(ActionId::from_u128(32)),
        Err(CommandBlocked::Rejected(finding))
    );
}

#[test]
fn test_interrupt_converts_to_blocked_without_action() {
    let finding = finding(SafetyReason::EmergencyStop);
    let decision = CommandSafetyDecision::<u8>::Interrupt { finding };

    assert_eq!(
        decision.into_approved(ActionId::from_u128(33)),
        Err(CommandBlocked::Interrupted(finding))
    );
}
