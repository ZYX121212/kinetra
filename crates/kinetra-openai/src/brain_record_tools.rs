//! Pure reconstruction of original model tool surfaces, never task authority.
use crate::{AllowedTools, BrainRecord, BrainRecordError, OpenAiError, ToolKind};
use runifold::model::{ModelRequest, ToolCall};
const KINDS: [ToolKind; 11] = [
    ToolKind::DiscoverCapabilities,
    ToolKind::ReadState,
    ToolKind::ReadMemory,
    ToolKind::ReadContext,
    ToolKind::InvokeSkill,
    ToolKind::ReadProgress,
    ToolKind::CancelTask,
    ToolKind::SearchReferences,
    ToolKind::SubmitDanceCandidate,
    ToolKind::TrialDanceCandidate,
    ToolKind::ExecuteDanceCandidate,
];
pub(super) fn original(record: &BrainRecord) -> Result<Option<AllowedTools>, BrainRecordError> {
    let Some(value) = record.payload().get("original_tools") else {
        return Ok(None);
    };
    let values = value
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= 9)
        .ok_or(BrainRecordError::Binding)?;
    let kinds = values
        .iter()
        .map(|v| kind(v["name"].as_str().ok_or(BrainRecordError::Binding)?))
        .collect::<Result<Vec<_>, _>>()?;
    let tools = AllowedTools::new(&kinds).map_err(BrainRecordError::ModelBoundary)?;
    if tools.schemas() != *values {
        return Err(BrainRecordError::Binding);
    }
    Ok(Some(tools))
}
pub(super) fn offered(
    record: &BrainRecord,
    request: &ModelRequest,
) -> Result<AllowedTools, BrainRecordError> {
    if request.tools.is_empty() || request.tools.len() > 9 {
        return Err(BrainRecordError::Capacity);
    }
    let kinds = request
        .tools
        .iter()
        .map(|tool| kind(&tool.name))
        .collect::<Result<Vec<_>, _>>()?;
    let tools = AllowedTools::new(&kinds).map_err(BrainRecordError::ModelBoundary)?;
    let original = original(record)?;
    for (tool, schema) in request.tools.iter().zip(tools.schemas()) {
        if tool.input_schema != schema["parameters"]
            || original
                .as_ref()
                .is_some_and(|all| all.kind(&tool.name).is_none())
        {
            return Err(BrainRecordError::Binding);
        }
    }
    Ok(tools)
}
pub(super) fn feedback_error(
    record: &BrainRecord,
    request: &ModelRequest,
    call: &ToolCall,
) -> Result<bool, BrainRecordError> {
    let offered = offered(record, request)?;
    let original = original(record)?;
    if original
        .as_ref()
        .is_some_and(|all| all.kind(&call.name).is_none())
    {
        return Err(BrainRecordError::Binding);
    }
    let raw = call
        .raw_arguments
        .clone()
        .unwrap_or_else(|| call.arguments.to_string());
    if crate::json::decode(raw.as_bytes()).map_err(BrainRecordError::ModelBoundary)?
        != call.arguments
    {
        return Err(BrainRecordError::Binding);
    }
    match offered.parse(&call.name, &raw, &call.id) {
        Ok(_) => Ok(false),
        Err(OpenAiError::InvalidTool) if original.is_some() => Ok(true),
        Err(e) => Err(BrainRecordError::ModelBoundary(e)),
    }
}
fn kind(name: &str) -> Result<ToolKind, BrainRecordError> {
    KINDS
        .into_iter()
        .find(|k| k.name() == name)
        .ok_or(BrainRecordError::Binding)
}
