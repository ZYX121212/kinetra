//! Lossless finite Context JSON representation, never a live state reconstruction.
use super::ContextFeedbackError as Error;
use serde_json::{Value, json};
const ENCODING: &str = "kinetra-context-json-v2";
const MAX_CLOCKS: usize = 128;
const MAX_DEPTH: usize = 32;

pub(super) fn pack(value: &Value) -> Result<Value, Error> {
    pack_versioned(value, false)
}
pub(super) fn pack_world(value: &Value) -> Result<Value, Error> {
    pack_versioned(value, true)
}
fn pack_versioned(value: &Value, binary_world: bool) -> Result<Value, Error> {
    bounded(value)?;
    let mut clocks = Vec::new();
    let body = compress(value, None, &mut clocks, 0, binary_world)?;
    let packet = json!({"encoding":ENCODING,"clocks":clocks,"body":body});
    bounded(&packet)?;
    if unpack(&packet)? != *value {
        return Err(Error::Shape);
    }
    Ok(packet)
}
pub(super) fn unpack(value: &Value) -> Result<Value, Error> {
    bounded(value)?;
    if value.get("encoding").is_none() {
        return Ok(value.clone());
    }
    if value["encoding"] != ENCODING || value.as_object().is_none_or(|o| o.len() != 3) {
        return Err(Error::Shape);
    }
    let clocks = value["clocks"]
        .as_array()
        .filter(|v| v.len() <= MAX_CLOCKS)
        .ok_or(Error::Shape)?;
    for clock in clocks {
        if clock.as_object().is_none_or(|o| o.len() != 2)
            || clock["kind"].as_u64().is_none_or(|n| n > 3)
            || decode_bytes(&clock["epoch"])?.len() != 16
        {
            return Err(Error::Shape);
        }
    }
    let body = value.get("body").ok_or(Error::Shape)?;
    let restored = expand(body, clocks, 0)?;
    bounded(&restored)?;
    Ok(restored)
}
fn bounded(value: &Value) -> Result<(), Error> {
    let mut pending = vec![(value, 0)];
    let mut cost = 0_usize;
    while let Some((v, depth)) = pending.pop() {
        if depth > MAX_DEPTH {
            return Err(Error::Capacity);
        }
        cost = cost.checked_add(1).ok_or(Error::Capacity)?;
        match v {
            Value::String(s) => cost = cost.checked_add(s.len()).ok_or(Error::Capacity)?,
            Value::Array(a) => {
                if a.len() > crate::MAX_CONTEXT_BYTES {
                    return Err(Error::Capacity);
                }
                pending.extend(a.iter().map(|v| (v, depth + 1)));
            }
            Value::Object(o) => {
                if o.len() > crate::MAX_CONTEXT_BYTES {
                    return Err(Error::Capacity);
                }
                for (key, v) in o {
                    cost = cost.checked_add(key.len()).ok_or(Error::Capacity)?;
                    pending.push((v, depth + 1));
                }
            }
            _ => {}
        }
        if cost > crate::MAX_CONTEXT_BYTES || pending.len() > crate::MAX_CONTEXT_BYTES {
            return Err(Error::Capacity);
        }
    }
    if serde_json::to_vec(value).map_err(Error::Json)?.len() > crate::MAX_CONTEXT_BYTES {
        return Err(Error::Capacity);
    }
    Ok(())
}

fn bytes(value: &Value) -> Option<Vec<u8>> {
    value
        .as_array()?
        .iter()
        .map(|v| u8::try_from(v.as_u64()?).ok())
        .collect()
}
fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .flat_map(|b| {
            let digits = b"0123456789abcdef";
            [
                char::from(digits[usize::from(b >> 4)]),
                char::from(digits[usize::from(b & 15)]),
            ]
        })
        .collect()
}
fn decode_bytes(value: &Value) -> Result<Vec<u8>, Error> {
    let encoded = value.as_str().ok_or(Error::Shape)?.as_bytes();
    if encoded.len() > crate::MAX_CONTEXT_BYTES
        || !encoded.len().is_multiple_of(2)
        || !encoded
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
    {
        return Err(Error::Shape);
    }
    Ok(encoded
        .chunks_exact(2)
        .map(|p| {
            let d = |b| if b <= b'9' { b - b'0' } else { b - b'a' + 10 };
            d(p[0]) * 16 + d(p[1])
        })
        .collect())
}
fn binary_field(key: Option<&str>, length: usize) -> bool {
    matches!(key, Some("declaration" | "observation"))
        || (matches!(length, 16 | 32)
            && matches!(
                key,
                Some(
                    "id" | "epoch"
                        | "cause"
                        | "source"
                        | "digest"
                        | "principal"
                        | "robot"
                        | "control_frame"
                        | "frame"
                        | "task"
                        | "session"
                        | "execution"
                        | "permit"
                        | "capability"
                        | "child"
                        | "decision"
                        | "plan"
                        | "invocation"
                        | "device"
                )
            ))
}
fn compress(
    value: &Value,
    key: Option<&str>,
    clocks: &mut Vec<Value>,
    depth: usize,
    binary_world: bool,
) -> Result<Value, Error> {
    if depth > MAX_DEPTH {
        return Err(Error::Capacity);
    }
    if let Some(object) = value.as_object() {
        if object.keys().any(|k| k.starts_with('$')) {
            return Err(Error::Shape);
        }
        if object.len() == 3
            && object.contains_key("epoch")
            && object.contains_key("kind")
            && object.contains_key("nanos")
        {
            let epoch = bytes(&object["epoch"])
                .filter(|v| v.len() == 16)
                .ok_or(Error::Shape)?;
            let kind = object["kind"]
                .as_u64()
                .filter(|n| *n <= 3)
                .ok_or(Error::Shape)?;
            let nanos = object["nanos"].as_u64().ok_or(Error::Shape)?;
            let clock = json!({"kind":kind,"epoch":hex(&epoch)});
            let index = if let Some(index) = clocks.iter().position(|c| c == &clock) {
                index
            } else {
                if clocks.len() == MAX_CLOCKS {
                    return Err(Error::Capacity);
                }
                clocks.push(clock);
                clocks.len() - 1
            };
            return Ok(json!({"$time":[index,nanos]}));
        }
        let mut result = serde_json::Map::new();
        for (key, item) in object {
            result.insert(
                key.clone(),
                compress(item, Some(key), clocks, depth + 1, binary_world)?,
            );
        }
        return Ok(Value::Object(result));
    }
    if let Some(array) = value.as_array() {
        if binary_field(key, array.len())
            && let Some(raw) = bytes(value)
        {
            return Ok(json!({"$bytes":hex(&raw)}));
        }
        return Ok(Value::Array(
            array
                .iter()
                .map(|v| {
                    compress(
                        v,
                        if binary_world && key == Some("world") {
                            Some("observation")
                        } else {
                            None
                        },
                        clocks,
                        depth + 1,
                        binary_world,
                    )
                })
                .collect::<Result<_, _>>()?,
        ));
    }
    Ok(value.clone())
}
fn expand(value: &Value, clocks: &[Value], depth: usize) -> Result<Value, Error> {
    if depth > MAX_DEPTH {
        return Err(Error::Capacity);
    }
    if let Some(object) = value.as_object() {
        if let Some(encoded) = object.get("$bytes") {
            if object.len() != 1 {
                return Err(Error::Shape);
            }
            return Ok(json!(decode_bytes(encoded)?));
        }
        if let Some(encoded) = object.get("$time") {
            if object.len() != 1 {
                return Err(Error::Shape);
            }
            let pair = encoded
                .as_array()
                .filter(|v| v.len() == 2)
                .ok_or(Error::Shape)?;
            let index =
                usize::try_from(pair[0].as_u64().ok_or(Error::Shape)?).map_err(|_| Error::Shape)?;
            let clock = clocks.get(index).ok_or(Error::Shape)?;
            let nanos = pair[1].as_u64().ok_or(Error::Shape)?;
            return Ok(
                json!({"kind":clock["kind"],"epoch":decode_bytes(&clock["epoch"])?,"nanos":nanos}),
            );
        }
        if object.keys().any(|k| k.starts_with('$')) {
            return Err(Error::Shape);
        }
        let mut result = serde_json::Map::new();
        for (key, item) in object {
            result.insert(key.clone(), expand(item, clocks, depth + 1)?);
        }
        return Ok(Value::Object(result));
    }
    if let Some(array) = value.as_array() {
        return Ok(Value::Array(
            array
                .iter()
                .map(|v| expand(v, clocks, depth + 1))
                .collect::<Result<_, _>>()?,
        ));
    }
    Ok(value.clone())
}
