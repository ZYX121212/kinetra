//! Pure independent Memory/archive/Worker-delivery association, never source authority.
use super::BrainClosedHistory;
use crate::{AllowedTools, BrainRecordError, ToolArguments, ToolKind};
use kinetra_core::{MemoryScope, TaskDeclaration};
use kinetra_protocol::{MemoryQueryArchive, TaskCommandEvent, TaskCommandRecord};
use runifold::model::ToolCall;

pub(super) struct Association<'a> {
    original: &'a TaskDeclaration,
    scope: MemoryScope,
    queries: &'a [MemoryQueryArchive],
    inputs: Vec<u16>,
}
impl<'a> Association<'a> {
    pub(super) fn new(
        history: &BrainClosedHistory,
        records: &[TaskCommandRecord],
        original: &'a TaskDeclaration,
        scope: MemoryScope,
        queries: &'a [MemoryQueryArchive],
    ) -> Result<Self, BrainRecordError> {
        let worker_scope = records.first().ok_or(BrainRecordError::Binding)?.scope();
        if original.identity().declared_at().domain().kind() != kinetra_core::ClockKind::Monotonic
            || queries.len() > crate::MAX_MODEL_ATTEMPTS
            || scope.principal() != original.identity().principal()
            || worker_scope.task_id() != original.identity().id()
            || worker_scope.session_id() != original.identity().session()
            || worker_scope.clock_id() != original.identity().declared_at().domain().id()
            || history.objects()[0].0.task != format!("{:032x}", original.identity().id().as_u128())
            || history.objects()[0].0.session
                != format!("{:032x}", original.identity().session().as_u128())
        {
            return Err(BrainRecordError::Binding);
        }
        for (index, archive) in queries.iter().enumerate() {
            if archive.outcome().request().declaration() != original
                || queries[..index].iter().any(|old| {
                    old.outcome().request().query_id() == archive.outcome().request().query_id()
                })
            {
                return Err(BrainRecordError::Binding);
            }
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
    ) -> Result<u16, BrainRecordError> {
        let raw = call
            .raw_arguments
            .clone()
            .unwrap_or_else(|| call.arguments.to_string());
        let typed = AllowedTools::new(&[ToolKind::ReadMemory])
            .map_err(BrainRecordError::ModelBoundary)?
            .parse(&call.name, &raw, &call.id)
            .map_err(BrainRecordError::ModelBoundary)?;
        let ToolArguments::ReadMemory(terms) = typed.arguments() else {
            return Err(BrainRecordError::Binding);
        };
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
            let Ok(projected) =
                crate::memory_tool_feedback(bytes, self.original, self.scope, terms)
            else {
                continue;
            };
            if projected != body {
                continue;
            }
            let archive = crate::memory_feedback::memory_bridge_archive(bytes)
                .map_err(|_| BrainRecordError::Binding)?;
            let index = record.input_index();
            if archive.outcome().request().query_id().as_u128()!=u128::from(index)+1
                || self.queries.get(self.inputs.len()) != Some(&archive)
                || !records.iter().any(|r|r.input_index()==index && matches!(r.event(),TaskCommandEvent::Input{bytes,complete:true} if bytes.as_slice()==command(terms.as_str()).as_bytes()))
                || !records.iter().any(|r|r.input_index()==index && matches!(r.event(),TaskCommandEvent::LocalWriteCompleted))
                || candidate.replace(index).is_some() {
                return Err(BrainRecordError::Binding);
            }
        }
        let input = candidate.ok_or(BrainRecordError::Binding)?;
        self.inputs.push(input);
        Ok(input)
    }
    pub(super) fn context_reference(
        &self,
        packet: &kinetra_core::ContextPacket,
    ) -> Result<(), BrainRecordError> {
        let memory = packet.memory();
        let Some(reference) = memory.reference() else {
            if self.queries[..self.inputs.len()].iter().any(|q| {
                matches!(
                    q.outcome(),
                    kinetra_protocol::MemoryQueryOutcome::Response(_)
                )
            }) {
                return Err(BrainRecordError::Binding);
            }
            return Ok(());
        };
        let original = self.queries[..self.inputs.len()]
            .iter()
            .rev()
            .find_map(|q| {
                let kinetra_protocol::MemoryQueryOutcome::Response(response) = q.outcome() else {
                    return None;
                };
                Some((q, response))
            })
            .ok_or(BrainRecordError::Binding)?;
        let bytes = original.0.encode().map_err(|_| BrainRecordError::Binding)?;
        let digest = kinetra_protocol::MemoryQueryArchive::decode_with_digest(&bytes)
            .map_err(|_| BrainRecordError::Binding)?
            .1;
        let response = original.1;
        let query = memory.query().ok_or(BrainRecordError::Binding)?;
        let charge = memory.charge().ok_or(BrainRecordError::Binding)?;
        if response.request().query_id() != reference.cause()
            || reference.digest() != digest
            || reference.version() != kinetra_protocol::MEMORY_QUERY_ARCHIVE_VERSION
            || query.scope() != response.scope()
            || query.task() != self.original.identity()
            || query.text() != response.request().terms()
            || query.conditions() != response.conditions()
            || query.retention_now() != response.retention_now()
            || charge.memory() != response.ordinal()
            || charge.total() != response.query_ordinal()
            || memory.queried_at() != Some(response.completed_at())
        {
            return Err(BrainRecordError::Binding);
        }
        let hits = response
            .hits()
            .map_or(&[][..], kinetra_core::MemorySnapshot::records);
        for entry in memory.entries() {
            let matches = match entry {
                kinetra_core::ContextMemoryEntry::Historical { record, .. } => {
                    hits.contains(record.as_ref())
                }
                kinetra_core::ContextMemoryEntry::Excluded { id, revision, .. } => hits
                    .iter()
                    .any(|r| r.id() == *id && r.revision() == *revision),
            };
            if !matches {
                return Err(BrainRecordError::Binding);
            }
        }
        Ok(())
    }
    pub(super) fn finish(&self, records: &[TaskCommandRecord]) -> Result<(), BrainRecordError> {
        if self.inputs.len() != self.queries.len()
            || records.iter().any(|r| {
                matches!(r.event(),TaskCommandEvent::Input{bytes,..} if memory_input(bytes))
                    && !self.inputs.contains(&r.input_index())
            })
        {
            return Err(BrainRecordError::Binding);
        }
        Ok(())
    }
}
fn command(terms: &str) -> String {
    if terms.is_empty() {
        return "memory\n".into();
    }
    let hex: String = terms
        .bytes()
        .flat_map(|byte| {
            let digits = b"0123456789abcdef";
            [
                char::from(digits[usize::from(byte >> 4)]),
                char::from(digits[usize::from(byte & 15)]),
            ]
        })
        .collect();
    format!("memory-hex {hex}\n")
}
fn memory_input(bytes: &[u8]) -> bool {
    matches!(
        bytes
            .split(u8::is_ascii_whitespace)
            .find(|part| !part.is_empty()),
        Some(b"memory" | b"memory-hex")
    )
}
