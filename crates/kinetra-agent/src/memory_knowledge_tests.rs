//! Exact attributed assertion sources, correction prefixes and historical lifecycle.
use super::*;
use kinetra_core::*;
use kinetra_protocol::{KNOWLEDGE_ARCHIVE_VERSION, KnowledgeSourceArchive};
fn at(epoch: u128, nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::new(ClockKind::Monotonic, ClockId::new(epoch).expect("clock")),
        nanos,
    )
}
fn fixture(
    task: u128,
    robot: u128,
    text: &str,
    origin: KnowledgeAttribution,
) -> (TaskDeclaration, KnowledgeStatement) {
    let identity = TaskIdentity::new(
        TaskId::from_u128(task),
        SessionId::from_u128(task + 1),
        PrincipalId::from_u128(3),
        at(task, 1),
        at(task, 100),
    )
    .expect("task");
    let declaration = TaskDeclaration::new(
        identity,
        VisitAndReturnGoal::new(&[WorldEntityId::from_u128(4)], WorldEntityId::from_u128(6))
            .expect("goal"),
        TaskLimits::new(3, 1, 8, 24).expect("limits"),
    )
    .expect("declaration");
    let statement = KnowledgeStatement::new(
        MemoryScope::new(identity.principal(), RobotId::new(robot).expect("robot")).expect("scope"),
        identity,
        at(task, 10),
        KnowledgeTopic::Scene,
        origin,
        None,
        text,
    )
    .expect("original statement");
    (declaration, statement)
}
fn retention() -> MemoryRetention {
    let domain = ClockDomain::new(ClockKind::Realtime, ClockId::new(1).expect("epoch"));
    MemoryRetention::new(
        Timestamp::from_nanos(domain, 100),
        Timestamp::from_nanos(domain, 200),
    )
    .expect("retention")
}
fn decode(archive: &KnowledgeSourceArchive) -> (MemoryKnowledgeProjection, MemorySourceReference) {
    let bytes = archive.encode().expect("canonical complete source");
    let (_, digest) =
        KnowledgeSourceArchive::decode_with_digest(&bytes).expect("whole fingerprint");
    let (_, last) = archive.statements().last().expect("complete history");
    let source = MemorySourceReference::new(
        last.scope(),
        last.task(),
        MemorySourceKind::Task,
        digest,
        StateVersion::new(u64::from(KNOWLEDGE_ARCHIVE_VERSION)),
        last.recorded_at(),
    )
    .expect("independent source facts");
    (
        AgentMemoryKnowledgeReader::new(source)
            .decode(&bytes)
            .expect("complete source verification"),
        source,
    )
}
#[test]
fn knowledge_model_summary_stays_unverified_and_operator_assertion_never_establishes_physical_truth()
 {
    let (task, statement) = fixture(
        10,
        77,
        "fixture: object usually on table; must observe again",
        KnowledgeAttribution::ModelSummary,
    );
    let archive =
        KnowledgeSourceArchive::new(MemoryId::new(50).expect("id"), retention(), task, statement)
            .expect("first source");
    let (facts, source) = decode(&archive);
    let record = facts.record().expect("historical record");
    assert_eq!(record.kind(), MemoryKind::Knowledge);
    assert_eq!(record.evidence(), MemoryEvidence::UnverifiedSummary);
    assert!(
        record
            .body()
            .contains("not an independently observed scene")
    );
    assert_eq!(
        facts.inspect(&source, &record),
        MemorySourceStatus::Verified
    );
    assert!(
        MemoryRecord::new(
            record.id(),
            record.revision(),
            record.scope(),
            record.kind(),
            record.created_at(),
            record.retention(),
            MemoryEvidence::VerifiedSuccess,
            record.conditions(),
            record.body(),
            &["knowledge-v1"],
            record.sources()
        )
        .is_err()
    );
    let (decl, statement) = archive.statements().next().expect("first event");
    assert!(
        archive.append(decl.clone(), statement.clone()).is_err(),
        "same original assertion is not new evidence"
    );
    let bytes = archive.encode().expect("source");
    let wrong = MemorySourceReference::new(
        source.scope(),
        source.task(),
        source.kind(),
        [9; 32],
        source.version(),
        source.recorded_at(),
    )
    .expect("wrong digest assertion");
    assert!(
        AgentMemoryKnowledgeReader::new(wrong)
            .decode(&bytes)
            .is_err()
    );
    let (_, bad) = fixture(
        10,
        78,
        "foreign robot",
        KnowledgeAttribution::OperatorStatement,
    );
    assert!(
        archive
            .append(archive.statements().next().expect("task").0.clone(), bad)
            .is_err()
    );
    let identity = source.task();
    assert!(
        KnowledgeStatement::new(
            source.scope(),
            identity,
            identity.deadline(),
            KnowledgeTopic::Preference,
            KnowledgeAttribution::OperatorStatement,
            None,
            "late"
        )
        .is_err()
    );
    assert!(
        KnowledgeStatement::new(
            source.scope(),
            identity,
            source.recorded_at(),
            KnowledgeTopic::Preference,
            KnowledgeAttribution::OperatorStatement,
            None,
            &"x".repeat(MAX_KNOWLEDGE_TEXT_BYTES + 1)
        )
        .is_err()
    );
    println!(
        "knowledge_attribution model_summary=unverified operator_statement_not_physical=true original_source_pinned=true wrong_scope_rejected=true original_time_retained=true provider=none"
    );
}
#[test]
fn knowledge_cross_task_correction_preserves_first_creation_retention_and_all_original_prefixes() {
    let (task, statement) = fixture(
        10,
        77,
        "fixture unverified scene",
        KnowledgeAttribution::ModelSummary,
    );
    let first =
        KnowledgeSourceArchive::new(MemoryId::new(51).expect("id"), retention(), task, statement)
            .expect("first");
    let first_bytes = first.encode().expect("original immutable bytes");
    let (old, _) = decode(&first);
    let old_record = old.record().expect("old record");
    let (task, statement) = fixture(
        20,
        77,
        "fixture operator correction: still requires observation",
        KnowledgeAttribution::OperatorStatement,
    );
    let current = first
        .append(task.clone(), statement)
        .expect("new task evidence");
    let (latest, current_source) = decode(&current);
    let joined = latest.with_anchor(&old).expect("independent first source");
    let next = joined
        .correct(&old, &old_record)
        .expect("strict prefix correction");
    assert_eq!(next.created_at(), old_record.created_at());
    assert_eq!(next.retention(), old_record.retention());
    assert_eq!(next.evidence(), MemoryEvidence::RecordedFact);
    assert_eq!(next.revision().get(), 2);
    assert_eq!(next.sources().len(), 2);
    assert_eq!(
        current
            .prefix(MemoryRevision::FIRST)
            .expect("original prefix")
            .encode()
            .expect("bytes"),
        first_bytes
    );
    let mut index = kinetra_runtime::MemoryIndex::new(next.scope());
    index.insert(old_record.clone()).expect("first insert");
    index
        .correct(MemoryRevision::FIRST, next.clone())
        .expect("CAS correction");
    assert!(index.correct(MemoryRevision::FIRST, next.clone()).is_err());
    let query = MemoryQuery::new(
        next.scope(),
        task.identity(),
        "knowledge-v1",
        None,
        Some(retention().anchor()),
    )
    .expect("different task query");
    let hits = index.query(&query, &joined).expect("shared scope history");
    assert_eq!(hits.hits(), &[&next]);
    assert_eq!(
        joined.inspect(&current_source, &next),
        MemorySourceStatus::Verified
    );
    refuse_rewritten_prefix(&first, &old, &old_record);
    index
        .remove(next.id(), next.revision(), retention().anchor())
        .expect("explicit deletion");
    assert!(index.insert(old_record).is_err());
    assert!(
        index
            .query(&query, &joined)
            .expect("no resurrection")
            .hits()
            .is_empty()
    );
    let query = MemoryQuery::new(
        next.scope(),
        query.task(),
        "knowledge-v1",
        None,
        Some(retention().expires()),
    )
    .expect("expired");
    assert_eq!(
        retention().status(query.retention_now()),
        MemoryRetentionStatus::Expired
    );
    println!(
        "knowledge_revision full_prefix=true independent_anchor=true cross_task=true creation_retention_unchanged=true explicit_operator_confirmation=true stale_cas_rejected=true rewritten_history_rejected=true deletion_not_revived=true provider=none"
    );
}
#[test]
fn knowledge_source_codec_is_canonical_bounded_and_never_silently_truncates_history() {
    let (task, statement) = fixture(
        10,
        77,
        "initial fixture",
        KnowledgeAttribution::ModelSummary,
    );
    let mut archive =
        KnowledgeSourceArchive::new(MemoryId::new(52).expect("id"), retention(), task, statement)
            .expect("first");
    for i in 1..MAX_KNOWLEDGE_REVISIONS {
        let (task, statement) = fixture(
            10 + u128::try_from(i).expect("bounded"),
            77,
            &format!("fixture revision {i}"),
            KnowledgeAttribution::ModelSummary,
        );
        archive = archive.append(task, statement).expect("finite history");
    }
    let (task, statement) = fixture(30, 77, "over capacity", KnowledgeAttribution::ModelSummary);
    assert!(archive.append(task, statement).is_err());
    assert_eq!(archive.statements().len(), MAX_KNOWLEDGE_REVISIONS);
    let bytes = archive.encode().expect("complete bytes");
    assert_eq!(
        KnowledgeSourceArchive::read_from(&mut bytes.as_slice()).expect("strict reopen"),
        archive
    );
    for offset in [8, 12, 16, bytes.len() - 1] {
        let mut corrupt = bytes.clone();
        corrupt[offset] ^= 1;
        assert!(KnowledgeSourceArchive::decode_with_digest(&corrupt).is_err());
    }
    assert!(KnowledgeSourceArchive::read_from(&mut std::io::repeat(0)).is_err());
    let mut extra = bytes.clone();
    extra.push(0);
    assert!(KnowledgeSourceArchive::decode_with_digest(&extra).is_err());
    println!(
        "knowledge_archive complete_revisions=true canonical_reopen=true digest_version_extent_rejected=true history_capacity_refused=true infinite_reader_bounded=true no_truncation=true provider=none"
    );
}

fn refuse_rewritten_prefix(
    first: &KnowledgeSourceArchive,
    old: &MemoryKnowledgeProjection,
    old_record: &MemoryRecord,
) {
    let (task, statement) = fixture(
        10,
        77,
        "rewritten first statement",
        KnowledgeAttribution::ModelSummary,
    );
    let forged = KnowledgeSourceArchive::new(first.id(), retention(), task, statement)
        .expect("individually valid other root");
    let (task, statement) = fixture(
        20,
        77,
        "fixture operator correction: still requires observation",
        KnowledgeAttribution::OperatorStatement,
    );
    let (forged, _) = decode(
        &forged
            .append(task, statement)
            .expect("valid resealed history"),
    );
    assert!(forged.with_anchor(old).is_err());
    assert!(forged.correct(old, old_record).is_err());
}

#[test]
fn knowledge_query_checks_retention_scope_and_applicability_before_source_work() {
    let (task, base) = fixture(
        10,
        77,
        "fixture preference; not a task command",
        KnowledgeAttribution::OperatorStatement,
    );
    let conditions =
        MemoryConditions::new(StateVersion::new(1), SkillRevision::new(1).expect("skill"))
            .expect("body/skill");
    let statement = KnowledgeStatement::new(
        base.scope(),
        base.task(),
        base.recorded_at(),
        KnowledgeTopic::Preference,
        base.attribution(),
        Some(conditions),
        base.text(),
    )
    .expect("historical preference");
    let archive =
        KnowledgeSourceArchive::new(MemoryId::new(60).expect("id"), retention(), task, statement)
            .expect("complete source");
    let (facts, _) = decode(&archive);
    let record = facts.record().expect("historical record");
    let mut index = kinetra_runtime::MemoryIndex::new(record.scope());
    index.insert(record.clone()).expect("insert");
    let source = Count {
        calls: std::cell::Cell::new(0),
        facts: &facts,
    };
    let (other, _) = fixture(20, 77, "other task", KnowledgeAttribution::ModelSummary);
    let wrong = MemoryScope::new(
        record.scope().principal(),
        RobotId::new(78).expect("other robot"),
    )
    .expect("scope");
    assert!(
        index
            .query(
                &MemoryQuery::new(
                    wrong,
                    other.identity(),
                    "knowledge-preference",
                    Some(conditions),
                    Some(retention().anchor())
                )
                .expect("query"),
                &source
            )
            .is_err()
    );
    let foreign =
        MemoryConditions::new(StateVersion::new(2), conditions.skill()).expect("other body");
    let mismatch = index
        .query(
            &MemoryQuery::new(
                record.scope(),
                other.identity(),
                "knowledge-preference",
                Some(foreign),
                Some(retention().anchor()),
            )
            .expect("query"),
            &source,
        )
        .expect("exclusion");
    assert_eq!(mismatch.exclusions().conditions, 1);
    let expired = index
        .query(
            &MemoryQuery::new(
                record.scope(),
                other.identity(),
                "knowledge-preference",
                Some(conditions),
                Some(retention().expires()),
            )
            .expect("query"),
            &source,
        )
        .expect("expired exclusion");
    assert_eq!(expired.exclusions().expired, 1);
    assert_eq!(source.calls.get(), 0);
    let hits = index
        .query(
            &MemoryQuery::new(
                record.scope(),
                other.identity(),
                "knowledge-preference",
                Some(conditions),
                Some(retention().anchor()),
            )
            .expect("query"),
            &source,
        )
        .expect("cross-task attributed preference");
    assert_eq!(hits.hits(), &[&record]);
    assert_eq!(source.calls.get(), 1);
    println!(
        "knowledge_query cross_task_preference=true original_conditions=true expired_excluded=true foreign_scope_refused=true prefilter_before_source=true historical_only=true provider=none"
    );
}

struct Count<'a> {
    calls: std::cell::Cell<usize>,
    facts: &'a MemoryKnowledgeProjection,
}
impl MemorySource for Count<'_> {
    fn inspect(&self, s: &MemorySourceReference, r: &MemoryRecord) -> MemorySourceStatus {
        self.calls.set(self.calls.get() + 1);
        self.facts.inspect(s, r)
    }
}
