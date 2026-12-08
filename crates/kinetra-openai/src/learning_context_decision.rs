//! Explicit historical decision data and source slices; no model dispatcher or IO.
use super::{LearningContextFeedbackError as Error, bounded_json, full_value};
use kinetra_core::{ContextId, DanceTaskDeclaration, MAX_LEARNING_CONTEXT_SOURCES};
use serde_json::{Value, json};

/// Maximum UTF-8 bytes returned by one pure historical evidence projection.
pub const MAX_LEARNING_EVIDENCE_BYTES: u16 = 4096;

/// A bounded source selection within one exact original learning capture.
/// It contains no path, URL, device, permission, or observation renewal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LearningEvidenceSelection {
    context: ContextId,
    index: u8,
    digest: [u8; 32],
    offset: u32,
    maximum_bytes: u16,
}
impl LearningEvidenceSelection {
    /// Validates a source index, nonzero digest and bounded byte window.
    /// # Errors
    /// Rejects reserved digests, excessive indices/offsets and empty/large windows.
    pub fn new(
        context: ContextId,
        index: u8,
        digest: [u8; 32],
        offset: u32,
        maximum_bytes: u16,
    ) -> Result<Self, Error> {
        if usize::from(index) >= MAX_LEARNING_CONTEXT_SOURCES
            || digest == [0; 32]
            || !(1..=MAX_LEARNING_EVIDENCE_BYTES).contains(&maximum_bytes)
            || u64::from(offset) > kinetra_protocol::MAX_LEARNING_CONTEXT_REPLY_BYTES as u64
        {
            return Err(Error::Shape);
        }
        Ok(Self {
            context,
            index,
            digest,
            offset,
            maximum_bytes,
        })
    }
    /// Exact original context identity; never the current state by implication.
    #[must_use]
    pub const fn context(self) -> ContextId {
        self.context
    }
    /// Zero-based index in that capture's original source materials.
    #[must_use]
    pub const fn source_index(self) -> u8 {
        self.index
    }
    /// Whole original document digest, not a claim about a partial slice.
    #[must_use]
    pub const fn source_digest(self) -> [u8; 32] {
        self.digest
    }
    /// Requested original UTF-8 byte offset.
    #[must_use]
    pub const fn offset(self) -> u32 {
        self.offset
    }
    /// Maximum bytes for this slice, before UTF-8 end-boundary adjustment.
    #[must_use]
    pub const fn maximum_bytes(self) -> u16 {
        self.maximum_bytes
    }
}
fn context_id(full: &Value) -> Result<ContextId, Error> {
    let bytes: [u8; 16] =
        serde_json::from_value(full["original_packet"]["id"].clone()).map_err(|_| Error::Shape)?;
    ContextId::new(u128::from_be_bytes(bytes)).map_err(|_| Error::Binding)
}

/// Formats the complete validated decision packet and source metadata without
/// copying source document bodies. Omission is explicit, never healthy empty data.
/// Returned IDs identify the original wire; callers retain and serve it separately.
///
/// This is a pure adapter API: it does not reserve queries, run a model, or install
/// a model tool. A caller must bind/charge its evidence reader before offering this
/// view. It proves neither full-document consumption nor current source validity.
/// # Errors
/// Rejects unavailable/malformed/foreign captures and output capacity overflow.
pub fn learning_context_decision_feedback(
    raw: &str,
    original: &DanceTaskDeclaration,
) -> Result<String, Error> {
    bounded_json(&decision_value(full_value(raw, original)?)?)
}
fn decision_value(mut full: Value) -> Result<Value, Error> {
    let id = context_id(&full)?;
    let materials = full
        .as_object_mut()
        .ok_or(Error::Shape)?
        .remove("source_materials")
        .ok_or(Error::Shape)?;
    let refs: Vec<Value> = materials.as_array().ok_or(Error::Shape)?.iter().enumerate().map(|(index, material)| {
        let text = material["document_json"].as_str().ok_or(Error::Shape)?;
        Ok(json!({"source_index":index,"kind":material["kind"],"cause":material["cause"],"sha256":material["sha256"],"bytes":text.len(),"encoding":material["encoding"],"document_included":false}))
    }).collect::<Result<_,Error>>()?;
    full["context_projection"] = json!("learning-context-decision-v1");
    full["context_id"] = json!(format!("{:032x}", id.get()));
    full["source_documents_included"] = json!(false);
    full["source_read_contract"] = json!("learning-context-evidence-slice-v1");
    full["source_references"] = json!(refs);
    Ok(full)
}

/// Returns an exact bounded UTF-8 slice of an original validated source document.
/// The source metadata retains its original time, version, cause and task scope.
/// A slice is untrusted historical data, never permission or a fresh observation.
///
/// Pure formatting only: no file/network IO, query reservation, storage recheck,
/// model dispatch or execution occurs. Callers must enforce their original query
/// budgets and current source-access revocations, and record delivery independently.
/// This does not install a model tool or check current repository availability.
/// # Errors
/// Rejects foreign context/source selections, invalid UTF-8 offsets, empty slices,
/// unavailable captures and output capacity overflow. Never silently changes start.
pub fn learning_context_evidence_feedback(
    raw: &str,
    original: &DanceTaskDeclaration,
    selection: LearningEvidenceSelection,
) -> Result<String, Error> {
    let full = full_value(raw, original)?;
    bounded_json(&evidence_value(&full, selection)?)
}
pub(super) fn evidence_value(
    full: &Value,
    selection: LearningEvidenceSelection,
) -> Result<Value, Error> {
    if context_id(full)? != selection.context {
        return Err(Error::Binding);
    }
    let index = usize::from(selection.index);
    let material = full["source_materials"]
        .as_array()
        .and_then(|values| values.get(index))
        .ok_or(Error::Binding)?;
    if material["sha256"] != json!(selection.digest) {
        return Err(Error::Binding);
    }
    let text = material["document_json"].as_str().ok_or(Error::Shape)?;
    let range = source_range(text, selection.offset, selection.maximum_bytes)?;
    let start = range.start;
    let end = range.end;
    let result = json!({"evidence_projection":"learning-context-evidence-slice-v1",
        "historical_only":true,"execution_authority":false,"current_freshness_verified":false,
        "model_delivery_verified":false,"producer_authenticated":false,"physical_truth_authenticated":false,
        "memory_current_repository_verified":false,"observation_refreshed":false,
        "context_id":format!("{:032x}", selection.context.get()),"original_wire_sha256":full["original_wire_sha256"],
        "original_archive_sha256":full["original_archive_sha256"],"source_index":index,
        "original_source_record":full["original_packet"]["sources"][index],
        "original_manifest_record":full["source_manifest"]["sources"][index],
        "kind":material["kind"],"cause":material["cause"],"source_sha256":material["sha256"],
        "source_bytes":text.len(),"offset":start,"next_offset":end,"returned_bytes":end-start,
        "reaches_end":end==text.len(),"complete_document_included":start==0 && end==text.len(),
        "content_utf8":&text[start..end]});
    Ok(result)
}

pub(super) fn source_range(
    text: &str,
    offset: u32,
    maximum_bytes: u16,
) -> Result<std::ops::Range<usize>, Error> {
    if !(1..=MAX_LEARNING_EVIDENCE_BYTES).contains(&maximum_bytes) {
        return Err(Error::Shape);
    }
    let start = usize::try_from(offset).map_err(|_| Error::Shape)?;
    if start >= text.len() || !text.is_char_boundary(start) {
        return Err(Error::Shape);
    }
    let mut end = start
        .checked_add(usize::from(maximum_bytes))
        .ok_or(Error::Capacity)?
        .min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    if end == start {
        return Err(Error::Shape);
    }
    Ok(start..end)
}

/// Project an already recorded complete formatter result while preserving numeric bytes.
pub(crate) fn project_recorded_decision(raw: &str) -> Result<String, Error> {
    if raw.len() > crate::MAX_CONTEXT_BYTES {
        return Err(Error::Capacity);
    }
    let full = super::decode(raw.as_bytes())?;
    if full["context_projection"] != "learning-context-complete-v1" {
        return Err(Error::Shape);
    }
    let view = decision_value(full)?;
    let fields = raw_fields(raw)?;
    let mut output = String::from("{");
    for (i, (key, value)) in view.as_object().ok_or(Error::Shape)?.iter().enumerate() {
        if i > 0 {
            output.push(',');
        }
        output.push_str(&serde_json::to_string(key).map_err(|_| Error::Shape)?);
        output.push(':');
        if matches!(
            key.as_str(),
            "original_packet" | "decision_view" | "source_manifest"
        ) {
            output.push_str(fields.get(key).ok_or(Error::Shape)?);
        } else {
            output.push_str(&serde_json::to_string(value).map_err(|_| Error::Shape)?);
        }
    }
    output.push('}');
    if output.len() > crate::MAX_CONTEXT_BYTES {
        return Err(Error::Capacity);
    }
    Ok(output)
}
fn raw_fields(raw: &str) -> Result<std::collections::BTreeMap<String, &str>, Error> {
    let mut rest = raw.trim();
    rest = rest.strip_prefix('{').ok_or(Error::Shape)?;
    let mut fields = std::collections::BTreeMap::new();
    loop {
        rest = rest.trim_start();
        if let Some(end) = rest.strip_prefix('}') {
            if !end.trim().is_empty() {
                return Err(Error::Shape);
            }
            return Ok(fields);
        }
        let mut key = serde_json::Deserializer::from_str(rest).into_iter::<String>();
        let name = key.next().ok_or(Error::Shape)?.map_err(|_| Error::Shape)?;
        rest = rest[key.byte_offset()..]
            .trim_start()
            .strip_prefix(':')
            .ok_or(Error::Shape)?
            .trim_start();
        let mut value =
            serde_json::Deserializer::from_str(rest).into_iter::<serde::de::IgnoredAny>();
        value
            .next()
            .ok_or(Error::Shape)?
            .map_err(|_| Error::Shape)?;
        let end = value.byte_offset();
        if fields.insert(name, &rest[..end]).is_some() {
            return Err(Error::Shape);
        }
        rest = rest[end..].trim_start();
        if let Some(next) = rest.strip_prefix(',') {
            rest = next;
        } else if !rest.starts_with('}') {
            return Err(Error::Shape);
        }
    }
}

/// Selected historical model view; full packets and source metadata remain in the journal.
/// Raw numeric state/clock fragments are copied, never rounded by representation parsing.
pub(crate) fn project_thin_decision(raw: &str) -> Result<String, Error> {
    if raw.len() > crate::MAX_CONTEXT_BYTES {
        return Err(Error::Capacity);
    }
    let value = super::decode(raw.as_bytes())?;
    check_thin_header(&value)?;
    check_thin_packet(&value)?;
    let p = &value["original_packet"];
    let refs = thin_sources(&value)?;
    let fields = raw_fields(raw)?;
    let packet = raw_fields(fields.get("original_packet").ok_or(Error::Shape)?)?;
    let mut observation = raw_fields(packet.get("observation").ok_or(Error::Shape)?)?;
    observation.remove("value");
    let mut decision = raw_fields(fields.get("decision_view").ok_or(Error::Shape)?)?;
    let external = serde_json::to_string("original_context_journal:/original_packet/observation")
        .map_err(|_| Error::Shape)?;
    decision.insert("complete_observation".into(), &external);
    let scope = json!({"task_id":value["source_manifest"]["task_id"],"session_id":value["source_manifest"]["session_id"],"principal_id":thin_id(&p["original"]["identity"]["principal"])? ,"device_id":thin_id(&p["device"])?,"map_frame_id":thin_id(&p["map"])?,"body_frame_id":thin_id(&p["body"])?});
    let mut output = std::collections::BTreeMap::<String, String>::new();
    for field in [
        "context_id",
        "historical_only",
        "execution_authority",
        "current_freshness_verified",
        "model_delivery_verified",
        "producer_authenticated",
        "physical_truth_authenticated",
        "memory_current_repository_verified",
        "original_archive_sha256",
        "original_wire_sha256",
    ] {
        output.insert(
            field.into(),
            fields.get(field).ok_or(Error::Shape)?.to_string(),
        );
    }
    for field in ["assembled", "temporal", "usage", "current"] {
        output.insert(
            field.into(),
            packet.get(field).ok_or(Error::Shape)?.to_string(),
        );
    }
    output.insert("decision_view".into(), raw_object(&decision)?);
    output.insert("observation_metadata".into(), raw_object(&observation)?);
    for (field, data) in [
        (
            "context_projection",
            json!("learning-context-decision-view-v2"),
        ),
        ("original_scope", scope),
        ("source_read_references", refs),
        ("complete_original_packet_included", json!(false)),
        ("complete_source_metadata_included", json!(false)),
        ("complete_observation_included", json!(false)),
        ("source_documents_included", json!(false)),
        ("original_packet_and_metadata_in_journal", json!(true)),
        ("observation_refreshed", json!(false)),
        (
            "original_task_contract_location",
            json!("original immutable initial input and full Context journal"),
        ),
    ] {
        output.insert(
            field.into(),
            serde_json::to_string(&data).map_err(|_| Error::Shape)?,
        );
    }
    let borrowed = output
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str()))
        .collect();
    let text = raw_object(&borrowed)?;
    if text.len() > crate::MAX_CONTEXT_BYTES {
        return Err(Error::Capacity);
    }
    Ok(text)
}
fn thin_id(value: &Value) -> Result<String, Error> {
    let bytes: [u8; 16] = serde_json::from_value(value.clone()).map_err(|_| Error::Shape)?;
    Ok(format!("{:032x}", u128::from_be_bytes(bytes)))
}
fn thin_sources(value: &Value) -> Result<Value, Error> {
    let refs = value["source_references"].as_array().ok_or(Error::Shape)?;
    let records = value["original_packet"]["sources"]
        .as_array()
        .ok_or(Error::Shape)?;
    let manifest = value["source_manifest"]["sources"]
        .as_array()
        .ok_or(Error::Shape)?;
    if refs.is_empty()
        || refs.len() > MAX_LEARNING_CONTEXT_SOURCES
        || refs.len() != records.len()
        || refs.len() != manifest.len()
    {
        return Err(Error::Shape);
    }
    let clock = &value["original_packet"]["assembled"];
    let mut sources = Vec::with_capacity(refs.len());
    for (i, source) in refs.iter().enumerate() {
        super::keys(
            source,
            &[
                "source_index",
                "kind",
                "cause",
                "sha256",
                "bytes",
                "encoding",
                "document_included",
            ],
        )?;
        let record = &records[i];
        let item = &manifest[i];
        super::keys(
            record,
            &[
                "bytes", "cause", "digest", "kind", "recorded", "revision", "schema", "task",
            ],
        )?;
        super::keys(&record["recorded"], &["kind", "epoch", "nanos"])?;
        super::keys(
            item,
            &[
                "artifact",
                "cause",
                "children",
                "kind",
                "recorded_at_nanos",
                "revision",
            ],
        )?;
        super::keys(&item["artifact"], &["bytes", "episode", "file", "sha256"])?;

        if source["source_index"] != i
            || source["document_included"] != false
            || source["sha256"] != record["digest"]
            || source["sha256"] != item["artifact"]["sha256"]
            || source["bytes"] != record["bytes"]
            || source["bytes"] != item["artifact"]["bytes"]
            || record["recorded"]["nanos"] != item["recorded_at_nanos"]
            || record["recorded"]["kind"] != clock["kind"]
            || record["recorded"]["epoch"] != clock["epoch"]
            || record["revision"] != item["revision"]
        {
            return Err(Error::Binding);
        }
        sources.push(json!({"source_index":i,"kind":source["kind"],"cause":source["cause"],"source_sha256":source["sha256"],"source_bytes":source["bytes"],"encoding":source["encoding"],"recorded_at_nanos":item["recorded_at_nanos"],"revision":item["revision"],"schema":record["schema"],"document_included":false}));
    }
    Ok(
        json!({"context_id":value["context_id"],"source_clock":{"kind":clock["kind"],"epoch":clock["epoch"]},"sources":sources}),
    )
}
fn raw_object(fields: &std::collections::BTreeMap<String, &str>) -> Result<String, Error> {
    let mut out = String::from("{");
    for (i, (key, value)) in fields.iter().enumerate() {
        if i != 0 {
            out.push(',');
        }
        out.push_str(&serde_json::to_string(key).map_err(|_| Error::Shape)?);
        out.push(':');
        out.push_str(value);
    }
    out.push('}');
    Ok(out)
}

fn check_thin_header(value: &Value) -> Result<(), Error> {
    super::keys(
        value,
        &[
            "context_projection",
            "context_id",
            "historical_only",
            "execution_authority",
            "current_freshness_verified",
            "model_delivery_verified",
            "producer_authenticated",
            "physical_truth_authenticated",
            "memory_current_repository_verified",
            "original_archive_sha256",
            "original_wire_sha256",
            "original_packet",
            "source_manifest",
            "decision_view",
            "source_documents_included",
            "source_read_contract",
            "source_references",
        ],
    )?;
    if value["context_projection"] != "learning-context-decision-v1"
        || value["historical_only"] != true
        || value["source_documents_included"] != false
    {
        return Err(Error::Shape);
    }
    for flag in [
        "execution_authority",
        "current_freshness_verified",
        "model_delivery_verified",
        "producer_authenticated",
        "physical_truth_authenticated",
        "memory_current_repository_verified",
    ] {
        if value[flag] != false {
            return Err(Error::Shape);
        }
    }
    Ok(())
}
fn check_thin_packet(value: &Value) -> Result<(), Error> {
    let p = &value["original_packet"];
    super::keys(
        p,
        &[
            "id",
            "original",
            "phase",
            "usage",
            "device",
            "map",
            "body",
            "observation",
            "temporal",
            "memory",
            "sources",
            "current",
            "assembled",
        ],
    )?;
    super::keys(
        &p["observation"],
        &["observed", "source", "until", "value", "version"],
    )?;
    super::keys(
        &value["decision_view"],
        &[
            "phase",
            "memory",
            "assessment_at_original_assembly",
            "pose",
            "velocity",
            "complete_observation",
        ],
    )?;
    super::keys(
        &value["source_manifest"],
        &[
            "current_repository_verified",
            "producer_authenticated",
            "session_id",
            "sources",
            "task_id",
            "version",
        ],
    )?;
    super::keys(
        &p["original"],
        &["duration_nanos", "identity", "limits", "minimum_cues"],
    )?;
    super::keys(
        &p["original"]["identity"],
        &["deadline", "declared", "id", "principal", "session"],
    )?;
    if thin_id(&p["id"])? != value["context_id"]
        || thin_id(&p["original"]["identity"]["id"])? != value["source_manifest"]["task_id"]
        || thin_id(&p["original"]["identity"]["session"])? != value["source_manifest"]["session_id"]
    {
        return Err(Error::Binding);
    }
    Ok(())
}

/// Restores typed historical counters only from the exact recorded packet body.
pub(crate) fn recorded_archive(
    raw: &str,
) -> Result<kinetra_protocol::LearningContextArchive, Error> {
    // Validate the complete recorded formatter result and its scope/source joins.
    project_thin_decision(&project_recorded_decision(raw)?)?;
    let fields = raw_fields(raw)?;
    let body = fields.get("original_packet").ok_or(Error::Shape)?;
    let digest: [u8; 32] =
        serde_json::from_str(fields.get("original_archive_sha256").ok_or(Error::Shape)?)
            .map_err(|_| Error::Shape)?;
    kinetra_protocol::LearningContextArchive::decode_body_with_digest(body.as_bytes(), digest)
        .map_err(Error::Archive)
}

#[cfg(test)]
mod recorded_tests {
    use super::*;
    #[test]
    fn recorded_decision_copies_original_numeric_packet_and_view_bytes() {
        let fixture: Value =
            serde_json::from_str(include_str!("learning_evidence_actual_worker.json"))
                .expect("actual sources");
        let original =
            crate::learning_context_declaration(&fixture[0]["bootstrap_fields"].to_string())
                .expect("declaration");
        let raw = fixture[0]["context_utf8"].as_str().expect("wire");
        let full = crate::learning_context_tool_feedback(raw, &original).expect("full");
        assert_eq!(
            project_recorded_decision(&full).expect("recorded projection"),
            crate::learning_context_decision_feedback(raw, &original)
                .expect("pure original projection")
        );
        // Explicit serialization counterexample, not an observation or task result.
        let changed = full.replace(
            "\"pose\":{",
            "\"pose\":{\"serialization_probe\":212.60291625469299,",
        );
        let projected = project_recorded_decision(&changed).expect("preserved numeric bytes");
        let a = raw_fields(&changed).expect("raw fields");
        let b = raw_fields(&projected).expect("new fields");
        assert_eq!(a["original_packet"], b["original_packet"]);
        assert_eq!(a["decision_view"], b["decision_view"]);
        assert!(projected.contains("212.60291625469299"));
    }
}
