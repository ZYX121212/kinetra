//! Explicit operator-selected historical query order; no execution, IO or state restoration.
use super::super::Result;
use kinetra_openai::{BrainConversation, ToolArguments, ToolKind};
use std::ffi::OsString;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::brain_sim) enum ReadPolicy {
    #[default]
    Optional,
    ExportOnly,
    BeforeState,
}
impl ReadPolicy {
    pub(in crate::brain_sim) fn take(args: &mut Vec<OsString>) -> Result<Self> {
        let flags: Vec<_> = args
            .iter()
            .enumerate()
            .filter_map(|(i, arg)| {
                if arg == "--memory-export-only" {
                    Some((i, Self::ExportOnly))
                } else if arg == "--memory-before-state" {
                    Some((i, Self::BeforeState))
                } else {
                    None
                }
            })
            .collect();
        match flags.as_slice() {
            [] => Ok(Self::Optional),
            [(index, policy)] => {
                let policy = *policy;
                args.remove(*index);
                Ok(policy)
            }
            _ => Err("duplicate or conflicting historical read policy".into()),
        }
    }
    pub(in crate::brain_sim) const fn reads_enabled(self) -> bool {
        !matches!(self, Self::ExportOnly)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadStage {
    Memory,
    Context,
    Navigation,
}
pub(in crate::brain_sim) struct ReadGate {
    policy: ReadPolicy,
    stage: ReadStage,
}
impl ReadGate {
    pub(in crate::brain_sim) const fn new(policy: ReadPolicy) -> Self {
        Self {
            policy,
            stage: if matches!(policy, ReadPolicy::BeforeState) {
                ReadStage::Memory
            } else {
                ReadStage::Navigation
            },
        }
    }
    pub(in crate::brain_sim) fn offer(
        &self,
        conversation: &mut BrainConversation,
        state: bool,
        configured: bool,
    ) -> Result<()> {
        match self.stage {
            ReadStage::Memory => {
                conversation.offer_tools(&[ToolKind::ReadMemory])?;
                Ok(())
            }
            ReadStage::Context => {
                conversation.offer_tools(&[ToolKind::ReadContext])?;
                Ok(())
            }
            ReadStage::Navigation => super::super::offer_navigation_tools(
                conversation,
                state,
                configured && self.policy == ReadPolicy::Optional,
            ),
        }
    }
    // Only called after the original model tool result has actually been committed.
    pub(in crate::brain_sim) fn committed(
        &mut self,
        arguments: &ToolArguments,
        result: &str,
    ) -> Result<()> {
        let parsed: serde_json::Value = serde_json::from_str(result)?;
        match (self.stage, arguments) {
            (ReadStage::Memory, ToolArguments::ReadMemory(_))
                if matches!(
                    parsed["memory_query"]["health"].as_str(),
                    Some("Available" | "Degraded")
                ) && !parsed["memory_query"]["snapshot"].is_null() =>
            {
                self.stage = ReadStage::Context;
            }
            (ReadStage::Context, ToolArguments::Query(ToolKind::ReadContext))
                if parsed["context_query"]["health"] == "Recorded"
                    && !parsed["context_query"]["packet"].is_null() =>
            {
                self.stage = ReadStage::Navigation;
            }
            _ => {}
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_core::MemorySearchTerms;
    use kinetra_openai::{AllowedTools, BrainConfig, BrainProvider};
    fn narrow(kind: ToolKind) -> BrainConversation {
        BrainConversation::new(
            BrainConfig::new(BrainProvider::DeepSeek, "fixture-model").expect("config"),
            "controlled policy fixture, no provider call",
            AllowedTools::new(&[kind]).expect("original narrow allowlist"),
            std::time::Instant::now() + std::time::Duration::from_secs(30),
        )
        .expect("original conversation")
    }
    #[test]
    fn ordered_history_offers_one_tool_and_advances_only_on_committed_available_results() {
        let mut gate = ReadGate::new(ReadPolicy::BeforeState);
        gate.offer(&mut narrow(ToolKind::ReadMemory), false, true)
            .expect("only memory initially");
        let args = ToolArguments::ReadMemory(MemorySearchTerms::new("World").expect("terms"));
        for result in [
            r#"{"memory_query":{"health":"Rejected","snapshot":null}}"#,
            r#"{"memory_query":{"health":"Unavailable","snapshot":null}}"#,
            r#"{"memory_query":{"health":"Available","snapshot":null}}"#,
        ] {
            gate.committed(&args, result)
                .expect("explicit refusal feedback retained");
            assert_eq!(gate.stage, ReadStage::Memory);
        }
        gate.committed(
            &args,
            r#"{"memory_query":{"health":"Available","snapshot":{}}}"#,
        )
        .expect("original available response committed");
        assert_eq!(gate.stage, ReadStage::Context);
        gate.offer(&mut narrow(ToolKind::ReadContext), false, true)
            .expect("only context after memory");
        gate.committed(
            &ToolArguments::Query(ToolKind::ReadContext),
            r#"{"context_query":{"health":"Rejected","packet":null}}"#,
        )
        .expect("explicit context refusal");
        assert_eq!(gate.stage, ReadStage::Context);
        gate.committed(
            &ToolArguments::Query(ToolKind::ReadContext),
            r#"{"context_query":{"health":"Recorded","packet":{}}}"#,
        )
        .expect("original complete packet committed");
        assert_eq!(gate.stage, ReadStage::Navigation);
        gate.offer(&mut narrow(ToolKind::ReadState), false, true)
            .expect("fresh state is the only next tool");
        gate.offer(&mut narrow(ToolKind::InvokeSkill), true, true)
            .expect("single proposal after fresh state");
        println!(
            "model_history_policy ordered_memory_context_state=true one_offered_tool=true refused_history_not_advanced=true original_allowlist_retained=true execution_authority=false provider=none"
        );
    }
    #[test]
    fn export_only_does_not_offer_historical_queries_and_optional_access_stays_explicit() {
        let gate = ReadGate::new(ReadPolicy::ExportOnly);
        assert!(!ReadPolicy::ExportOnly.reads_enabled());
        gate.offer(&mut narrow(ToolKind::ReadState), false, true)
            .expect("source exports without memory queries");
        gate.offer(&mut narrow(ToolKind::InvokeSkill), true, true)
            .expect("fresh source proposal");
        assert!(
            ReadGate::new(ReadPolicy::Optional)
                .offer(&mut narrow(ToolKind::ReadState), false, true)
                .is_err(),
            "optional profile actually offers additional history tools"
        );
        assert!(ReadPolicy::Optional.reads_enabled());
        assert!(ReadPolicy::BeforeState.reads_enabled());
    }
    #[test]
    fn historical_policy_parser_refuses_duplicates_and_incompatible_flags() {
        for flag in ["--memory-export-only", "--memory-before-state"] {
            let mut args = vec!["worker".into(), flag.into(), "model".into()];
            assert_ne!(
                ReadPolicy::take(&mut args).expect("one explicit policy"),
                ReadPolicy::Optional
            );
            assert_eq!(
                args,
                vec![OsString::from("worker"), OsString::from("model")]
            );
            assert!(ReadPolicy::take(&mut vec![flag.into(), flag.into()]).is_err());
        }
        assert!(
            ReadPolicy::take(&mut vec![
                "--memory-export-only".into(),
                "--memory-before-state".into()
            ])
            .is_err()
        );
        assert_eq!(
            ReadPolicy::take(&mut vec![]).expect("legacy optional default"),
            ReadPolicy::Optional
        );
        assert!(super::super::Config::take(&mut vec!["--memory-export-only".into()]).is_err());
        assert!(super::super::Config::take(&mut vec!["--memory-before-state".into()]).is_err());
    }
}
