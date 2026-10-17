//! Controlled source adapters test historical data rules, not real source replay.
use kinetra_core::*;
use kinetra_runtime::{MemoryIndex, MemoryIndexError};
use std::cell::Cell;

fn stamp(domain: ClockDomain, n: u64) -> Timestamp {
    Timestamp::from_nanos(domain, n)
}
fn sim(n: u64) -> Timestamp {
    stamp(ClockDomain::simulation(1).expect("fixture epoch"), n)
}
fn wall(n: u64) -> Timestamp {
    stamp(ClockDomain::realtime(2).expect("fixture civil epoch"), n)
}
fn task(principal: u128, id: u128) -> TaskIdentity {
    TaskIdentity::new(
        TaskId::from_u128(id),
        SessionId::from_u128(id + 10),
        PrincipalId::from_u128(principal),
        sim(0),
        sim(1_000),
    )
    .expect("task fixture")
}
fn scope(principal: u128, robot: u128) -> MemoryScope {
    MemoryScope::new(
        PrincipalId::from_u128(principal),
        RobotId::new(robot).expect("robot"),
    )
    .expect("scope")
}
fn conditions() -> MemoryConditions {
    MemoryConditions::new(StateVersion::new(1), SkillRevision::new(1).expect("skill"))
        .expect("body")
}
fn source(task: TaskIdentity, version: u64) -> MemorySourceReference {
    scoped_source(scope(task.principal().as_u128(), 1), task, version)
}
fn scoped_source(s: MemoryScope, task: TaskIdentity, version: u64) -> MemorySourceReference {
    MemorySourceReference::new(
        s,
        task,
        MemorySourceKind::Episode {
            episode: EpisodeId::from_u128(90),
            execution: ExecutionId::from_u128(91),
        },
        [1; 32],
        StateVersion::new(version),
        sim(version + 10),
    )
    .expect("controlled source")
}
fn record(s: MemoryScope, t: TaskIdentity, id: u128, kind: MemoryKind) -> MemoryRecord {
    MemoryRecord::new(
        MemoryId::new(id).expect("id"),
        MemoryRevision::FIRST,
        s,
        kind,
        sim(20),
        MemoryRetention::new(wall(0), wall(100)).expect("retention"),
        if kind == MemoryKind::Experience {
            MemoryEvidence::VerifiedFailure
        } else {
            MemoryEvidence::RecordedFact
        },
        Some(conditions()),
        "cup old location",
        &["cup"],
        &[scoped_source(s, t, 1)],
    )
    .expect("record")
}
fn query(s: MemoryScope, t: TaskIdentity) -> MemoryQuery {
    MemoryQuery::new(s, t, "cup", Some(conditions()), Some(wall(50))).expect("query")
}
struct Checked {
    status: MemorySourceStatus,
    calls: Cell<usize>,
}
impl Checked {
    fn verified() -> Self {
        Self {
            status: MemorySourceStatus::Verified,
            calls: Cell::new(0),
        }
    }
}
impl MemorySource for Checked {
    fn inspect(&self, _: &MemorySourceReference, _: &MemoryRecord) -> MemorySourceStatus {
        self.calls.set(self.calls.get() + 1);
        self.status
    }
}

struct CheckOutcome;
impl MemorySource for CheckOutcome {
    fn inspect(&self, _: &MemorySourceReference, record: &MemoryRecord) -> MemorySourceStatus {
        if record.evidence() == MemoryEvidence::VerifiedSuccess {
            MemorySourceStatus::Corrupt
        } else {
            MemorySourceStatus::Verified
        }
    }
}

#[test]
fn three_categories_two_users_two_robots_two_tasks_are_isolated() {
    for user in [1, 2] {
        for robot in [1, 2] {
            let s = scope(user, robot);
            let a = task(user, 1);
            let b = task(user, 2);
            let mut index = MemoryIndex::new(s);
            for (id, kind) in [
                (1, MemoryKind::Task(a)),
                (2, MemoryKind::Knowledge),
                (3, MemoryKind::Experience),
            ] {
                index
                    .insert(record(s, a, id, kind))
                    .expect("insert all categories");
            }
            let checks = Checked::verified();
            let current = index.query(&query(s, a), &checks).expect("original task");
            assert_eq!(current.hits().len(), 3);
            let next = index
                .query(&query(s, b), &checks)
                .expect("independent task");
            assert_eq!(
                next.hits().iter().map(|r| r.id().get()).collect::<Vec<_>>(),
                [2, 3]
            );
            assert_eq!(next.exclusions().task_scope, 1);
            assert_eq!(next.hits()[1].evidence(), MemoryEvidence::VerifiedFailure);
            assert_eq!(next.hits()[1].sources()[0].task(), a);
            assert_eq!(next.hits()[1].sources()[0].recorded_at(), sim(11));
            for foreign in [scope(3 - user, robot), scope(user, 3 - robot)] {
                let q = query(foreign, task(foreign.principal().as_u128(), 1));
                let count = checks.calls.get();
                assert!(matches!(
                    index.query(&q, &checks),
                    Err(MemoryIndexError::ScopeMismatch)
                ));
                assert_eq!(
                    checks.calls.get(),
                    count,
                    "foreign queries never inspect sources"
                );
                assert_eq!(
                    index.insert(record(foreign, q.task(), 9, MemoryKind::Knowledge)),
                    Err(MemoryIndexError::ScopeMismatch)
                );
            }
        }
    }
}

#[test]
fn results_are_bounded_stable_and_omissions_are_explicit() {
    let s = scope(1, 1);
    let t = task(1, 1);
    let mut index = MemoryIndex::new(s);
    for id in (1..=MAX_MEMORY_RECORDS as u128).rev() {
        index
            .insert(record(s, t, id, MemoryKind::Knowledge))
            .expect("fixed capacity");
    }
    assert_eq!(index.len(), MAX_MEMORY_RECORDS);
    assert_eq!(
        index.insert(record(s, t, 257, MemoryKind::Knowledge)),
        Err(MemoryIndexError::Capacity)
    );
    assert_eq!(
        index.insert(record(s, t, 1, MemoryKind::Knowledge)),
        Err(MemoryIndexError::Duplicate)
    );
    let checks = Checked::verified();
    let result = index.query(&query(s, t), &checks).expect("bounded query");
    assert_eq!(
        result
            .hits()
            .iter()
            .map(|r| r.id().get())
            .collect::<Vec<_>>(),
        (1..=8).collect::<Vec<_>>()
    );
    assert_eq!(result.omitted_count(), 248);
    assert_eq!(checks.calls.get(), 256);
}

#[test]
fn unknown_or_invalid_sources_do_not_become_verified_memory() {
    let s = scope(1, 1);
    let t = task(1, 1);
    let mut index = MemoryIndex::new(s);
    index
        .insert(record(s, t, 1, MemoryKind::Experience))
        .expect("historical assertion");
    for status in [
        MemorySourceStatus::Missing,
        MemorySourceStatus::Corrupt,
        MemorySourceStatus::Unchecked,
    ] {
        let checks = Checked {
            status,
            calls: Cell::new(0),
        };
        let result = index
            .query(&query(s, t), &checks)
            .expect("explicit source status");
        assert!(result.hits().is_empty());
        let excluded = result.exclusions();
        assert_eq!(
            excluded.source_missing + excluded.source_corrupt + excluded.source_unchecked,
            1
        );
    }
    let failure = index
        .query(&query(s, t), &CheckOutcome)
        .expect("actual failure remains failure");
    assert_eq!(
        failure.hits()[0].evidence(),
        MemoryEvidence::VerifiedFailure
    );
    let claimed = MemoryRecord::new(
        MemoryId::new(2).expect("id"),
        MemoryRevision::FIRST,
        s,
        MemoryKind::Experience,
        sim(20),
        MemoryRetention::new(wall(0), wall(100)).expect("window"),
        MemoryEvidence::VerifiedSuccess,
        Some(conditions()),
        "cup",
        &[],
        &[source(t, 1)],
    )
    .expect("assertion is not trusted");
    index.insert(claimed).expect("record assertion");
    let result = index
        .query(&query(s, t), &CheckOutcome)
        .expect("projection validation");
    assert_eq!(result.hits().len(), 1);
    assert_eq!(result.exclusions().source_corrupt, 1);
}

#[test]
fn retention_cannot_be_refreshed_by_a_new_epoch_or_query() {
    let s = scope(1, 1);
    let t = task(1, 1);
    let mut index = MemoryIndex::new(s);
    index
        .insert(record(s, t, 1, MemoryKind::Knowledge))
        .expect("record");
    for now in [
        None,
        Some(stamp(ClockDomain::realtime(3).expect("new epoch"), 50)),
        Some(sim(50)),
    ] {
        let q = MemoryQuery::new(s, t, "", Some(conditions()), now).expect("query");
        let result = index
            .query(&q, &Checked::verified())
            .expect("conservative uncertainty");
        assert!(result.hits().is_empty());
        assert_eq!(result.exclusions().clock_uncertain, 1);
    }
    for n in [100, 101] {
        let q = MemoryQuery::new(s, t, "", Some(conditions()), Some(wall(n))).expect("query");
        assert_eq!(
            index
                .query(&q, &Checked::verified())
                .expect("expired")
                .exclusions()
                .expired,
            1
        );
    }
    let q = MemoryQuery::new(s, t, "", None, Some(wall(50))).expect("unknown body");
    assert_eq!(
        index
            .query(&q, &Checked::verified())
            .expect("unknown applicability")
            .exclusions()
            .conditions,
        1
    );
    let retention = MemoryRetention::new(wall(10), wall(100)).expect("window");
    assert_eq!(
        retention.status(Some(wall(9))),
        MemoryRetentionStatus::ClockUncertain
    );
}

#[test]
fn correction_requires_new_evidence_and_exact_version_then_removal_is_immediate() {
    let s = scope(1, 1);
    let t = task(1, 1);
    let mut index = MemoryIndex::new(s);
    index
        .insert(record(s, t, 1, MemoryKind::Knowledge))
        .expect("record");
    let make = |version| {
        MemoryRecord::new(
            MemoryId::new(1).expect("id"),
            MemoryRevision::new(2).expect("next"),
            s,
            MemoryKind::Knowledge,
            sim(20),
            MemoryRetention::new(wall(0), wall(100)).expect("window"),
            MemoryEvidence::RecordedFact,
            Some(conditions()),
            "cup new location",
            &[],
            &[source(t, version)],
        )
        .expect("correction")
    };
    assert_eq!(
        index.correct(MemoryRevision::FIRST, make(1)),
        Err(MemoryIndexError::NewEvidenceRequired)
    );
    index
        .correct(MemoryRevision::FIRST, make(2))
        .expect("new evidence correction");
    assert_eq!(
        index.correct(MemoryRevision::FIRST, make(3)),
        Err(MemoryIndexError::RevisionConflict)
    );
    let result = index
        .query(&query(s, t), &Checked::verified())
        .expect("corrected read");
    assert_eq!(result.hits()[0].body(), "cup new location");
    assert_eq!(result.hits()[0].created_at(), sim(20));
    assert_eq!(result.hits()[0].sources()[0].recorded_at(), sim(12));
    assert_eq!(
        index.remove(
            MemoryId::new(1).expect("id"),
            MemoryRevision::FIRST,
            sim(30)
        ),
        Err(MemoryIndexError::RevisionConflict)
    );
    let removed = index
        .remove(
            MemoryId::new(1).expect("id"),
            MemoryRevision::new(2).expect("revision"),
            sim(30),
        )
        .expect("volatile removal");
    assert_eq!(removed.sources()[0].task(), t);
    assert!(
        index
            .query(&query(s, t), &Checked::verified())
            .expect("removed")
            .hits()
            .is_empty()
    );
    assert!(index.is_empty());
}

#[test]
fn contracts_reject_oversized_foreign_and_unsubstantiated_physical_assertions() {
    let s = scope(1, 1);
    let t = task(1, 1);
    let retention = MemoryRetention::new(wall(0), wall(100)).expect("window");
    let make = |body: &str, tags: &[&str], sources: &[MemorySourceReference], evidence| {
        MemoryRecord::new(
            MemoryId::new(1).expect("id"),
            MemoryRevision::FIRST,
            s,
            MemoryKind::Experience,
            sim(20),
            retention,
            evidence,
            Some(conditions()),
            body,
            tags,
            sources,
        )
    };
    assert!(
        make(
            &"中".repeat(683),
            &[],
            &[source(t, 1)],
            MemoryEvidence::RecordedFact
        )
        .is_err()
    );
    assert!(
        make(
            "cup",
            &["x"; 9],
            &[source(t, 1)],
            MemoryEvidence::RecordedFact
        )
        .is_err()
    );
    assert!(
        make(
            "cup",
            &[&"x".repeat(65)],
            &[source(t, 1)],
            MemoryEvidence::RecordedFact
        )
        .is_err()
    );
    assert!(make("cup", &[], &[source(t, 1); 9], MemoryEvidence::RecordedFact).is_err());
    assert!(make("cup", &[], &[], MemoryEvidence::RecordedFact).is_err());
    assert!(
        make(
            "cup",
            &[],
            &[source(task(2, 1), 1)],
            MemoryEvidence::RecordedFact
        )
        .is_err()
    );
    assert!(
        make(
            "cup",
            &[],
            &[scoped_source(scope(1, 2), t, 1)],
            MemoryEvidence::RecordedFact
        )
        .is_err()
    );
    let nonphysical = MemorySourceReference::new(
        s,
        t,
        MemorySourceKind::Task,
        [1; 32],
        StateVersion::new(1),
        sim(10),
    )
    .expect("task source");
    assert!(make("cup", &[], &[nonphysical], MemoryEvidence::VerifiedSuccess).is_err());
}

#[test]
fn reserved_identities_invalid_queries_and_retention_are_rejected() {
    let s = scope(1, 1);
    let t = task(1, 1);
    assert!(MemoryId::new(0).is_err());
    assert!(RobotId::new(0).is_err());
    assert!(MemoryRevision::new(0).is_err());
    assert!(MemoryRevision::new(u64::MAX).expect("max").next().is_err());
    assert!(
        MemorySourceReference::new(
            s,
            t,
            MemorySourceKind::Task,
            [0; 32],
            StateVersion::new(1),
            sim(10)
        )
        .is_err()
    );
    assert!(
        MemorySourceReference::new(
            s,
            t,
            MemorySourceKind::Task,
            [1; 32],
            StateVersion::new(1),
            stamp(ClockDomain::simulation(9).expect("foreign epoch"), 1_000)
        )
        .is_err()
    );
    assert!(MemoryQuery::new(s, task(2, 1), "cup", None, None).is_err());
    assert!(MemoryQuery::new(s, t, &"x".repeat(257), None, None).is_err());
    assert!(MemoryQuery::new(s, t, "\n", None, None).is_err());
    assert!(MemoryRetention::new(sim(0), sim(100)).is_err());
    assert!(MemoryRetention::new(wall(100), wall(100)).is_err());
}

#[test]
fn late_terminal_source_keeps_original_time_and_expired_task() {
    let t = task(1, 1);
    let late = MemorySourceReference::new(
        scope(1, 1),
        t,
        MemorySourceKind::Episode {
            episode: EpisodeId::from_u128(90),
            execution: ExecutionId::from_u128(91),
        },
        [1; 32],
        StateVersion::new(2),
        sim(1_001),
    )
    .expect("late stop is valid historical evidence");
    assert_eq!(late.recorded_at(), sim(1_001));
    assert_eq!(late.task().deadline(), sim(1_000));
    assert!(late.task().require_live_at(sim(1_001)).is_err());
    let past = TaskIdentity::new(t.id(), t.session(), t.principal(), sim(10), sim(1_000))
        .expect("later declaration");
    assert!(
        MemorySourceReference::new(
            scope(1, 1),
            past,
            MemorySourceKind::Task,
            [1; 32],
            StateVersion::new(2),
            sim(9)
        )
        .is_err()
    );
}

#[test]
fn source_adapter_can_reject_fabricated_text_despite_matching_byte_reference_and_outcome() {
    struct Projection;
    impl MemorySource for Projection {
        fn inspect(&self, _: &MemorySourceReference, record: &MemoryRecord) -> MemorySourceStatus {
            if record.body() == "cup old location" && record.conditions() == Some(conditions()) {
                MemorySourceStatus::Verified
            } else {
                MemorySourceStatus::Corrupt
            }
        }
    }
    let s = scope(1, 1);
    let t = task(1, 1);
    let original = record(s, t, 1, MemoryKind::Knowledge);
    let forged = MemoryRecord::new(
        MemoryId::new(2).expect("id"),
        MemoryRevision::FIRST,
        s,
        MemoryKind::Knowledge,
        original.created_at(),
        original.retention(),
        original.evidence(),
        original.conditions(),
        "cup fabricated location",
        original
            .tags()
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<&str>>()
            .as_slice(),
        original.sources(),
    )
    .expect("metadata assertion alone is not trust");
    let mut index = MemoryIndex::new(s);
    index.insert(original).expect("original");
    index.insert(forged).expect("untrusted assertion");
    let result = index
        .query(&query(s, t), &Projection)
        .expect("full projection check");
    assert_eq!(result.hits().len(), 1);
    assert_eq!(result.hits()[0].id().get(), 1);
    assert_eq!(result.exclusions().source_corrupt, 1);
}

fn with_retention(
    original: &MemoryRecord,
    retention: MemoryRetention,
    revision: u64,
) -> MemoryRecord {
    MemoryRecord::new(
        original.id(),
        MemoryRevision::new(revision).expect("fixture revision"),
        original.scope(),
        original.kind(),
        original.created_at(),
        retention,
        original.evidence(),
        original.conditions(),
        original.body(),
        &["cup"],
        original.sources(),
    )
    .expect("original assertion with explicit fixture retention")
}
#[test]
fn expiration_is_atomic_across_categories_and_preserves_retained_records_and_tombstones() {
    let s = scope(1, 1);
    let t = task(1, 1);
    let mut index = MemoryIndex::new(s);
    for (id, kind) in [
        (1, MemoryKind::Task(t)),
        (2, MemoryKind::Knowledge),
        (3, MemoryKind::Experience),
    ] {
        index
            .insert(record(s, t, id, kind))
            .expect("three categories");
    }
    let retained = with_retention(
        &record(s, t, 4, MemoryKind::Knowledge),
        MemoryRetention::new(wall(0), wall(200)).expect("future"),
        1,
    );
    index.insert(retained.clone()).expect("retained");
    let removed = record(s, t, 5, MemoryKind::Knowledge);
    index.insert(removed).expect("deleted later");
    index
        .remove(
            MemoryId::new(5).expect("id"),
            MemoryRevision::FIRST,
            wall(50),
        )
        .expect("prior tombstone");
    let before = index.snapshot().expect("original");
    assert_eq!(index.expire(Some(wall(100))).expect("boundary expires"), 3);
    let after = index.snapshot().expect("complete batch");
    assert_eq!(after.records(), &[retained]);
    assert_eq!(after.tombstones().len(), 4);
    assert_eq!(after.tombstones()[0], before.tombstones()[0]);
    assert_eq!(after.generation().get(), before.generation().get() + 3);
    for deletion in &after.tombstones()[1..] {
        assert_eq!(deletion.revision().get(), 2);
        assert_eq!(deletion.removed_at(), wall(100));
    }
    let mut reopened = MemoryIndex::from_snapshot(&after);
    assert_eq!(reopened.expire(Some(wall(100))).expect("idempotent"), 0);
    assert_eq!(reopened.snapshot().expect("unchanged"), after);
    for id in 1..=5 {
        if id != 4 {
            assert_eq!(
                reopened.insert(record(s, t, id, MemoryKind::Knowledge)),
                Err(MemoryIndexError::Duplicate)
            );
        }
    }
    println!(
        "memory_expiration atomic_batch=true all_categories=true retained_exact=true tombstones_preserved=true boundary_exclusive=true reopen_no_resurrection=true sources_io=none"
    );
}
#[test]
fn expiration_uncertain_clock_rejects_entire_batch_without_a_removed_prefix() {
    let s = scope(1, 1);
    let t = task(1, 1);
    for retention in [
        MemoryRetention::new(
            stamp(ClockDomain::realtime(3).expect("other epoch"), 0),
            stamp(ClockDomain::realtime(3).expect("other epoch"), 100),
        )
        .expect("foreign"),
        MemoryRetention::new(wall(150), wall(200)).expect("rollback anchor"),
    ] {
        let mut index = MemoryIndex::new(s);
        index
            .insert(record(s, t, 1, MemoryKind::Knowledge))
            .expect("first is expired");
        index
            .insert(with_retention(
                &record(s, t, 2, MemoryKind::Knowledge),
                retention,
                1,
            ))
            .expect("later uncertain");
        let before = index.snapshot().expect("before");
        for now in [None, Some(sim(100)), Some(wall(100))] {
            assert_eq!(index.expire(now), Err(MemoryIndexError::ClockUncertain));
            assert_eq!(index.snapshot().expect("atomic refusal"), before);
        }
    }
    println!(
        "memory_expiration_clock missing=refused noncivil=refused foreign_epoch=refused rollback=refused partial_removal=false"
    );
}
#[test]
fn expiration_revision_overflow_is_atomic_and_full_capacity_remains_bounded() {
    let s = scope(1, 1);
    let t = task(1, 1);
    for (generation, revision) in [(u64::MAX - 1, 1), (u64::MAX, u64::MAX)] {
        let a = record(s, t, 1, MemoryKind::Knowledge);
        let b = with_retention(
            &record(s, t, 2, MemoryKind::Knowledge),
            a.retention(),
            revision,
        );
        let original = MemorySnapshot::new(
            s,
            MemoryRevision::new(generation).expect("generation"),
            &[a, b],
            &[],
        )
        .expect("valid extreme snapshot");
        let mut index = MemoryIndex::from_snapshot(&original);
        assert!(matches!(
            index.expire(Some(wall(100))),
            Err(MemoryIndexError::Contract(_))
        ));
        assert_eq!(index.snapshot().expect("no prefix"), original);
    }
    let mut full = MemoryIndex::new(s);
    for id in 1..=MAX_MEMORY_RECORDS as u128 {
        full.insert(record(s, t, id, MemoryKind::Knowledge))
            .expect("finite identities");
    }
    assert_eq!(
        full.expire(Some(wall(100))).expect("full batch"),
        MAX_MEMORY_RECORDS
    );
    assert!(full.is_empty());
    assert_eq!(
        full.snapshot().expect("tombstones").tombstones().len(),
        MAX_MEMORY_RECORDS
    );
    assert_eq!(
        full.insert(record(s, t, 999, MemoryKind::Knowledge)),
        Err(MemoryIndexError::Capacity)
    );
    println!(
        "memory_expiration_capacity revision_overflow=atomic_refusal complete_batch=256 identity_capacity_not_reclaimed=true tombstones=256"
    );
}

#[test]
fn expiration_before_deadline_is_an_exact_noop_and_never_refreshes_retention() {
    let s = scope(1, 1);
    let t = task(1, 1);
    let mut index = MemoryIndex::new(s);
    index
        .insert(record(s, t, 1, MemoryKind::Knowledge))
        .expect("bounded original");
    let before = index.snapshot().expect("original");
    assert_eq!(index.expire(Some(wall(99))).expect("not expired"), 0);
    assert_eq!(index.snapshot().expect("no rewrite"), before);
    let mut empty = MemoryIndex::new(s);
    assert_eq!(empty.expire(None), Err(MemoryIndexError::ClockUncertain));
    assert_eq!(
        empty.expire(Some(wall(100))).expect("empty trusted clock"),
        0
    );
    assert_eq!(empty.generation(), MemoryRevision::FIRST);
}
