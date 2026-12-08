//! Durable proposal/result gates around the actual Runifold invocation boundary.
use crate::{BrainCallJournal, BrainConversation, ModelTurn, OpenAiError};
use runifold::model::{ModelCallContext, ModelError, ModelRequest, ModelResponse};
use std::future::Future;

pub(super) async fn respond<F, Fut>(
    conversation: &mut BrainConversation,
    journal: &mut BrainCallJournal,
    invoke: F,
) -> Result<ModelTurn, OpenAiError>
where
    F: FnOnce(ModelRequest, ModelCallContext) -> Fut,
    Fut: Future<Output = Result<ModelResponse, ModelError>>,
{
    journal
        .binding(
            conversation.record_scope,
            &conversation.config,
            &conversation.original_context,
            conversation.deadline,
            conversation.maximum_tokens,
            conversation.rules,
        )
        .map_err(record_error)?;
    let checked = std::time::Instant::now();
    let request = conversation.begin_at(checked)?;
    let context = ModelCallContext::for_run(&conversation.run);
    journal
        .request(
            &request,
            &context,
            conversation.usage(),
            conversation.maximum_tokens,
            checked,
            conversation.original_tools(),
        )
        .await
        .map_err(record_error)?;
    let abort = if conversation.run.cancellation().is_cancelled() {
        Some(("cancelled", OpenAiError::Cancelled))
    } else if std::time::Instant::now() >= conversation.deadline {
        Some(("deadline", OpenAiError::Deadline))
    } else {
        None
    };
    if let Some((reason, error)) = abort {
        journal.abort(reason).await.map_err(record_error)?;
        return Err(error);
    }
    let response = match invoke(request, context).await {
        Ok(response) => response,
        Err(error) => {
            journal
                .provider_failure(&error.kind)
                .await
                .map_err(record_error)?;
            return Err(OpenAiError::ProviderFailure(error.kind));
        }
    };
    journal.response(&response).await.map_err(record_error)?;
    let checked = std::time::Instant::now();
    let result = conversation.accept_at(response, checked);
    if let Err(error) = journal.decision(&result, checked).await {
        // An accepted in-memory result must never escape an incomplete file gate.
        conversation.uncertain = true;
        return Err(record_error(error));
    }
    result
}
pub(super) async fn tool_result(
    conversation: &mut BrainConversation,
    journal: &mut BrainCallJournal,
    call: &str,
    result: &str,
) -> Result<(), OpenAiError> {
    journal
        .binding(
            conversation.record_scope,
            &conversation.config,
            &conversation.original_context,
            conversation.deadline,
            conversation.maximum_tokens,
            conversation.rules,
        )
        .map_err(record_error)?;
    // Guard before creating a result record; wrong/duplicate caller identities do
    // not change the original pending result or consume a new model attempt.
    conversation.check_recorded_result(call, result)?;
    if let Err(error) = journal.tool_result(call, result).await {
        conversation.uncertain = true;
        return Err(record_error(error));
    }
    let checked = std::time::Instant::now();
    let accepted = conversation.commit_tool_result_at(call, result, checked);
    if let Err(error) = journal.tool_decision(&accepted, checked).await {
        conversation.uncertain = true;
        return Err(record_error(error));
    }
    if accepted.is_err() {
        conversation.uncertain = true;
    }
    accepted
}
fn record_error(error: crate::BrainRecordError) -> OpenAiError {
    OpenAiError::Recording(Box::new(error))
}
