//! Lossless dictionary representation of the existing closed Context DTO, bounded both ways.
use super::{ContextArchiveError as Error, MAX_CONTEXT_BODY_BYTES, codec};
use kinetra_core::ContextPacket;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
const MAX_KEYS: usize = 256;
const MAX_KEY_BYTES: usize = 64;
const MAX_DEPTH: usize = 32;
const MAX_ATOMS: usize = 256;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Compact {
    atoms: Vec<Value>,
    keys: Vec<String>,
    packet: Value,
}
fn canonical(value: &impl Serialize) -> Result<Vec<u8>, Error> {
    let mut value = serde_json::to_value(value)?;
    value.sort_all_objects();
    Ok(serde_json::to_vec(&value)?)
}
struct Budget(usize);
impl Budget {
    fn take(&mut self, n: usize) -> Result<(), Error> {
        self.0 = self.0.checked_sub(n).ok_or(Error::Capacity)?;
        Ok(())
    }
}
fn depth(n: usize) -> Result<(), Error> {
    if n > MAX_DEPTH {
        Err(Error::Capacity)
    } else {
        Ok(())
    }
}
fn collect(value: &Value, keys: &mut BTreeSet<String>, n: usize) -> Result<(), Error> {
    depth(n)?;
    match value {
        Value::Object(values) => {
            for (key, value) in values {
                if key.len() > MAX_KEY_BYTES {
                    return Err(Error::Capacity);
                }
                keys.insert(key.clone());
                if keys.len() > MAX_KEYS {
                    return Err(Error::Capacity);
                }
                collect(value, keys, n + 1)?;
            }
        }
        Value::Array(values) => {
            for value in values {
                collect(value, keys, n + 1)?;
            }
        }
        _ => {}
    }
    Ok(())
}
fn byte_array(values: &[Value]) -> Option<String> {
    use std::fmt::Write as _;
    if values.len() < 4 {
        return None;
    }
    let mut hex = String::with_capacity(values.len() * 2);
    for value in values {
        let byte = u8::try_from(value.as_u64()?).ok()?;
        write!(&mut hex, "{byte:02x}").ok()?;
    }
    Some(hex)
}
fn pack(value: Value, keys: &[String], n: usize) -> Result<Value, Error> {
    depth(n)?;
    match value {
        Value::Object(values) => {
            let mut packed = Map::new();
            for (key, value) in values {
                let index = keys.binary_search(&key).map_err(|_| Error::Invalid)?;
                packed.insert(index.to_string(), pack(value, keys, n + 1)?);
            }
            Ok(Value::Object(packed))
        }
        Value::Array(values) => {
            if let Some(hex) = byte_array(&values) {
                let packed = serde_json::json!({"$":hex});
                if canonical(&packed)?.len() < canonical(&values)?.len() {
                    return Ok(packed);
                }
            }
            values
                .into_iter()
                .map(|v| pack(v, keys, n + 1))
                .collect::<Result<Vec<_>, _>>()
                .map(Value::Array)
        }
        scalar => Ok(scalar),
    }
}
fn nibble(byte: u8) -> Result<u8, Error> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        _ => Err(Error::Invalid),
    }
}
fn unpack_bytes(value: Value, budget: &mut Budget) -> Result<Value, Error> {
    let Value::String(hex) = value else {
        return Err(Error::Invalid);
    };
    if hex.len() % 2 != 0 {
        return Err(Error::Invalid);
    }
    let length = hex.len() / 2;
    budget.take(2 + length.saturating_sub(1))?;
    let mut values = Vec::with_capacity(length);
    for pair in hex.as_bytes().chunks_exact(2) {
        let byte = nibble(pair[0])? * 16 + nibble(pair[1])?;
        budget.take(if byte >= 100 {
            3
        } else if byte >= 10 {
            2
        } else {
            1
        })?;
        values.push(Value::from(byte));
    }
    Ok(Value::Array(values))
}
fn unpack(value: Value, keys: &[String], budget: &mut Budget, n: usize) -> Result<Value, Error> {
    depth(n)?;
    match value {
        Value::Object(mut values) => {
            if values.len() == 1 && values.contains_key("@") {
                return Ok(Value::Object(values));
            }
            if values.len() == 1 && values.contains_key("$") {
                return unpack_bytes(values.remove("$").ok_or(Error::Invalid)?, budget);
            }
            budget.take(2 + values.len().saturating_sub(1))?;
            let mut expanded = Map::new();
            for (index, value) in values {
                let index: usize = index.parse().map_err(|_| Error::Invalid)?;
                let key = keys.get(index).ok_or(Error::Invalid)?;
                budget.take(canonical(key)?.len() + 1)?;
                if expanded
                    .insert(key.clone(), unpack(value, keys, budget, n + 1)?)
                    .is_some()
                {
                    return Err(Error::Invalid);
                }
            }
            Ok(Value::Object(expanded))
        }
        Value::Array(values) => {
            budget.take(2 + values.len().saturating_sub(1))?;
            values
                .into_iter()
                .map(|v| unpack(v, keys, budget, n + 1))
                .collect::<Result<Vec<_>, _>>()
                .map(Value::Array)
        }
        scalar => {
            budget.take(canonical(&scalar)?.len())?;
            Ok(scalar)
        }
    }
}
fn count_atoms(
    value: &Value,
    counts: &mut BTreeMap<Vec<u8>, usize>,
    n: usize,
) -> Result<(), Error> {
    depth(n)?;
    if matches!(value, Value::Object(_) | Value::Array(_) | Value::String(_)) {
        let bytes = canonical(value)?;
        if bytes.len() >= 32 {
            *counts.entry(bytes).or_default() += 1;
        }
    }
    match value {
        Value::Object(values) => {
            for value in values.values() {
                count_atoms(value, counts, n + 1)?;
            }
        }
        Value::Array(values) => {
            for value in values {
                count_atoms(value, counts, n + 1)?;
            }
        }
        _ => {}
    }
    Ok(())
}
fn pack_atoms(
    value: &Value,
    atoms: &[Vec<u8>],
    used: &mut BTreeSet<usize>,
    n: usize,
) -> Result<Value, Error> {
    depth(n)?;
    if matches!(value, Value::Object(_) | Value::Array(_) | Value::String(_)) {
        if let Ok(index) = atoms.binary_search(&canonical(value)?) {
            used.insert(index);
            return Ok(serde_json::json!({"@":index}));
        }
    }
    match value {
        Value::Object(values) => values
            .iter()
            .map(|(k, v)| Ok((k.clone(), pack_atoms(v, atoms, used, n + 1)?)))
            .collect::<Result<Map<_, _>, Error>>()
            .map(Value::Object),
        Value::Array(values) => values
            .iter()
            .map(|v| pack_atoms(v, atoms, used, n + 1))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array),
        _ => Ok(value.clone()),
    }
}
fn restore_atoms(
    value: Value,
    atoms: &[Value],
    budget: &mut Budget,
    n: usize,
) -> Result<Value, Error> {
    depth(n)?;
    match value {
        Value::Object(mut values) if values.len() == 1 && values.contains_key("@") => {
            let index = values
                .remove("@")
                .and_then(|v| v.as_u64())
                .and_then(|v| usize::try_from(v).ok())
                .ok_or(Error::Invalid)?;
            let atom = atoms.get(index).ok_or(Error::Invalid)?.clone();
            // Atom definitions never contain references; no cycles or deferred expansion.
            restore_atoms(atom, &[], budget, n + 1)
        }
        Value::Object(values) => {
            budget.take(2 + values.len().saturating_sub(1))?;
            let mut result = Map::new();
            for (key, value) in values {
                budget.take(canonical(&key)?.len() + 1)?;
                result.insert(key, restore_atoms(value, atoms, budget, n + 1)?);
            }
            Ok(Value::Object(result))
        }
        Value::Array(values) => {
            budget.take(2 + values.len().saturating_sub(1))?;
            values
                .into_iter()
                .map(|v| restore_atoms(v, atoms, budget, n + 1))
                .collect::<Result<Vec<_>, _>>()
                .map(Value::Array)
        }
        scalar => {
            budget.take(canonical(&scalar)?.len())?;
            Ok(scalar)
        }
    }
}
pub(super) fn encode(packet: &ContextPacket) -> Result<Vec<u8>, Error> {
    let original = codec::encode(packet)?;
    let value = serde_json::from_slice(&original)?;
    let mut keys = BTreeSet::new();
    collect(&value, &mut keys, 0)?;
    // Reserved reference marker is a format token, not an original domain field.
    if keys.len() == MAX_KEYS {
        return Err(Error::Capacity);
    }
    keys.insert("@".into());
    let keys = keys.into_iter().collect::<Vec<_>>();
    let mut counts = BTreeMap::new();
    count_atoms(&value, &mut counts, 0)?;
    let candidates = counts
        .into_iter()
        .filter_map(|(v, n)| (n > 1).then_some(v))
        .collect::<Vec<_>>();
    let mut used = BTreeSet::new();
    pack_atoms(&value, &candidates, &mut used, 0)?;
    let atoms = used
        .into_iter()
        .map(|i| candidates[i].clone())
        .collect::<Vec<_>>();
    if atoms.len() > MAX_ATOMS {
        return Err(Error::Capacity);
    }
    let shared = pack_atoms(&value, &atoms, &mut BTreeSet::new(), 0)?;
    let definitions = atoms
        .iter()
        .map(|v| pack(serde_json::from_slice(v)?, &keys, 0))
        .collect::<Result<Vec<_>, Error>>()?;
    // Reference objects must keep their reserved marker, so apply field packing first
    // to each non-reference subtree while preserving reference tokens.
    let tree = pack_shared(shared, &keys, 0)?;
    let bytes = canonical(&Compact {
        atoms: definitions,
        keys,
        packet: tree,
    })?;
    if bytes.len() > MAX_CONTEXT_BODY_BYTES {
        return Err(Error::Capacity);
    }
    Ok(bytes)
}
fn pack_shared(value: Value, keys: &[String], n: usize) -> Result<Value, Error> {
    depth(n)?;
    match value {
        Value::Object(values) if values.len() == 1 && values.contains_key("@") => {
            Ok(Value::Object(values))
        }
        Value::Object(values) => {
            let mut result = Map::new();
            for (key, value) in values {
                let index = keys.binary_search(&key).map_err(|_| Error::Invalid)?;
                result.insert(index.to_string(), pack_shared(value, keys, n + 1)?);
            }
            Ok(Value::Object(result))
        }
        Value::Array(values) => {
            if let Some(hex) = byte_array(&values) {
                let tagged = serde_json::json!({"$":hex});
                if canonical(&tagged)?.len() < canonical(&values)?.len() {
                    return Ok(tagged);
                }
            }
            values
                .into_iter()
                .map(|v| pack_shared(v, keys, n + 1))
                .collect::<Result<Vec<_>, _>>()
                .map(Value::Array)
        }
        scalar => Ok(scalar),
    }
}
pub(super) fn decode(bytes: &[u8]) -> Result<ContextPacket, Error> {
    if bytes.len() > MAX_CONTEXT_BODY_BYTES {
        return Err(Error::Capacity);
    }
    let compact: Compact = serde_json::from_slice(bytes)?;
    if canonical(&compact)? != bytes {
        return Err(Error::Noncanonical);
    }
    if compact.atoms.len() > MAX_ATOMS
        || compact.keys.len() > MAX_KEYS
        || compact.keys.iter().any(|k| k.len() > MAX_KEY_BYTES)
        || compact.keys.windows(2).any(|w| w[0] >= w[1])
    {
        return Err(Error::Invalid);
    }
    let mut budget = Budget(MAX_CONTEXT_BODY_BYTES);
    let mut definitions_budget = Budget(MAX_CONTEXT_BODY_BYTES);
    let definitions = compact
        .atoms
        .into_iter()
        .map(|v| unpack(v, &compact.keys, &mut definitions_budget, 0))
        .collect::<Result<Vec<_>, _>>()?;
    let dictionary_tree = unpack(compact.packet, &compact.keys, &mut budget, 0)?;
    let expanded = restore_atoms(
        dictionary_tree,
        &definitions,
        &mut Budget(MAX_CONTEXT_BODY_BYTES),
        0,
    )?;
    let original = canonical(&expanded)?;
    let packet = codec::decode(&original)?;
    if encode(&packet)? != bytes {
        return Err(Error::Noncanonical);
    }
    Ok(packet)
}
