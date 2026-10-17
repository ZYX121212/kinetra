//! Controlled sealed-outcome fixtures from the existing goal tests, not physical replay proof.
use super::*;
use std::cell::Cell;
fn context_declaration() -> TaskDeclaration {
    let d = declaration();
    TaskDeclaration::new(
        TaskIdentity::new(
            d.identity().id(),
            d.identity().session(),
            d.identity().principal(),
            time(1),
            time(1_000_000_000),
        )
        .expect("initial long-lived fixture"),
        d.goal().clone(),
        d.limits(),
    )
    .expect("original fixture declaration")
}
fn scope() -> MemoryScope {
    MemoryScope::new(
        PrincipalId::from_u128(3),
        RobotId::new(1).expect("logical robot"),
    )
    .expect("scope")
}
struct SourceChecks {
    calls: Cell<usize>,
    mixed: bool,
}
impl ContextReceiptSource for SourceChecks {
    fn inspect(&self, r: &ContextReceiptReference) -> MemorySourceStatus {
        self.calls.set(self.calls.get() + 1);
        if !self.mixed {
            return MemorySourceStatus::Verified;
        }
        match r.source().version().get() {
            2 => MemorySourceStatus::Missing,
            3 => MemorySourceStatus::Corrupt,
            4 => MemorySourceStatus::Unchecked,
            _ => MemorySourceStatus::Verified,
        }
    }
}
fn input(checks: &SourceChecks) -> ContextAssemblyInput<'_> {
    ContextAssemblyInput {
        id: ContextId::new(1).expect("context"),
        conditions: None,
        retention_now: None,
        control_frame: MAP,
        minimum_confidence: WorldEntityConfidence::new(1.0).expect("threshold"),
        scene_revision: WorldSceneRevision::new(1),
        robot: None,
        world: &[],
        capabilities: &[],
        receipts: &[],
        receipt_sources: checks,
        bulk: &[],
        memory: ContextMemoryInput::NotRequested,
        conflicts: &[],
    }
}
fn reference(n: u64, execution: ExecutionId, at: Timestamp) -> ContextReceiptReference {
    ContextReceiptReference::new(
        MemorySourceReference::new(
            scope(),
            context_declaration().identity(),
            MemorySourceKind::Episode {
                episode: EpisodeId::from_u128(u128::from(n) + 300),
                execution,
            },
            [u8::try_from(n).expect("bounded fixture"); 32],
            StateVersion::new(n),
            time(at.as_nanos() - 2),
        )
        .expect("controlled original source assertion"),
        ContextReceiptOutcome::Success,
        time(at.as_nanos() - 1),
        at,
    )
    .expect("reference shape")
}
fn settled_five() -> (
    TaskPlanCoordinator<WorldMotionIntent>,
    Vec<ContextReceiptReference>,
) {
    let mut task = TaskPlanCoordinator::new(context_declaration());
    let mut sources = Vec::new();
    for n in 1..=5 {
        let outcome = step(&mut task, u128::from(n) + 20, intent(4, 1.0), n * 10);
        task.settle(outcome.settlement(), time(n * 10 + 3))
            .expect("sealed fixture child");
        sources.push(reference(
            n,
            outcome.settlement().execution_id(),
            time(n * 10 + 3),
        ));
    }
    (task, sources)
}
#[test]
fn context_visits_come_from_original_goal_acceptance_and_never_from_child_success_alone() {
    let d = context_declaration();
    let mut task = TaskPlanCoordinator::new(d.clone());
    let mut goal =
        VisitAndReturnEvaluator::new(d.clone(), home(), config()).expect("original evaluator");
    let outcome = apply(&mut task, &mut goal, 20, intent(4, 1.0), 10);
    let references = [reference(1, outcome.settlement().execution_id(), time(13))];
    let checks = SourceChecks {
        calls: Cell::new(0),
        mixed: false,
    };
    let world = [intent(5, 2.0).selection(), intent(6, 0.0).selection()];
    let mut i = input(&checks);
    i.receipts = &references;
    i.world = &world;
    let p = ContextAssembler::new(d, scope())
        .expect("binding")
        .assemble(&mut task, i, time(14))
        .expect("projection");
    assert_eq!(p.progress().visited(), &[WorldEntityId::from_u128(4)]);
    assert_eq!(p.progress().plan_version(), StateVersion::new(1));
    assert_eq!(p.progress().phase(), ContextTaskPhase::Ready);
    assert_eq!(p.missing_goal_observations(), 0);
    assert_eq!(p.receipts(), &references);
    assert_eq!(checks.calls.get(), 1);
    assert_eq!(p.progress().usage().motions, 1);
}
#[test]
fn context_keeps_recent_four_original_child_sources_in_order_and_counts_older_omissions() {
    let (mut task, references) = settled_five();
    let checks = SourceChecks {
        calls: Cell::new(0),
        mixed: false,
    };
    let mut i = input(&checks);
    i.receipts = &references[1..];
    let p = ContextAssembler::new(context_declaration(), scope())
        .expect("binding")
        .assemble(&mut task, i, time(60))
        .expect("recent original window");
    assert_eq!(p.receipts(), &references[1..]);
    assert!(
        p.receipts()
            .iter()
            .all(
                |r| r.source().recorded_at().as_nanos() + 1 == r.settled_at().as_nanos()
                    && r.settled_at().as_nanos() + 1 == r.adopted_at().as_nanos()
            )
    );
    assert_eq!(p.omissions().receipts, 1);
    assert_eq!(p.omissions().receipt_sources_missing, 0);
    assert!(p.progress().visited().is_empty());
    assert_eq!(p.progress().usage().motions, 5);
    assert_eq!(checks.calls.get(), 4);
}
#[test]
fn corrupt_missing_and_unchecked_recent_sources_keep_distinct_gaps_without_replacing_with_older_success()
 {
    let (mut task, references) = settled_five();
    let checks = SourceChecks {
        calls: Cell::new(0),
        mixed: true,
    };
    let mut i = input(&checks);
    i.receipts = &references[1..];
    let p = ContextAssembler::new(context_declaration(), scope())
        .expect("binding")
        .assemble(&mut task, i, time(60))
        .expect("source gaps");
    assert_eq!(p.receipts(), &references[4..]);
    assert_eq!(p.omissions().receipts, 1);
    assert_eq!(p.omissions().receipt_sources_missing, 1);
    assert_eq!(p.omissions().receipt_sources_corrupt, 1);
    assert_eq!(p.omissions().receipt_sources_unchecked, 1);
    assert_eq!(checks.calls.get(), 4);
}
#[test]
fn an_older_or_false_outcome_receipt_is_refused_before_source_checks_without_refund() {
    let (mut task, references) = settled_five();
    let checks = SourceChecks {
        calls: Cell::new(0),
        mixed: false,
    };
    let mut i = input(&checks);
    i.receipts = &references[..4];
    assert!(matches!(
        ContextAssembler::new(context_declaration(), scope())
            .expect("binding")
            .assemble(&mut task, i, time(60)),
        Err(TaskContextAssemblyError::Binding)
    ));
    let wrong = [ContextReceiptReference::new(
        references[4].source(),
        ContextReceiptOutcome::Cancelled,
        references[4].settled_at(),
        references[4].adopted_at(),
    )
    .expect("shape only")];
    let mut i = input(&checks);
    i.id = ContextId::new(2).expect("new cause");
    i.receipts = &wrong;
    assert!(matches!(
        ContextAssembler::new(context_declaration(), scope())
            .expect("binding")
            .assemble(&mut task, i, time(60)),
        Err(TaskContextAssemblyError::Binding)
    ));
    let wrong_adoption = [ContextReceiptReference::new(
        references[4].source(),
        references[4].outcome(),
        references[4].settled_at(),
        time(references[4].adopted_at().as_nanos() + 1),
    )
    .expect("shape only")];
    let mut i = input(&checks);
    i.id = ContextId::new(3).expect("new cause");
    i.receipts = &wrong_adoption;
    assert!(matches!(
        ContextAssembler::new(context_declaration(), scope())
            .expect("binding")
            .assemble(&mut task, i, time(60)),
        Err(TaskContextAssemblyError::Binding)
    ));
    assert_eq!(task.used(TaskWorkKind::StateQuery), 3);
    assert_eq!(checks.calls.get(), 0);
}

#[test]
fn active_original_child_plan_is_preserved_separately_from_current_world_and_goal_progress() {
    let d = context_declaration();
    let mut task = TaskPlanCoordinator::new(d.clone());
    let selected = intent(4, 1.0);
    let pending = step(&mut task, 20, selected, 10);
    let checks = SourceChecks {
        calls: Cell::new(0),
        mixed: false,
    };
    let world = [selected.selection()];
    let mut i = input(&checks);
    i.world = &world;
    let p = ContextAssembler::new(d, scope())
        .expect("binding")
        .assemble(&mut task, i, time(11))
        .expect("active progress");
    let active = p.progress().active_plan().expect("original admitted child");
    assert_eq!(active.child(), pending.settlement().execution_id());
    assert_eq!(active.world_target(), Some(selected.selection()));
    assert_eq!(active.temporal_at(time(11)), ContextTemporalStatus::Current);
    assert_eq!(
        active.temporal_at(time(120)),
        ContextTemporalStatus::Expired
    );
    assert_eq!(p.progress().phase(), ContextTaskPhase::Executing);
    assert!(p.progress().visited().is_empty());
    assert_eq!(p.progress().usage().motions, 1);
}

#[test]
fn different_episode_references_cannot_duplicate_one_original_child_in_the_recent_window() {
    let (mut task, references) = settled_five();
    let original = references[4];
    let source = original.source();
    let duplicate = ContextReceiptReference::new(
        MemorySourceReference::new(
            source.scope(),
            source.task(),
            MemorySourceKind::Episode {
                episode: EpisodeId::from_u128(999),
                execution: original.execution(),
            },
            source.digest(),
            source.version(),
            source.recorded_at(),
        )
        .expect("different archive for same child"),
        original.outcome(),
        original.settled_at(),
        original.adopted_at(),
    )
    .expect("shape only");
    let checks = SourceChecks {
        calls: Cell::new(0),
        mixed: false,
    };
    let supplied = [original, duplicate];
    let mut i = input(&checks);
    i.receipts = &supplied;
    assert!(matches!(
        ContextAssembler::new(context_declaration(), scope())
            .expect("binding")
            .assemble(&mut task, i, time(60)),
        Err(TaskContextAssemblyError::Binding)
    ));
    assert_eq!(checks.calls.get(), 0);
    assert_eq!(task.used(TaskWorkKind::StateQuery), 1);
}
