//! Exact shared literal metadata tables. Text/document/query strings remain literal.
use super::{OpenAiError, Value, json};
const TAG: &str = "bounded-exact-learning-state-v3";
const LIMIT: usize = 512;
const TASK_LIMIT: usize = 32;
const FRAME_FIELDS: [&str; 12] = [
    "current_access_granted",
    "current_freshness_verified",
    "decision_state",
    "entries",
    "execution_authority",
    "historical_only",
    "instruction",
    "physical_truth_authenticated",
    "read_coverage",
    "selection",
    "slots",
    "source_documents_consumed",
];
const TASK_KEYS: [&str; 5] = ["deadline", "declared", "id", "principal", "session"];
fn encoding() -> Value {
    json!({"$b":"hex_bytes[index] as exact octets","$h":"hex_bytes[index] as exact string","$t":"task_identities[index]; no nested task references","native_arguments":"Use resolved literal values, never table references, in native schema arguments."})
}
fn reserved(v: &Value, depth: usize) -> Result<bool, OpenAiError> {
    if depth > 64 {
        return Err(OpenAiError::Capacity);
    }
    match v {
        Value::Object(o) => {
            if ["$b", "$h", "$t"].iter().any(|k| o.contains_key(*k)) {
                return Ok(true);
            }
            for x in o.values() {
                if reserved(x, depth + 1)? {
                    return Ok(true);
                }
            }
        }
        Value::Array(a) => {
            for x in a {
                if reserved(x, depth + 1)? {
                    return Ok(true);
                }
            }
        }
        _ => {}
    }
    Ok(false)
}
fn metadata(key: &str) -> bool {
    key.ends_with("_id")
        || key.ends_with("_sha256")
        || key.ends_with("_digest")
        || matches!(key, "id" | "digest" | "sha256" | "cause" | "epoch")
}
fn is_hex(s: &str) -> bool {
    matches!(s.len(), 32 | 64)
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
#[derive(Default)]
struct Tables {
    bytes: Vec<String>,
    tasks: Vec<Value>,
}
impl Tables {
    fn atom(&mut self, s: String, tag: &str) -> Result<Value, OpenAiError> {
        let i = if let Some(i) = self.bytes.iter().position(|v| *v == s) {
            i
        } else {
            if self.bytes.len() == LIMIT {
                return Err(OpenAiError::Capacity);
            }
            self.bytes.push(s);
            self.bytes.len() - 1
        };
        Ok(json!({tag:i}))
    }
    fn pack(
        &mut self,
        v: &Value,
        key: &str,
        tasks: bool,
        depth: usize,
    ) -> Result<Value, OpenAiError> {
        if depth > 64 {
            return Err(OpenAiError::Capacity);
        }
        if tasks && crate::learning_context_feedback::keys(v, &TASK_KEYS).is_ok() {
            let i = if let Some(i) = self.tasks.iter().position(|x| x == v) {
                i
            } else {
                if self.tasks.len() == TASK_LIMIT {
                    return Err(OpenAiError::Capacity);
                }
                self.tasks.push(v.clone());
                self.tasks.len() - 1
            };
            return Ok(json!({"$t":i}));
        }
        match v {
            Value::Array(a) => {
                if let Some(s) = super::super::learning_window::literal_octets(a) {
                    return self.atom(s, "$b");
                }
                a.iter()
                    .map(|x| self.pack(x, "", tasks, depth + 1))
                    .collect::<Result<Vec<_>, _>>()
                    .map(Value::Array)
            }
            Value::String(s) if metadata(key) && is_hex(s) => self.atom(s.clone(), "$h"),
            Value::Object(o) => o
                .iter()
                .map(|(k, x)| Ok((k.clone(), self.pack(x, k, tasks, depth + 1)?)))
                .collect::<Result<serde_json::Map<_, _>, OpenAiError>>()
                .map(Value::Object),
            _ => Ok(v.clone()),
        }
    }
}
fn size(v: &Value) -> Result<usize, OpenAiError> {
    serde_json::to_vec(v)
        .map(|b| b.len())
        .map_err(OpenAiError::Json)
}
fn encode(original: &Value) -> Result<Value, OpenAiError> {
    let mut table = Tables::default();
    let value = table.pack(original, "", true, 0)?;
    let mut tasks = Vec::with_capacity(table.tasks.len());
    for t in table.tasks.clone() {
        tasks.push(table.pack(&t, "", false, 0)?);
    }
    let mut packed = value;
    packed["decision_state"] = json!(TAG);
    packed["encoding"] = encoding();
    packed["hex_bytes"] = json!(table.bytes);
    packed["task_identities"] = json!(tasks);
    packed["original_frame_sha256"] = json!(super::super::learning_window::digest(original)?);
    Ok(packed)
}
struct Budget(usize);
impl Budget {
    fn take(&mut self, n: usize) -> Result<(), OpenAiError> {
        self.0 = self.0.checked_sub(n).ok_or(OpenAiError::Capacity)?;
        Ok(())
    }
}
fn unpack(
    v: &Value,
    bytes: &[String],
    tasks: &[Value],
    allow_tasks: bool,
    budget: &mut Budget,
    depth: usize,
) -> Result<Value, OpenAiError> {
    if depth > 64 {
        return Err(OpenAiError::Capacity);
    }
    if let Some(o) = v.as_object() {
        for tag in ["$b", "$h", "$t"] {
            if o.contains_key(tag) {
                if o.len() != 1 || (tag == "$t" && !allow_tasks) {
                    return Err(OpenAiError::InvalidResponse);
                }
                let i = v[tag]
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or(OpenAiError::InvalidResponse)?;
                let value = if tag == "$t" {
                    tasks.get(i).cloned().ok_or(OpenAiError::InvalidResponse)?
                } else {
                    let s = bytes.get(i).ok_or(OpenAiError::InvalidResponse)?;
                    if tag == "$h" {
                        json!(s)
                    } else {
                        let a = (0..s.len())
                            .step_by(2)
                            .map(|i| {
                                u8::from_str_radix(&s[i..i + 2], 16)
                                    .map(Value::from)
                                    .map_err(|_| OpenAiError::InvalidResponse)
                            })
                            .collect::<Result<Vec<_>, _>>()?;
                        Value::Array(a)
                    }
                };
                budget.take(size(&value)?)?;
                return Ok(value);
            }
        }
        budget.take(2 + o.len().saturating_sub(1))?;
        o.iter()
            .map(|(k, x)| {
                budget.take(serde_json::to_vec(k).map_err(OpenAiError::Json)?.len() + 1)?;
                Ok((
                    k.clone(),
                    unpack(x, bytes, tasks, allow_tasks, budget, depth + 1)?,
                ))
            })
            .collect::<Result<serde_json::Map<_, _>, OpenAiError>>()
            .map(Value::Object)
    } else if let Some(a) = v.as_array() {
        budget.take(2 + a.len().saturating_sub(1))?;
        a.iter()
            .map(|x| unpack(x, bytes, tasks, allow_tasks, budget, depth + 1))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array)
    } else {
        budget.take(size(v)?)?;
        Ok(v.clone())
    }
}
pub(super) fn compact(original: &Value) -> Result<Option<Value>, OpenAiError> {
    if size(original)? > crate::MAX_CONTEXT_BYTES {
        return Err(OpenAiError::Capacity);
    }
    if crate::learning_context_feedback::keys(original, &FRAME_FIELDS).is_err() {
        return Ok(None);
    }
    if reserved(original, 0).unwrap_or(true) {
        return Ok(None);
    }
    let value = match encode(original) {
        Ok(v) => v,
        Err(OpenAiError::Capacity) => return Ok(None),
        Err(e) => return Err(e),
    };
    if size(&value)? >= size(original)? {
        return Ok(None);
    }
    if expand(&value)? != *original {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok(Some(value))
}
pub(super) fn expand(value: &Value) -> Result<Value, OpenAiError> {
    let mut fields = FRAME_FIELDS.to_vec();
    fields.extend([
        "encoding",
        "hex_bytes",
        "task_identities",
        "original_frame_sha256",
    ]);
    crate::learning_context_feedback::keys(value, &fields)
        .map_err(|_| OpenAiError::InvalidResponse)?;
    if value["decision_state"] != TAG
        || value["historical_only"] != true
        || value["encoding"] != encoding()
        || [
            "execution_authority",
            "current_access_granted",
            "current_freshness_verified",
            "physical_truth_authenticated",
            "source_documents_consumed",
        ]
        .iter()
        .any(|k| value[*k] != false)
    {
        return Err(OpenAiError::InvalidResponse);
    }
    let raw = value["hex_bytes"]
        .as_array()
        .filter(|a| a.len() <= LIMIT)
        .ok_or(OpenAiError::Capacity)?;
    let mut bytes = Vec::with_capacity(raw.len());
    for x in raw {
        let s = x
            .as_str()
            .filter(|s| is_hex(s))
            .ok_or(OpenAiError::InvalidResponse)?
            .to_owned();
        if bytes.contains(&s) {
            return Err(OpenAiError::InvalidResponse);
        }
        bytes.push(s);
    }
    let raw = value["task_identities"]
        .as_array()
        .filter(|a| a.len() <= TASK_LIMIT)
        .ok_or(OpenAiError::Capacity)?;
    let mut tasks = Vec::with_capacity(raw.len());
    for x in raw {
        let task = unpack(
            x,
            &bytes,
            &[],
            false,
            &mut Budget(crate::MAX_CONTEXT_BYTES),
            0,
        )?;
        if crate::learning_context_feedback::keys(&task, &TASK_KEYS).is_err()
            || tasks.contains(&task)
        {
            return Err(OpenAiError::InvalidResponse);
        }
        tasks.push(task);
    }
    let mut packed = value.clone();
    let object = packed.as_object_mut().ok_or(OpenAiError::InvalidResponse)?;
    for key in [
        "encoding",
        "hex_bytes",
        "task_identities",
        "original_frame_sha256",
    ] {
        object.remove(key);
    }
    packed["decision_state"] = json!("bounded-exact-learning-state-v2");
    let original = unpack(
        &packed,
        &bytes,
        &tasks,
        true,
        &mut Budget(crate::MAX_CONTEXT_BYTES),
        0,
    )?;
    if reserved(&original, 0)?
        || super::super::learning_window::digest(&original)? != value["original_frame_sha256"]
        || encode(&original)? != *value
    {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok(original)
}
