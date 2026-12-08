//! Lossless dictionaries for historical learning Context; never an authority representation.
use super::{OpenAiError, Value, json};
use std::fmt::Write;
const MAX_ARRAYS: usize = 512;
const MAX_TASKS: usize = 16;
const TASK_KEYS: [&str; 5] = ["deadline", "declared", "id", "principal", "session"];
fn keys(value: &Value, expected: &[&str]) -> bool {
    crate::learning_context_feedback::keys(value, expected).is_ok()
}
fn reserved(value: &Value) -> bool {
    match value {
        Value::Array(values) => values.iter().any(reserved),
        Value::Object(values) => {
            values.contains_key("$b") || values.contains_key("$t") || values.values().any(reserved)
        }
        _ => false,
    }
}
pub(super) fn hex(bytes: &[Value]) -> Option<String> {
    if !matches!(bytes.len(), 16 | 32) {
        return None;
    }
    let mut out = String::with_capacity(bytes.len() * 2);
    for v in bytes {
        let b = u8::try_from(v.as_u64()?).ok()?;
        write!(&mut out, "{b:02x}").ok()?;
    }
    Some(out)
}
fn unhex(text: &str) -> Result<Value, OpenAiError> {
    if !matches!(text.len(), 32 | 64)
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(OpenAiError::InvalidResponse);
    }
    let mut bytes = Vec::with_capacity(text.len() / 2);
    for i in (0..text.len()).step_by(2) {
        bytes.push(Value::from(
            u8::from_str_radix(&text[i..i + 2], 16).map_err(|_| OpenAiError::InvalidResponse)?,
        ));
    }
    Ok(Value::Array(bytes))
}
#[derive(Default)]
struct Dictionaries {
    bytes: Vec<String>,
    tasks: Vec<Value>,
}
impl Dictionaries {
    fn pack(&mut self, value: &Value, tasks: bool) -> Result<Value, OpenAiError> {
        if tasks && keys(value, &TASK_KEYS) {
            let index = if let Some(i) = self.tasks.iter().position(|v| v == value) {
                i
            } else {
                if self.tasks.len() == MAX_TASKS {
                    return Err(OpenAiError::Capacity);
                }
                self.tasks.push(value.clone());
                self.tasks.len() - 1
            };
            return Ok(json!({"$t":index}));
        }
        match value {
            Value::Array(values) => {
                if let Some(bytes) = hex(values) {
                    let index = if let Some(i) = self.bytes.iter().position(|v| *v == bytes) {
                        i
                    } else {
                        if self.bytes.len() == MAX_ARRAYS {
                            return Err(OpenAiError::Capacity);
                        }
                        self.bytes.push(bytes);
                        self.bytes.len() - 1
                    };
                    Ok(json!({"$b":index}))
                } else {
                    values
                        .iter()
                        .map(|v| self.pack(v, tasks))
                        .collect::<Result<Vec<_>, _>>()
                        .map(Value::Array)
                }
            }
            Value::Object(values) => values
                .iter()
                .map(|(k, v)| Ok((k.clone(), self.pack(v, tasks)?)))
                .collect::<Result<serde_json::Map<_, _>, _>>()
                .map(Value::Object),
            _ => Ok(value.clone()),
        }
    }
}
fn size(value: &impl serde::Serialize) -> Result<usize, OpenAiError> {
    serde_json::to_vec(value)
        .map(|v| v.len())
        .map_err(OpenAiError::Json)
}
struct ExpansionBudget {
    remaining: usize,
}
impl ExpansionBudget {
    fn new() -> Self {
        Self {
            remaining: crate::MAX_CONTEXT_BYTES,
        }
    }
    fn take(&mut self, bytes: usize) -> Result<(), OpenAiError> {
        self.remaining = self
            .remaining
            .checked_sub(bytes)
            .ok_or(OpenAiError::Capacity)?;
        Ok(())
    }
}
fn unpack(
    value: &Value,
    bytes: &[Value],
    tasks: &[Value],
    allow_tasks: bool,
    budget: &mut ExpansionBudget,
) -> Result<Value, OpenAiError> {
    if let Some(object) = value.as_object() {
        for (tag, values) in [("$b", bytes), ("$t", tasks)] {
            if object.contains_key(tag) {
                if object.len() != 1 || (tag == "$t" && !allow_tasks) {
                    return Err(OpenAiError::InvalidResponse);
                }
                let index = value[tag]
                    .as_u64()
                    .and_then(|i| usize::try_from(i).ok())
                    .ok_or(OpenAiError::InvalidResponse)?;
                let selected = values.get(index).ok_or(OpenAiError::InvalidResponse)?;
                budget.take(size(selected)?)?;
                return Ok(selected.clone());
            }
        }
        budget.take(2 + object.len().saturating_sub(1))?;
        object
            .iter()
            .map(|(k, v)| {
                budget.take(size(k)? + 1)?;
                Ok((k.clone(), unpack(v, bytes, tasks, allow_tasks, budget)?))
            })
            .collect::<Result<serde_json::Map<_, _>, _>>()
            .map(Value::Object)
    } else if let Some(array) = value.as_array() {
        budget.take(2 + array.len().saturating_sub(1))?;
        array
            .iter()
            .map(|v| unpack(v, bytes, tasks, allow_tasks, budget))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array)
    } else {
        budget.take(size(value)?)?;
        Ok(value.clone())
    }
}
/// Canonical bounded round trip; raw source document strings remain byte-for-byte strings.
pub(super) fn expand(value: &Value) -> Result<Value, OpenAiError> {
    if size(value)? > crate::MAX_CONTEXT_BYTES {
        return Err(OpenAiError::Capacity);
    }
    if !keys(
        value,
        &[
            "context_projection",
            "historical_only",
            "execution_authority",
            "encoding",
            "byte_arrays",
            "task_identities",
            "original_projection_sha256",
            "value",
        ],
    ) || value["context_projection"] != "learning-context-lossless-v2"
        || value["historical_only"] != true
        || value["execution_authority"] != false
        || value["encoding"]
            != json!({"$b":"byte_arrays","$t":"task_identities","bytes":"lowercase-hex"})
    {
        return Err(OpenAiError::InvalidResponse);
    }
    let arrays = value["byte_arrays"]
        .as_array()
        .filter(|a| a.len() <= MAX_ARRAYS)
        .ok_or(OpenAiError::Capacity)?;
    let mut bytes = Vec::with_capacity(arrays.len());
    for item in arrays {
        let b = unhex(item.as_str().ok_or(OpenAiError::InvalidResponse)?)?;
        if bytes.contains(&b) {
            return Err(OpenAiError::InvalidResponse);
        }
        bytes.push(b);
    }
    let raw_tasks = value["task_identities"]
        .as_array()
        .filter(|a| a.len() <= MAX_TASKS)
        .ok_or(OpenAiError::Capacity)?;
    let mut tasks = Vec::with_capacity(raw_tasks.len());
    for item in raw_tasks {
        let task = unpack(item, &bytes, &[], false, &mut ExpansionBudget::new())?;
        if !keys(&task, &TASK_KEYS) || tasks.contains(&task) {
            return Err(OpenAiError::InvalidResponse);
        }
        tasks.push(task);
    }
    let original = unpack(
        &value["value"],
        &bytes,
        &tasks,
        true,
        &mut ExpansionBudget::new(),
    )?;
    if reserved(&original)
        || super::digest(&original)? != value["original_projection_sha256"]
        || encode(&original)? != *value
    {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok(original)
}
fn encode(original: &Value) -> Result<Value, OpenAiError> {
    let mut dictionaries = Dictionaries::default();
    let value = dictionaries.pack(original, true)?;
    let mut tasks = Vec::with_capacity(dictionaries.tasks.len());
    // Task dictionary values cannot reference another task (no recursion/cycles).
    for task in dictionaries.tasks.clone() {
        tasks.push(dictionaries.pack(&task, false)?);
    }
    let packed = json!({"context_projection":"learning-context-lossless-v2","historical_only":true,"execution_authority":false,
        "encoding":{"$b":"byte_arrays","$t":"task_identities","bytes":"lowercase-hex"},"byte_arrays":dictionaries.bytes,"task_identities":tasks,
        "original_projection_sha256":super::digest(original)?,"value":value});
    Ok(packed)
}
pub(super) fn compact(original: &Value) -> Result<Value, OpenAiError> {
    let original_size = size(original)?;
    if original_size > crate::MAX_CONTEXT_BYTES {
        return Err(OpenAiError::Capacity);
    }
    if reserved(original) {
        return Ok(original.clone());
    }
    let packed = encode(original)?;
    if size(&packed)? >= original_size {
        return Ok(original.clone());
    }
    if expand(&packed)? != *original {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok(packed)
}
