//! Explicit read-only historical Memory composition for the existing offline replay entry.
use super::Result;
use kinetra_core::{MemoryScope, RobotId, TaskDeclaration};
use kinetra_openai::BrainClosedHistory;
use kinetra_protocol::{
    ContextQueryArchive, MemoryQueryArchive, TaskCommandCloseRecord, TaskCommandEvent,
    TaskCommandRecord,
};
use std::{ffi::OsString, fs::File, path::Path};

pub(super) struct Options {
    robot: RobotId,
}
impl Options {
    pub(super) fn take(args: &mut Vec<OsString>) -> Result<Option<Self>> {
        let Some(index) = args.iter().position(|arg| arg == "--memory-robot") else {
            return Ok(None);
        };
        let value = args
            .get(index + 1)
            .and_then(|value| value.to_str())
            .ok_or("missing independent Memory robot identity")?;
        let robot = RobotId::new(super::parse_original_id(value)?)?;
        args.drain(index..=index + 1);
        if args.iter().any(|arg| arg == "--memory-robot") {
            return Err("duplicate independent Memory scope".into());
        }
        Ok(Some(Self { robot }))
    }
    pub(super) fn verify(
        &self,
        history: &BrainClosedHistory,
        close: &TaskCommandCloseRecord,
        records: &[TaskCommandRecord],
        original: &TaskDeclaration,
        directory: &Path,
    ) -> Result<u16> {
        let mut queries = Vec::with_capacity(kinetra_openai::MAX_MODEL_ATTEMPTS);
        for record in records {
            let TaskCommandEvent::Input { bytes, .. } = record.event() else {
                continue;
            };
            if !matches!(
                bytes
                    .split(u8::is_ascii_whitespace)
                    .find(|part| !part.is_empty()),
                Some(b"memory" | b"memory-hex")
            ) {
                continue;
            }
            if queries.len() == kinetra_openai::MAX_MODEL_ATTEMPTS {
                return Err("Memory archive count exceeds original model bound".into());
            }
            let path = directory.join(format!("memory-query-{}.pb", record.input_index()));
            let prepared = MemoryQueryArchive::read_from(&mut File::open(path)?)?;
            queries.push(delivered_query(directory, record.input_index(), prepared)?);
        }
        let contexts = records
            .iter()
            .filter_map(|record| {
                let TaskCommandEvent::Input { bytes, .. } = record.event() else {
                    return None;
                };
                (bytes.split(u8::is_ascii_whitespace).find(|p| !p.is_empty()) == Some(b"context"))
                    .then_some(record.input_index())
            })
            .collect::<Vec<_>>();
        if contexts.len() > kinetra_openai::MAX_MODEL_ATTEMPTS {
            return Err("Context archive count exceeds original model bound".into());
        }
        let contexts = contexts
            .into_iter()
            .map(|input| -> Result<ContextQueryArchive> { delivered_context(directory, input) })
            .collect::<Result<Vec<_>>>()?;
        let scope = MemoryScope::new(original.identity().principal(), self.robot)?;
        Ok(if contexts.is_empty() {
            history.verify_worker_memory_observations(close, records, original, scope, &queries)?
        } else {
            history.verify_worker_context_observations(
                close, records, original, scope, &queries, &contexts,
            )?
        })
    }
}
/// Cold selection accepts only a strictly bound actual delivery-expiry receipt.
fn delivered_context(directory: &std::path::Path, input: u16) -> Result<ContextQueryArchive> {
    let prepared = ContextQueryArchive::read_from(&mut File::open(
        directory.join(format!("context-query-{input}.pb")),
    )?)?;
    match File::open(directory.join(format!("context-expired-{input}.pb"))) {
        Ok(mut file) => {
            let delivered = ContextQueryArchive::read_from(&mut file)?;
            prepared.verify_delivery_expiry(&delivered)?;
            Ok(delivered)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(prepared),
        Err(error) => Err(error.into()),
    }
}
/// Prepared data stays original; only one exactly bound expiry/capacity refusal may replace delivery.
fn delivered_query(
    directory: &Path,
    input: u16,
    prepared: MemoryQueryArchive,
) -> Result<MemoryQueryArchive> {
    let mut delivered = None;
    for (name, capacity) in [("memory-expired", false), ("memory-capacity", true)] {
        let mut file = match File::open(directory.join(format!("{name}-{input}.pb"))) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        let record = MemoryQueryArchive::read_from(&mut file)?;
        if capacity {
            validate_capacity(&prepared, &record)?;
        } else {
            validate_expiry(&prepared, &record)?;
        }
        if delivered.replace(record).is_some() {
            return Err("multiple original Memory delivery refusals".into());
        }
    }
    Ok(delivered.unwrap_or(prepared))
}
fn validate_capacity(prepared: &MemoryQueryArchive, delivered: &MemoryQueryArchive) -> Result<()> {
    use kinetra_protocol::{AgentMemoryRejectionCode, MemoryQueryOutcome};
    let (MemoryQueryOutcome::Response(response), MemoryQueryOutcome::Rejected(rejected)) =
        (prepared.outcome(), delivered.outcome())
    else {
        return Err("Memory capacity delivery requires an original prepared response".into());
    };
    if prepared.encode()?.len() <= 7500
        || rejected.request() != response.request()
        || rejected.code() != AgentMemoryRejectionCode::Capacity
        || rejected.charge() != Some((response.ordinal(), response.query_ordinal()))
        || rejected
            .at()
            .checked_duration_since(response.completed_at())
            .is_err()
        || rejected
            .wall_elapsed()
            .is_none_or(|elapsed| elapsed < response.wall_elapsed())
    {
        return Err("Memory capacity delivery differs from the original bounded response".into());
    }
    Ok(())
}
fn validate_expiry(prepared: &MemoryQueryArchive, delivered: &MemoryQueryArchive) -> Result<()> {
    use kinetra_protocol::{AgentMemoryRejectionCode, MemoryQueryOutcome};
    let (MemoryQueryOutcome::Response(response), MemoryQueryOutcome::Rejected(rejected)) =
        (prepared.outcome(), delivered.outcome())
    else {
        return Err("Memory delivery expiry requires an original prepared response".into());
    };
    let wait = response
        .request()
        .declaration()
        .identity()
        .deadline()
        .checked_duration_since(response.request().requested_at())?
        .min(std::time::Duration::from_millis(100));
    if rejected.request() != response.request()
        || rejected.code() != AgentMemoryRejectionCode::Expired
        || rejected.charge() != Some((response.ordinal(), response.query_ordinal()))
        || rejected
            .at()
            .checked_duration_since(response.completed_at())
            .is_err()
        || !rejected
            .wall_elapsed()
            .is_some_and(|elapsed| elapsed >= wait && elapsed >= response.wall_elapsed())
    {
        return Err("Memory delivery expiry differs from its original read or deadline".into());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_core::*;
    use kinetra_protocol::{
        AgentMemoryQueryRejected, AgentMemoryQueryRequest, AgentMemoryQueryResponse,
        AgentMemoryReadCompletion, AgentMemoryReadHealth, AgentMemoryRejectionCode,
        MemoryQueryOutcome,
    };
    #[test]
    fn cold_context_delivery_preserves_preparation_and_refuses_corrupt_or_unbound_expiry() {
        use kinetra_protocol::{
            AgentContextQueryRejected, AgentContextRejectionCode, ContextQueryOutcome,
        };
        let raw: serde_json::Value = serde_json::from_str(include_str!(
            "../../kinetra-openai/src/context_actual_healthy_reply.json"
        ))
        .expect("actual original Worker bridge");
        let hex = raw["context_query_archive_hex"]
            .as_str()
            .expect("original hex");
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("original hex byte"))
            .collect::<Vec<_>>();
        let prepared = ContextQueryArchive::decode_with_digest(&bytes)
            .expect("cold original")
            .0;
        let ContextQueryOutcome::Response(response) = prepared.outcome() else {
            panic!("original preparation");
        };
        let directory = std::env::temp_dir().join(format!(
            "kinetra-cold-context-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir(&directory).expect("exclusive test directory");
        std::fs::write(directory.join("context-query-7.pb"), &bytes).expect("original source");
        assert_eq!(
            delivered_context(&directory, 7).expect("original without override"),
            prepared
        );
        let path = directory.join("context-expired-7.pb");
        for case in 0..4 {
            let rejected = AgentContextQueryRejected::new(
                response.request().clone(),
                response.archive().recorded_packet().assembled_at(),
                if case == 1 {
                    AgentContextRejectionCode::Capacity
                } else {
                    AgentContextRejectionCode::Expired
                },
                Some(response.ordinal() + u16::from(case == 2)),
                Some(std::time::Duration::from_millis(150)),
            )
            .expect("valid standalone receipt");
            let expired =
                ContextQueryArchive::new(ContextQueryOutcome::Rejected(Box::new(rejected)));
            let data = if case == 3 {
                b"damaged delivery".to_vec()
            } else {
                expired.encode().expect("canonical receipt")
            };
            std::fs::write(&path, data).expect("actual delivery source");
            let actual = delivered_context(&directory, 7);
            if case == 0 {
                assert_eq!(actual.expect("bound expiry"), expired);
            } else {
                assert!(actual.is_err(), "refuse actual source {case}");
            }
            assert_eq!(
                std::fs::read(directory.join("context-query-7.pb")).expect("prepared retained"),
                bytes
            );
        }
        std::fs::remove_dir_all(directory).expect("owned test sources");
    }
    fn at(n: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::monotonic(7).expect("original clock"), n)
    }
    fn prepared_query() -> MemoryQueryArchive {
        let scope = MemoryScope::new(PrincipalId::from_u128(3), RobotId::new(77).expect("robot"))
            .expect("scope");
        let declaration = TaskDeclaration::new(
            TaskIdentity::new(
                TaskId::from_u128(1),
                SessionId::from_u128(2),
                scope.principal(),
                at(0),
                at(1_000_000_000),
            )
            .expect("identity"),
            VisitAndReturnGoal::new(&[WorldEntityId::from_u128(4)], WorldEntityId::from_u128(6))
                .expect("goal"),
            TaskLimits::new(2, 0, 1, 128).expect("limits"),
        )
        .expect("declaration");
        let request = AgentMemoryQueryRequest::new(
            CorrelationId::new(2).expect("cause"),
            declaration,
            at(0),
            "World",
        )
        .expect("request");
        let response = AgentMemoryQueryResponse::new(
            request,
            scope,
            AgentMemoryReadCompletion {
                ordinal: 1,
                query_ordinal: 1,
                completed_at: at(20_000_000),
                wall_elapsed: std::time::Duration::from_millis(20),
                conditions: None,
                retention_now: None,
                health: AgentMemoryReadHealth::StorageUnavailable,
                hits: None,
                omitted: 0,
                exclusions: MemoryExclusions::default(),
            },
        )
        .expect("original prepared response");
        MemoryQueryArchive::new(MemoryQueryOutcome::Response(Box::new(response)))
    }
    fn large_prepared_query() -> MemoryQueryArchive {
        let small = prepared_query();
        let MemoryQueryOutcome::Response(original) = small.outcome() else {
            panic!("prepared response")
        };
        let scope = original.scope();
        let retention = MemoryRetention::new(
            Timestamp::from_nanos(ClockDomain::realtime(1).expect("retention clock"), 1),
            Timestamp::from_nanos(
                ClockDomain::realtime(1).expect("retention clock"),
                1_000_000_000,
            ),
        )
        .expect("finite retention");
        let records: Vec<_> = (1_u128..=4)
            .map(|n| {
                let source = MemorySourceReference::new(
                    scope,
                    original.request().declaration().identity(),
                    MemorySourceKind::Task,
                    [u8::try_from(n).expect("four sources"); 32],
                    StateVersion::new(1),
                    at(1),
                )
                .expect("source assertion only");
                MemoryRecord::new(
                    MemoryId::new(n).expect("record"),
                    MemoryRevision::FIRST,
                    scope,
                    MemoryKind::Knowledge,
                    at(1),
                    retention,
                    MemoryEvidence::RecordedFact,
                    None,
                    &("World ".to_owned() + &"x".repeat(1500)),
                    &[],
                    &[source],
                )
                .expect("bounded historical metadata")
            })
            .collect();
        let response = AgentMemoryQueryResponse::new(
            original.request().clone(),
            scope,
            AgentMemoryReadCompletion {
                ordinal: 1,
                query_ordinal: 1,
                completed_at: original.completed_at(),
                wall_elapsed: original.wall_elapsed(),
                conditions: None,
                retention_now: Some(retention.anchor()),
                health: AgentMemoryReadHealth::Available,
                hits: Some(
                    MemorySnapshot::new(scope, MemoryRevision::FIRST, &records, &[])
                        .expect("bounded snapshot"),
                ),
                omitted: 0,
                exclusions: MemoryExclusions::default(),
            },
        )
        .expect("valid prepared shape, not source authentication");
        MemoryQueryArchive::new(MemoryQueryOutcome::Response(Box::new(response)))
    }
    #[test]
    fn capacity_delivery_replay_requires_large_original_bytes_exact_cause_charge_and_single_refusal()
     {
        let prepared = large_prepared_query();
        assert!(prepared.encode().expect("whole prepared record").len() > 7500);
        let reject = |code, charge, time, elapsed| {
            MemoryQueryArchive::new(MemoryQueryOutcome::Rejected(Box::new(
                AgentMemoryQueryRejected::new(
                    prepared.outcome().request().clone(),
                    time,
                    code,
                    charge,
                )
                .expect("valid refusal shape")
                .with_wall_elapsed(elapsed)
                .expect("original charged wait"),
            )))
        };
        let refused = reject(
            AgentMemoryRejectionCode::Capacity,
            Some((1, 1)),
            at(25_000_000),
            std::time::Duration::from_millis(25),
        );
        assert!(validate_capacity(&prepared, &refused).is_ok());
        assert!(validate_capacity(&prepared_query(), &refused).is_err());
        let foreign = AgentMemoryQueryRequest::new(
            CorrelationId::new(99).expect("different cause"),
            prepared.outcome().request().declaration().clone(),
            at(0),
            "World",
        )
        .expect("different original query");
        let foreign = MemoryQueryArchive::new(MemoryQueryOutcome::Rejected(Box::new(
            AgentMemoryQueryRejected::new(
                foreign,
                at(25_000_000),
                AgentMemoryRejectionCode::Capacity,
                Some((1, 1)),
            )
            .expect("valid refusal shape")
            .with_wall_elapsed(std::time::Duration::from_millis(25))
            .expect("charged wait"),
        )));
        assert!(validate_capacity(&prepared, &foreign).is_err());
        for changed in [
            reject(
                AgentMemoryRejectionCode::Expired,
                Some((1, 1)),
                at(25_000_000),
                std::time::Duration::from_millis(25),
            ),
            reject(
                AgentMemoryRejectionCode::Capacity,
                Some((2, 2)),
                at(25_000_000),
                std::time::Duration::from_millis(25),
            ),
            reject(
                AgentMemoryRejectionCode::Capacity,
                Some((1, 1)),
                at(19_000_000),
                std::time::Duration::from_millis(25),
            ),
            reject(
                AgentMemoryRejectionCode::Capacity,
                Some((1, 1)),
                at(25_000_000),
                std::time::Duration::from_millis(19),
            ),
            prepared.clone(),
        ] {
            assert!(validate_capacity(&prepared, &changed).is_err());
        }
        let expired = reject(
            AgentMemoryRejectionCode::Expired,
            Some((1, 1)),
            at(110_000_000),
            std::time::Duration::from_millis(110),
        );
        check_capacity_files(&prepared, &refused, &expired);
        println!(
            "memory_capacity_replay original_large_bytes_required=true exact_cause_charge_time=true capacity_cold_reopened=true corrupt_refusal_rejected=true double_refusal_rejected=true legacy_no_refusal_retained=true provider=none"
        );
    }
    fn check_capacity_files(
        prepared: &MemoryQueryArchive,
        refused: &MemoryQueryArchive,
        expired: &MemoryQueryArchive,
    ) {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "kinetra-memory-capacity-replay-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir(&directory).expect("own fixture");
        assert_eq!(
            delivered_query(&directory, 1, prepared.clone()).expect("legacy prepared result"),
            *prepared
        );
        let path = directory.join("memory-capacity-1.pb");
        std::fs::write(&path, refused.encode().expect("whole refusal"))
            .expect("original refusal file");
        assert_eq!(
            delivered_query(&directory, 1, prepared.clone()).expect("strict cold refusal"),
            *refused
        );
        std::fs::write(
            directory.join("memory-expired-1.pb"),
            expired.encode().expect("valid original expiry"),
        )
        .expect("ambiguous second refusal");
        assert!(delivered_query(&directory, 1, prepared.clone()).is_err());
        std::fs::remove_file(directory.join("memory-expired-1.pb"))
            .expect("restore unique original refusal");
        std::fs::write(&path, b"corrupt original capacity record").expect("actual corruption");
        assert!(delivered_query(&directory, 1, prepared.clone()).is_err());
        std::fs::remove_dir_all(directory).expect("own fixture cleanup");
    }
    #[test]
    fn delivery_expiry_replay_requires_exact_request_charge_causal_time_and_original_limit() {
        let prepared = prepared_query();
        let reject = |code, charge, at, elapsed| {
            MemoryQueryArchive::new(MemoryQueryOutcome::Rejected(Box::new(
                AgentMemoryQueryRejected::new(
                    prepared.outcome().request().clone(),
                    at,
                    code,
                    charge,
                )
                .expect("valid refused shape")
                .with_wall_elapsed(elapsed)
                .expect("charged wait"),
            )))
        };
        let expired = reject(
            AgentMemoryRejectionCode::Expired,
            Some((1, 1)),
            at(110_000_000),
            std::time::Duration::from_millis(110),
        );
        assert!(validate_expiry(&prepared, &expired).is_ok());
        for changed in [
            reject(
                AgentMemoryRejectionCode::Invalid,
                Some((1, 1)),
                at(110_000_000),
                std::time::Duration::from_millis(110),
            ),
            reject(
                AgentMemoryRejectionCode::Expired,
                Some((2, 2)),
                at(110_000_000),
                std::time::Duration::from_millis(110),
            ),
            reject(
                AgentMemoryRejectionCode::Expired,
                Some((1, 1)),
                at(19_000_000),
                std::time::Duration::from_millis(110),
            ),
            reject(
                AgentMemoryRejectionCode::Expired,
                Some((1, 1)),
                at(110_000_000),
                std::time::Duration::from_millis(99),
            ),
            prepared.clone(),
        ] {
            assert!(validate_expiry(&prepared, &changed).is_err());
        }
        assert!(validate_expiry(&expired, &expired).is_err());
        let request = prepared.outcome().request();
        let foreign = AgentMemoryQueryRequest::new(
            CorrelationId::new(3).expect("other cause"),
            request.declaration().clone(),
            at(0),
            "World",
        )
        .expect("different query");
        let foreign = MemoryQueryArchive::new(MemoryQueryOutcome::Rejected(Box::new(
            AgentMemoryQueryRejected::new(
                foreign,
                at(110_000_000),
                AgentMemoryRejectionCode::Expired,
                Some((1, 1)),
            )
            .expect("refusal")
            .with_wall_elapsed(std::time::Duration::from_millis(110))
            .expect("wait"),
        )));
        assert!(validate_expiry(&prepared, &foreign).is_err());
        check_expiry_files(&prepared, &expired, &foreign);
        println!(
            "memory_delivery_expiry_replay original_request_exact=true charge_exact=true causal_time_checked=true original_deadline_checked=true fabricated_success_refused=true provider=none"
        );
    }
    fn check_expiry_files(
        prepared: &MemoryQueryArchive,
        expired: &MemoryQueryArchive,
        foreign: &MemoryQueryArchive,
    ) {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "kinetra-memory-expiry-replay-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir(&directory).expect("isolated replay fixture");
        assert_eq!(
            delivered_query(&directory, 1, prepared.clone()).expect("legacy original file"),
            *prepared
        );
        let path = directory.join("memory-expired-1.pb");
        std::fs::write(&path, expired.encode().expect("complete original refusal"))
            .expect("save original refusal");
        assert_eq!(
            delivered_query(&directory, 1, prepared.clone()).expect("independent reopened refusal"),
            *expired
        );
        std::fs::write(&path, foreign.encode().expect("different causal refusal"))
            .expect("changed refusal");
        assert!(delivered_query(&directory, 1, prepared.clone()).is_err());
        std::fs::write(&path, b"corrupt refusal").expect("actual corruption");
        assert!(delivered_query(&directory, 1, prepared.clone()).is_err());
        std::fs::remove_dir_all(directory).expect("own fixture");
    }
    #[test]
    fn independent_memory_replay_scope_is_explicit_canonical_and_not_repeatable() {
        let mut args = Vec::new();
        assert!(Options::take(&mut args).expect("disabled").is_none());
        for value in [
            "0",
            "00000000000000000000000000000000",
            "0000000000000000000000000000004D",
            "bad",
        ] {
            let mut args = vec!["--memory-robot".into(), value.into()];
            assert!(Options::take(&mut args).is_err());
        }
        let mut args = vec![
            "--memory-robot".into(),
            format!("{:032x}", 77).into(),
            "--memory-robot".into(),
            format!("{:032x}", 78).into(),
        ];
        assert!(Options::take(&mut args).is_err());
        let mut args = vec![
            "--memory-robot".into(),
            format!("{:032x}", 77).into(),
            "original-tail".into(),
        ];
        assert_eq!(
            Options::take(&mut args)
                .expect("scope")
                .expect("explicit")
                .robot
                .get(),
            77
        );
        assert_eq!(args, vec![OsString::from("original-tail")]);
    }
}
