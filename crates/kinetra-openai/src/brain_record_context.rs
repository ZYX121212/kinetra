//! Complete original Context/model/Worker association; no IO, refreshed observation or grant.
use crate::{AllowedTools, BrainRecordError, ToolArguments, ToolKind};
use kinetra_core::{MemoryScope, TaskDeclaration};
use kinetra_protocol::{
    ContextQueryArchive, ContextQueryOutcome, TaskCommandEvent, TaskCommandRecord,
};
use runifold::model::ToolCall;
pub(super) struct Association<'a> {
    original: &'a TaskDeclaration,
    scope: MemoryScope,
    queries: &'a [ContextQueryArchive],
    inputs: Vec<u16>,
}
impl<'a> Association<'a> {
    pub(super) fn new(
        original: &'a TaskDeclaration,
        scope: MemoryScope,
        queries: &'a [ContextQueryArchive],
    ) -> Result<Self, BrainRecordError> {
        if queries.is_empty()
            || queries.len() > crate::MAX_MODEL_ATTEMPTS
            || queries.iter().enumerate().any(|(index, q)| {
                q.outcome().request().declaration() != original
                    || queries[..index].iter().any(|old| {
                        old.outcome().request().context_id() == q.outcome().request().context_id()
                    })
            })
        {
            return Err(BrainRecordError::Binding);
        }
        Ok(Self {
            original,
            scope,
            queries,
            inputs: Vec::with_capacity(queries.len()),
        })
    }
    pub(super) fn read(
        &mut self,
        records: &[TaskCommandRecord],
        call: &ToolCall,
        body: &str,
        memory: &super::memory::Association<'_>,
    ) -> Result<u16, BrainRecordError> {
        let raw = call
            .raw_arguments
            .clone()
            .unwrap_or_else(|| call.arguments.to_string());
        let typed = AllowedTools::new(&[ToolKind::ReadContext])
            .map_err(BrainRecordError::ModelBoundary)?
            .parse(&call.name, &raw, &call.id)
            .map_err(BrainRecordError::ModelBoundary)?;
        if !matches!(
            typed.arguments(),
            ToolArguments::Query(ToolKind::ReadContext)
        ) {
            return Err(BrainRecordError::Binding);
        }
        let mut candidate = None;
        for record in records {
            let TaskCommandEvent::Response {
                bytes,
                original_input: None,
            } = record.event()
            else {
                continue;
            };
            if self.inputs.contains(&record.input_index()) {
                continue;
            }
            let Ok(matches) = crate::context_feedback::projected_context_matches(
                bytes,
                self.original,
                self.scope,
                body,
            ) else {
                continue;
            };
            if !matches {
                continue;
            }
            let archive = crate::context_feedback::context_bridge_archive(bytes)
                .map_err(|_| BrainRecordError::Binding)?;
            let index = record.input_index();
            if archive.outcome().request().context_id().get()!=u128::from(index)+1 || self.queries.get(self.inputs.len())!=Some(&archive)
                || !records.iter().any(|r|r.input_index()==index && matches!(r.event(),TaskCommandEvent::Input {bytes,complete:true} if bytes.as_slice()==b"context\n"))
                || !records.iter().any(|r|r.input_index()==index && matches!(r.event(),TaskCommandEvent::LocalWriteCompleted))
                || candidate.replace(index).is_some() {return Err(BrainRecordError::Binding);}
            if let ContextQueryOutcome::Response(response) = archive.outcome() {
                memory.context_reference(response.archive().recorded_packet())?;
            }
        }
        let input = candidate.ok_or(BrainRecordError::Binding)?;
        self.inputs.push(input);
        Ok(input)
    }
    pub(super) fn finish(&self, records: &[TaskCommandRecord]) -> Result<(), BrainRecordError> {
        if self.inputs.len()!=self.queries.len() || records.iter().any(|r| matches!(r.event(),TaskCommandEvent::Input {bytes,..} if bytes.split(u8::is_ascii_whitespace).find(|p|!p.is_empty())==Some(b"context")) && !self.inputs.contains(&r.input_index())) {
            return Err(BrainRecordError::Binding);
        }
        Ok(())
    }
}
