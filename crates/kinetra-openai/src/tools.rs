use crate::OpenAiError;
use kinetra_core::{
    CorrelationId, SkillId, SkillRevision, StateVersion, WorldEntityId, WorldSceneRevision,
};
use serde::Deserialize;
use serde_json::{Value, json};

/// One supported application tool. None grants execution authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    /// Discover the current session's authorized skills.
    DiscoverCapabilities,
    /// Query relevant public state.
    ReadState,
    /// Query scoped historical memory; never a current observation or permission.
    ReadMemory,
    /// Read bounded original context; does not renew observations or grant permission.
    ReadContext,
    /// Submit a typed skill proposal to the trusted Agent path.
    InvokeSkill,
    /// Read original task progress and receipts.
    ReadProgress,
    /// Request local task cancellation.
    CancelTask,
    /// Search bounded public text references through the trusted read-only adapter.
    SearchReferences,
    /// Propose finite relative dance targets with an original reference digest.
    SubmitDanceCandidate,
    /// Request isolated simulation of the exact candidate revision.
    TrialDanceCandidate,
    /// Request trusted execution after this revision passed an isolated trial.
    ExecuteDanceCandidate,
}
impl ToolKind {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::DiscoverCapabilities => "discover_capabilities",
            Self::ReadState => "read_state",
            Self::ReadMemory => "read_memory",
            Self::ReadContext => "read_context",
            Self::InvokeSkill => "invoke_skill",
            Self::ReadProgress => "read_progress",
            Self::CancelTask => "cancel_task",
            Self::SearchReferences => "search_references",
            Self::SubmitDanceCandidate => "submit_dance_candidate",
            Self::TrialDanceCandidate => "trial_dance_candidate",
            Self::ExecuteDanceCandidate => "execute_dance_candidate",
        }
    }
    fn schema(self) -> Value {
        let properties = match self {
            Self::ReadMemory => json!({"query":{"type":"string","maxLength":256}}),
            Self::SearchReferences => {
                json!({"query":{"type":"string","minLength":1,"maxLength":256}})
            }
            Self::SubmitDanceCandidate => {
                json!({"reference_id":{"type":"string","minLength":64,"maxLength":64},
                "cues":{"type":"array","minItems":2,"maxItems":6,"items":{"type":"object",
                "properties":{"x_mm":{"type":"integer","minimum":-500,"maximum":500},
                    "y_mm":{"type":"integer","minimum":-500,"maximum":500},
                    "heading_milliradians":{"type":"integer","minimum":-500,"maximum":500},
                    "arrive_ms":{"type":"integer","minimum":1,"maximum":60000},
                    "hold_ms":{"type":"integer","minimum":0,"maximum":10000}},
                "required":["x_mm","y_mm","heading_milliradians","arrive_ms","hold_ms"],"additionalProperties":false}}})
            }
            Self::TrialDanceCandidate | Self::ExecuteDanceCandidate => {
                json!({"candidate_revision":{"type":"integer","minimum":1}})
            }
            Self::ReadState => {
                json!({"query":{"type":"string","enum":["world_scene","robot_kinematics"]}})
            }
            Self::InvokeSkill => json!({
                "context_id":{"type":"string"}, "skill_id":{"type":"string"},
                "entity_id":{"type":"string"},"skill_revision":{"type":"integer","minimum":1},
                "scene_revision":{"type":"integer","minimum":0},"state_version":{"type":"integer","minimum":1}
            }),
            _ => json!({}),
        };
        let required: Vec<_> = properties
            .as_object()
            .into_iter()
            .flat_map(|p| p.keys())
            .collect();
        json!({"type":"function","name":self.name(),"strict":true,
            "parameters":{"type":"object","properties":properties,"required":required,"additionalProperties":false}})
    }
}

/// Fixed-capacity allowlist selected by the trusted integration, not the model.
#[derive(Debug, Clone)]
pub struct AllowedTools(Box<[ToolKind]>);
impl AllowedTools {
    pub(crate) fn kind(&self, name: &str) -> Option<ToolKind> {
        self.0.iter().copied().find(|tool| tool.name() == name)
    }
    pub(crate) fn contains(&self, tool: ToolKind) -> bool {
        self.0.contains(&tool)
    }
    /// Creates a nonempty allowlist without duplicate names.
    ///
    /// # Errors
    /// Rejects empty, duplicate or oversized lists. Domain authorization is separate.
    pub fn new(tools: &[ToolKind]) -> Result<Self, OpenAiError> {
        if tools.is_empty()
            || tools.len() > 9
            || tools
                .iter()
                .enumerate()
                .any(|(i, t)| tools[..i].contains(t))
        {
            return Err(OpenAiError::InvalidTool);
        }
        Ok(Self(tools.into()))
    }
    pub(crate) fn schemas(&self) -> Vec<Value> {
        self.0.iter().map(|tool| tool.schema()).collect()
    }
    pub(crate) fn parse(
        &self,
        name: &str,
        arguments: &str,
        call_id: &str,
    ) -> Result<ToolCall, OpenAiError> {
        if arguments.len() > 8_192 || call_id.is_empty() || call_id.len() > 256 {
            return Err(OpenAiError::InvalidTool);
        }
        let kind = self
            .0
            .iter()
            .find(|tool| tool.name() == name)
            .copied()
            .ok_or(OpenAiError::InvalidTool)?;
        let arguments = match kind {
            ToolKind::ReadMemory => {
                let value: SearchArguments =
                    serde_json::from_str(arguments).map_err(|_| OpenAiError::InvalidTool)?;
                ToolArguments::ReadMemory(
                    kinetra_core::MemorySearchTerms::new(&value.query)
                        .map_err(|_| OpenAiError::InvalidTool)?,
                )
            }
            ToolKind::SearchReferences => {
                let value: SearchArguments =
                    serde_json::from_str(arguments).map_err(|_| OpenAiError::InvalidTool)?;
                if value.query.is_empty()
                    || value.query.len() > 256
                    || value.query.chars().any(char::is_control)
                {
                    return Err(OpenAiError::InvalidTool);
                }
                ToolArguments::SearchReferences { query: value.query }
            }
            ToolKind::SubmitDanceCandidate => {
                let proposal: kinetra_protocol::DanceCandidateInput =
                    serde_json::from_str(arguments).map_err(|_| OpenAiError::InvalidTool)?;
                proposal.validate().map_err(|_| OpenAiError::InvalidTool)?;
                ToolArguments::SubmitDanceCandidate(proposal)
            }
            ToolKind::TrialDanceCandidate | ToolKind::ExecuteDanceCandidate => {
                let value: CandidateRevisionArguments =
                    serde_json::from_str(arguments).map_err(|_| OpenAiError::InvalidTool)?;
                let revision = SkillRevision::new(value.candidate_revision)
                    .map_err(|_| OpenAiError::InvalidTool)?;
                if kind == ToolKind::TrialDanceCandidate {
                    ToolArguments::TrialDanceCandidate(revision)
                } else {
                    ToolArguments::ExecuteDanceCandidate(revision)
                }
            }
            ToolKind::ReadState => {
                let value: ReadArguments =
                    serde_json::from_str(arguments).map_err(|_| OpenAiError::InvalidTool)?;
                ToolArguments::ReadState(value.query)
            }
            ToolKind::InvokeSkill => {
                let value: InvocationArguments =
                    serde_json::from_str(arguments).map_err(|_| OpenAiError::InvalidTool)?;
                if value.skill_revision == 0 || value.state_version == 0 {
                    return Err(OpenAiError::InvalidTool);
                }
                ToolArguments::InvokeSkill {
                    context_id: CorrelationId::new(parse_identity(&value.context_id)?)
                        .ok_or(OpenAiError::InvalidTool)?,
                    skill_id: SkillId::from_u128(parse_identity(&value.skill_id)?),
                    entity_id: WorldEntityId::from_u128(parse_identity(&value.entity_id)?),
                    skill_revision: SkillRevision::new(value.skill_revision)
                        .map_err(|_| OpenAiError::InvalidTool)?,
                    scene_revision: WorldSceneRevision::new(value.scene_revision),
                    state_version: StateVersion::new(value.state_version),
                }
            }
            _ => {
                let value: serde_json::Map<String, serde_json::Value> =
                    serde_json::from_str(arguments).map_err(|_| OpenAiError::InvalidTool)?;
                if !value.is_empty() {
                    return Err(OpenAiError::InvalidTool);
                }
                ToolArguments::Query(kind)
            }
        };
        Ok(ToolCall {
            call_id: call_id.into(),
            arguments,
        })
    }
}
fn parse_identity(value: &str) -> Result<u128, OpenAiError> {
    if value.len() != 32
        || !value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return Err(OpenAiError::InvalidTool);
    }
    let id = u128::from_str_radix(value, 16).map_err(|_| OpenAiError::InvalidTool)?;
    if id == 0 {
        return Err(OpenAiError::InvalidTool);
    }
    Ok(id)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchArguments {
    query: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CandidateRevisionArguments {
    candidate_revision: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadArguments {
    query: StateQuery,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InvocationArguments {
    context_id: String,
    skill_id: String,
    entity_id: String,
    skill_revision: u64,
    scene_revision: u64,
    state_version: u64,
}

/// Supported bounded state families exposed through the public Agent SDK.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StateQuery {
    /// Relevant World entities with original provenance.
    WorldScene,
    /// Actual robot pose and velocity projections.
    RobotKinematics,
}
/// Validated model arguments, still requiring trusted context and authorization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolArguments {
    /// Validated finite literal history keywords, with no path/scope/authority arguments.
    ReadMemory(kinetra_core::MemorySearchTerms),
    /// Bounded public text query; no arbitrary URL or credentials.
    SearchReferences {
        /// Original model query.
        query: String,
    },
    /// New finite body-relative proposal, still needing trusted validation.
    SubmitDanceCandidate(kinetra_protocol::DanceCandidateInput),
    /// Original revision proposed for isolated simulation.
    TrialDanceCandidate(SkillRevision),
    /// Original revision proposed for formal trusted admission.
    ExecuteDanceCandidate(SkillRevision),
    /// A known tool's invalid schema, with no executable arguments or authority.
    RejectedProposal,
    /// An argument-free discovery, progress or cancellation query.
    Query(ToolKind),
    /// A specific public state family.
    ReadState(StateQuery),
    /// An entity-only proposal. Coordinates, permission and deadlines are excluded.
    InvokeSkill {
        /// Original context identifier, not proof of current freshness.
        context_id: CorrelationId,
        /// Discovered skill identity.
        skill_id: SkillId,
        /// Observed entity identity.
        entity_id: WorldEntityId,
        /// Discovered skill revision.
        skill_revision: SkillRevision,
        /// Original scene revision.
        scene_revision: WorldSceneRevision,
        /// Original state version.
        state_version: StateVersion,
    },
}
/// One original provider call. It cannot directly execute any action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    call_id: String,
    arguments: ToolArguments,
}
impl ToolCall {
    pub(crate) fn rejected(call_id: &str) -> Self {
        Self {
            call_id: call_id.into(),
            arguments: ToolArguments::RejectedProposal,
        }
    }
    /// Returns the opaque original provider identity for result matching.
    #[must_use]
    pub fn call_id(&self) -> &str {
        &self.call_id
    }
    /// Returns validated typed arguments without issuing a local request.
    #[must_use]
    pub const fn arguments(&self) -> &ToolArguments {
        &self.arguments
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn context_tool_is_explicit_read_only_empty_and_denies_model_selected_sources() {
        let tools = AllowedTools::new(&[ToolKind::ReadContext]).expect("explicit read tool");
        let call = tools
            .parse("read_context", "{}", "read-context")
            .expect("empty exact arguments");
        assert!(matches!(
            call.arguments(),
            ToolArguments::Query(ToolKind::ReadContext)
        ));
        for invalid in [
            "{\"query\":\"world_scene\"}",
            "{\"path\":\"/tmp\"}",
            "{\"robot\":77}",
            "{\"execution_authority\":true}",
            "null",
            "[]",
        ] {
            assert!(
                tools
                    .parse("read_context", invalid, "read-context")
                    .is_err()
            );
        }
        assert!(
            AllowedTools::new(&[ToolKind::ReadState])
                .expect("legacy tools")
                .parse("read_context", "{}", "read-context")
                .is_err()
        );
        assert_eq!(
            tools.schemas()[0]["parameters"]["additionalProperties"],
            false
        );
    }
    #[test]
    fn memory_tool_preserves_exact_terms_and_refuses_scope_authority_and_control_bytes() {
        let tools = AllowedTools::new(&[ToolKind::ReadMemory]).expect("read-only tool");
        for terms in ["", "历史  轨迹", "x"] {
            let call = tools
                .parse(
                    "read_memory",
                    &json!({"query":terms}).to_string(),
                    "memory-call",
                )
                .expect("terms");
            assert!(
                matches!(call.arguments(), ToolArguments::ReadMemory(value) if value.as_str() == terms)
            );
        }
        for input in [
            json!({"query":"x","directory":"/tmp"}),
            json!({"query":"x","robot":1}),
            json!({"query":"x","permit":true}),
            json!({"query":"x\nstop"}),
            json!({"query":"x".repeat(257)}),
            json!({"query":"中".repeat(86)}),
        ] {
            assert!(
                tools
                    .parse("read_memory", &input.to_string(), "memory-call")
                    .is_err()
            );
        }
        assert!(
            tools
                .parse("read_memory", r#"{"query":"a","query":"b"}"#, "memory-call")
                .is_err()
        );
        assert!(
            AllowedTools::new(&[ToolKind::ReadState])
                .expect("disabled")
                .parse("read_memory", r#"{"query":""}"#, "memory-call")
                .is_err()
        );
    }
    #[test]
    fn tools_reject_unapproved_duplicate_and_coordinate_arguments() {
        let tools = AllowedTools::new(&[ToolKind::ReadState]).expect("allowlist");
        assert!(tools.parse("invoke_skill", "{}", "call_1").is_err());
        assert!(
            tools
                .parse("read_state", r#"{"query":"world_scene","x":1}"#, "call_1")
                .is_err()
        );
        assert!(
            tools
                .parse(
                    "read_state",
                    r#"{"query":"world_scene","query":"robot_kinematics"}"#,
                    "call_1"
                )
                .is_err()
        );
        assert!(AllowedTools::new(&[ToolKind::ReadState, ToolKind::ReadState]).is_err());
        assert_eq!(
            tools
                .parse("read_state", r#"{"query":"world_scene"}"#, "call_1")
                .expect("valid")
                .arguments(),
            &ToolArguments::ReadState(StateQuery::WorldScene)
        );
    }
    #[test]
    fn skill_arguments_reject_zero_noncanonical_and_unknown_fields() {
        let tools = AllowedTools::new(&[ToolKind::InvokeSkill]).expect("allowlist");
        let valid = json!({"context_id":format!("{:032x}",1),"skill_id":format!("{:032x}",2),"entity_id":format!("{:032x}",3),"skill_revision":1,"scene_revision":0,"state_version":1});
        assert!(
            tools
                .parse("invoke_skill", &valid.to_string(), "call_2")
                .is_ok()
        );
        for (field, value) in [
            ("entity_id", json!(format!("{:032x}", 0))),
            ("skill_revision", json!(0)),
            ("context_id", json!("3")),
            ("x", json!(1)),
        ] {
            let mut invalid = valid.clone();
            invalid[field] = value;
            assert!(
                tools
                    .parse("invoke_skill", &invalid.to_string(), "call_2")
                    .is_err()
            );
        }
    }
    #[test]
    fn dance_tools_preserve_call_identity_and_never_accept_authority() {
        let tools = AllowedTools::new(&[ToolKind::TrialDanceCandidate, ToolKind::SearchReferences])
            .expect("scope");
        let call = tools
            .parse(
                "trial_dance_candidate",
                r#"{"candidate_revision":2}"#,
                "original-call",
            )
            .expect("typed revision");
        assert_eq!(call.call_id(), "original-call");
        assert_eq!(
            call.arguments(),
            &ToolArguments::TrialDanceCandidate(SkillRevision::new(2).expect("revision"))
        );
        for text in [
            r#"{"candidate_revision":0}"#,
            r#"{"candidate_revision":2,"permit":true}"#,
            r#"{"candidate_revision":2,"candidate_revision":3}"#,
        ] {
            assert!(
                tools
                    .parse("trial_dance_candidate", text, "original-call")
                    .is_err()
            );
        }
        assert!(
            tools
                .parse(
                    "execute_dance_candidate",
                    r#"{"candidate_revision":2}"#,
                    "original-call"
                )
                .is_err()
        );
        assert!(
            tools
                .parse(
                    "search_references",
                    r#"{"query":"dance","url":"https://private.invalid"}"#,
                    "original-call"
                )
                .is_err()
        );
        let old = AllowedTools::new(&[ToolKind::ReadState]).expect("old task");
        assert!(
            old.parse(
                "trial_dance_candidate",
                r#"{"candidate_revision":2}"#,
                "original-call"
            )
            .is_err()
        );
    }
}
