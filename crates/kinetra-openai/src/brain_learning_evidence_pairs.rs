//! Lossless bounded field-pair references for historical model evidence.
use super::{ContentPart, Message, OpenAiError, Value, json};
use runifold::model::ModelRequest;
use std::collections::BTreeMap;
const KEY: &str = "field_pairs";
const REF: &str = "$p";
const PREFIX: &str = "$literal_json_prefix";
const LIMIT: usize = 64;
const SLICE: &str = "$json_slice";
const RANGE_FORMAT: &str = "$p uses field_pairs.pairs. $json_slice:[offset,bytes] slices {\"complete_source_in_worker\":false,\"document\":{\"content\": plus JSON-escaped literal message3. Source bytes stay original.";
const FORMAT: &str = "$p injects indexed field_pairs.pairs. $literal_json_prefix:N is first N UTF-8 bytes of {\"complete_source_in_worker\":false,\"document\":{\"content\": followed by JSON-escaped literal message3.";
fn frame(messages: &[Message]) -> Result<Value, OpenAiError> {
    let [ContentPart::Text { text }] = messages
        .get(2)
        .ok_or(OpenAiError::InvalidResponse)?
        .content
        .as_slice()
    else {
        return Err(OpenAiError::InvalidResponse);
    };
    super::exact_evidence_value(text)
}
fn put(messages: &mut [Message], value: &Value) -> Result<(), OpenAiError> {
    let [ContentPart::Text { text }] = messages
        .get_mut(2)
        .ok_or(OpenAiError::InvalidResponse)?
        .content
        .as_mut_slice()
    else {
        return Err(OpenAiError::InvalidResponse);
    };
    *text = value.to_string();
    Ok(())
}
fn prefix(messages: &[Message], bytes: usize) -> Option<String> {
    if bytes == 0 || bytes > 4096 {
        return None;
    }
    let [ContentPart::Text { text }] = messages.get(3)?.content.as_slice() else {
        return None;
    };
    if text.is_empty() || text.len() > 2048 {
        return None;
    }
    let encoded = format!(
        "{{\"complete_source_in_worker\":false,\"document\":{{\"content\":{}",
        serde_json::to_string(text).ok()?
    );
    encoded.get(..bytes).map(str::to_owned)
}
fn evidence_prefixes(
    value: &mut Value,
    messages: &[Message],
    restore: bool,
) -> Result<(), OpenAiError> {
    for e in value["entries"]
        .as_array_mut()
        .ok_or(OpenAiError::InvalidResponse)?
    {
        if e["proposed_function"] != "read_evidence" || e["result"]["available"] != true {
            continue;
        }
        let Some(v) = e.pointer_mut("/result/worker_reply/evidence/content_utf8") else {
            continue;
        };
        if restore {
            if v.is_string() {
                continue;
            }
            crate::learning_context_feedback::keys(v, &[PREFIX])
                .map_err(|_| OpenAiError::InvalidResponse)?;
            let n = v[PREFIX]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or(OpenAiError::InvalidResponse)?;
            *v = json!(prefix(messages, n).ok_or(OpenAiError::InvalidResponse)?);
        } else if let Some(text) = v.as_str().filter(|t| t.len() >= 256)
            && prefix(messages, text.len()).as_deref() == Some(text)
        {
            *v = json!({PREFIX:text.len()});
        }
    }
    Ok(())
}
fn literal_range(messages: &[Message], offset: usize, bytes: usize) -> Option<String> {
    if bytes == 0 || bytes > 4096 || offset > 4096 {
        return None;
    }
    let [ContentPart::Text { text }] = messages.get(3)?.content.as_slice() else {
        return None;
    };
    if text.is_empty() || text.len() > 2048 {
        return None;
    }
    let encoded = format!(
        "{{\"complete_source_in_worker\":false,\"document\":{{\"content\":{}",
        serde_json::to_string(text).ok()?
    );
    encoded
        .get(offset..offset.checked_add(bytes)?)
        .map(str::to_owned)
}
fn evidence_ranges(
    value: &mut Value,
    messages: &[Message],
    restore: bool,
) -> Result<(), OpenAiError> {
    for e in value["entries"]
        .as_array_mut()
        .ok_or(OpenAiError::InvalidResponse)?
    {
        if e["proposed_function"] != "read_evidence" || e["result"]["available"] != true {
            continue;
        }
        let offset = e["proposed_arguments"]["offset"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok());
        let Some(v) = e.pointer_mut("/result/worker_reply/evidence/content_utf8") else {
            continue;
        };
        if restore {
            if v.is_string() {
                continue;
            }
            crate::learning_context_feedback::keys(v, &[SLICE])
                .map_err(|_| OpenAiError::InvalidResponse)?;
            let a = v[SLICE]
                .as_array()
                .filter(|a| a.len() == 2)
                .ok_or(OpenAiError::InvalidResponse)?;
            let numbers = a
                .iter()
                .map(|n| {
                    n.as_u64()
                        .and_then(|n| usize::try_from(n).ok())
                        .ok_or(OpenAiError::InvalidResponse)
                })
                .collect::<Result<Vec<_>, _>>()?;
            let [start, bytes] = numbers.as_slice() else {
                return Err(OpenAiError::InvalidResponse);
            };
            if offset != Some(*start) {
                return Err(OpenAiError::InvalidResponse);
            }
            *v =
                json!(literal_range(messages, *start, *bytes).ok_or(OpenAiError::InvalidResponse)?);
        } else if let Some(text) = v.as_str().filter(|s| s.len() >= 256)
            && let Some(offset) = offset
            && literal_range(messages, offset, text.len()).as_deref() == Some(text)
        {
            *v = json!({SLICE:[offset,text.len()]});
        }
    }
    Ok(())
}

fn gather(
    value: &Value,
    pairs: &mut BTreeMap<String, (Value, usize)>,
    depth: usize,
) -> Result<(), OpenAiError> {
    if depth > 64 {
        return Err(OpenAiError::Capacity);
    }
    if let Some(o) = value.as_object() {
        if o.contains_key(REF) || o.contains_key(KEY) {
            return Err(OpenAiError::InvalidResponse);
        }
        for (k, v) in o {
            let pair = json!([k, v]);
            let s = pair.to_string();
            if s.len() <= 4096 {
                if !pairs.contains_key(&s) && pairs.len() >= 2048 {
                    return Err(OpenAiError::Capacity);
                }
                pairs.entry(s).or_insert((pair, 0)).1 += 1;
            }
            gather(v, pairs, depth + 1)?;
        }
    } else if let Some(a) = value.as_array() {
        for v in a {
            gather(v, pairs, depth + 1)?;
        }
    }
    Ok(())
}
fn encode(
    value: &Value,
    pairs: &[Value],
    used: &mut [usize],
    depth: usize,
) -> Result<Value, OpenAiError> {
    if depth > 64 {
        return Err(OpenAiError::Capacity);
    }
    if let Some(o) = value.as_object() {
        let mut out = serde_json::Map::new();
        let mut refs = Vec::new();
        for (k, v) in o {
            if let Some(i) = pairs.iter().position(|p| p == &json!([k, v])) {
                used[i] += 1;
                refs.push(i);
            } else {
                out.insert(k.clone(), encode(v, pairs, used, depth + 1)?);
            }
        }
        if !refs.is_empty() {
            out.insert(REF.into(), json!(refs));
        }
        Ok(Value::Object(out))
    } else if let Some(a) = value.as_array() {
        a.iter()
            .map(|v| encode(v, pairs, used, depth + 1))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array)
    } else {
        Ok(value.clone())
    }
}
fn decode(value: &mut Value, pairs: &[Value], depth: usize) -> Result<(), OpenAiError> {
    if depth > 64 {
        return Err(OpenAiError::Capacity);
    }
    if let Some(o) = value.as_object_mut() {
        for v in o.values_mut() {
            decode(v, pairs, depth + 1)?;
        }
        if let Some(refs) = o.remove(REF) {
            let refs = refs
                .as_array()
                .filter(|a| !a.is_empty() && a.len() <= LIMIT)
                .ok_or(OpenAiError::InvalidResponse)?;
            let mut seen = Vec::new();
            for n in refs {
                let i = n
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or(OpenAiError::InvalidResponse)?;
                if seen.contains(&i) {
                    return Err(OpenAiError::InvalidResponse);
                }
                seen.push(i);
                let p = pairs
                    .get(i)
                    .and_then(Value::as_array)
                    .filter(|a| a.len() == 2)
                    .ok_or(OpenAiError::InvalidResponse)?;
                let k = p[0]
                    .as_str()
                    .filter(|k| *k != REF && *k != KEY)
                    .ok_or(OpenAiError::InvalidResponse)?;
                if o.insert(k.into(), p[1].clone()).is_some() {
                    return Err(OpenAiError::InvalidResponse);
                }
            }
        }
    } else if let Some(a) = value.as_array_mut() {
        for v in a {
            decode(v, pairs, depth + 1)?;
        }
    }
    Ok(())
}
pub(super) fn restore(messages: &[Message]) -> Result<Vec<Message>, OpenAiError> {
    if messages.len() < 3 {
        return Ok(messages.to_vec());
    }
    let mut value = frame(messages)?;
    let bytes_restored = super::byte_table::restore_frame(&mut value)?;
    let Some(marker) = value.get(KEY).cloned() else {
        let mut out = messages.to_vec();
        if bytes_restored {
            put(&mut out, &value)?;
        }
        return Ok(out);
    };
    crate::learning_context_feedback::keys(
        &marker,
        &["version", "pairs", "original_frame_sha256", "format"],
    )
    .map_err(|_| OpenAiError::InvalidResponse)?;
    let ranges = marker["version"] == 2 && marker["format"] == RANGE_FORMAT;
    if !ranges && (marker["version"] != 1 || marker["format"] != FORMAT) {
        return Err(OpenAiError::InvalidResponse);
    }
    let pairs = marker["pairs"]
        .as_array()
        .filter(|a| a.len() <= LIMIT)
        .ok_or(OpenAiError::InvalidResponse)?;
    let mut seen = Vec::new();
    for p in pairs {
        let a = p
            .as_array()
            .filter(|a| a.len() == 2)
            .ok_or(OpenAiError::InvalidResponse)?;
        if !a[0].is_string() || p.to_string().len() > 4096 || seen.contains(p) {
            return Err(OpenAiError::InvalidResponse);
        }
        seen.push(p.clone());
    }
    value
        .as_object_mut()
        .ok_or(OpenAiError::InvalidResponse)?
        .remove(KEY);
    decode(&mut value, pairs, 0)?;
    if ranges {
        evidence_ranges(&mut value, messages, true)?;
    } else {
        evidence_prefixes(&mut value, messages, true)?;
    }
    if json!(super::learning_window::digest(&value)?) != marker["original_frame_sha256"] {
        return Err(OpenAiError::InvalidResponse);
    }
    let mut out = messages.to_vec();
    put(&mut out, &value)?;
    Ok(out)
}
pub(super) fn project(
    out: Vec<Message>,
    manifest: Value,
) -> Result<(Vec<Message>, Value), OpenAiError> {
    project_with_ranges(out, manifest, false)
}
pub(super) fn project_ranges(
    out: Vec<Message>,
    manifest: Value,
) -> Result<(Vec<Message>, Value), OpenAiError> {
    project_with_ranges(out, manifest, true)
}
fn project_with_ranges(
    mut out: Vec<Message>,
    mut manifest: Value,
    ranges: bool,
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let original = frame(&out)?;
    let digest = super::learning_window::digest(&original)?;
    let mut value = original.clone();
    if ranges {
        evidence_ranges(&mut value, &out, false)?;
    } else {
        evidence_prefixes(&mut value, &out, false)?;
    }
    let mut counts = BTreeMap::new();
    gather(&value, &mut counts, 0)?;
    let mut pairs = counts
        .into_iter()
        .filter(|(s, (_, n))| *n >= 2 && s.len().saturating_sub(7) * n > s.len() + 12)
        .take(LIMIT)
        .map(|(_, (v, _))| v)
        .collect::<Vec<_>>();
    let mut packed;
    // Each nonterminal pass strictly removes pairs: at most LIMIT+1 passes.
    loop {
        let mut used = vec![0; pairs.len()];
        packed = encode(&value, &pairs, &mut used, 0)?;
        let retained = pairs
            .iter()
            .zip(&used)
            .filter(|(p, n)| {
                **n >= 2 && p.to_string().len().saturating_sub(7) * **n > p.to_string().len() + 12
            })
            .map(|(p, _)| p.clone())
            .collect::<Vec<_>>();
        if retained == pairs {
            break;
        }
        pairs = retained;
    }
    packed[KEY] = json!({"version":if ranges {2} else {1},"pairs":pairs,"original_frame_sha256":digest,"format":if ranges {RANGE_FORMAT} else {FORMAT}});
    if packed.to_string().len() < original.to_string().len() {
        put(&mut out, &packed)?;
        if frame(&restore(&out)?)? != original {
            return Err(OpenAiError::InvalidResponse);
        }
    }
    let count = if original["literal_source_message"]["index"] == 3 {
        4
    } else {
        3
    };
    manifest["projected_messages_sha256"] = json!(super::learning_window::digest(&&out[..count])?);
    manifest["profile"] = super::learning_evidence_pairs_profile();
    Ok((out, manifest))
}
pub(super) fn recorded(request: &ModelRequest) -> bool {
    request
        .metadata
        .get(super::KEY)
        .is_some_and(|m| m["profile"] == super::learning_evidence_pairs_profile())
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, m) = super::search_balance::history(messages)?;
    project(out, m)
}
fn current(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    if let Some(progress) = super::learning_window::reviewed_reference_progress(messages)? {
        let [ContentPart::Text { text }] = request
            .messages
            .last_mut()
            .ok_or(OpenAiError::InvalidResponse)?
            .content
            .as_mut_slice()
        else {
            return Err(OpenAiError::InvalidResponse);
        };
        let mut offer = super::exact_evidence_value(text)?;
        if let Some(reads) = offer["native_reference_read_arguments"]["reads"].as_array_mut() {
            for read in reads.iter_mut() {
                let matching = progress["sources"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|s| {
                        let source = &s["source"];
                        let a = &read["arguments"];
                        source["context_id"] == a["context_id"]
                            && source["source_index"] == a["source_index"]
                            && source["source_sha256"] == a["source_sha256"]
                    });
                if let Some(source) = matching {
                    read["arguments"]["offset"] = source["contiguous_prefix_bytes"].clone();
                    read["source_documents_consumed"] = json!(false);
                }
            }
            reads.retain(|r| {
                r["arguments"]["offset"]
                    .as_u64()
                    .zip(r["source_bytes"].as_u64())
                    .is_some_and(|(offset, bytes)| offset < bytes)
            });
        }
        *text = offer.to_string();
        let digest = super::learning_window::digest(
            request
                .messages
                .last()
                .ok_or(OpenAiError::InvalidResponse)?,
        )?;
        request
            .metadata
            .get_mut(super::KEY)
            .ok_or(OpenAiError::InvalidResponse)?["current_request_offer"]["offer_message_sha256"] =
            json!(digest);
    }
    request
        .metadata
        .get_mut(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?["profile"] = super::learning_evidence_pairs_profile();
    Ok(())
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    super::search_balance::attach(request, messages)?;
    current(request, messages)
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let mut legacy = request.clone();
    let (out, m) = super::search_balance::history(messages)?;
    legacy.messages = out;
    legacy.metadata.insert(super::KEY.into(), m);
    super::search_balance::attach(&mut legacy, messages)?;
    let (out, m) = super::search_balance::view(&legacy, messages)?;
    legacy.messages = out;
    legacy.metadata.insert(super::KEY.into(), m);
    current(&mut legacy, messages)?;
    let out = legacy.messages.clone();
    let m = legacy
        .metadata
        .get(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?
        .clone();
    if legacy.tools != request.tools {
        return Err(OpenAiError::InvalidResponse);
    }
    project(out, m)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn messages(text: &str) -> Vec<Message> {
        vec![
            Message::user("task"),
            Message::user("context"),
            Message::user("{}"),
            Message::user(text),
        ]
    }
    #[test]
    fn literal_prefix_preserves_escaping_and_refuses_interior_utf8_and_oversized_lengths() {
        let text = "引文\"\\\n".repeat(100);
        let m = messages(&text);
        let expected = format!(
            "{{\"complete_source_in_worker\":false,\"document\":{{\"content\":{}",
            serde_json::to_string(&text).expect("escape")
        );
        let end = expected
            .char_indices()
            .find_map(|(i, c)| (i > 256 && c == '引').then_some(i))
            .expect("unicode boundary");
        assert_eq!(prefix(&m, end).as_deref(), expected.get(..end));
        assert!(prefix(&m, end + 1).is_none());
        assert!(prefix(&m, 0).is_none());
        assert!(prefix(&m, 4097).is_none());
        let mut f = json!({"entries":[{"proposed_function":"read_evidence","result":{"available":true,"worker_reply":{"evidence":{"content_utf8":&expected[..end]}}}}]});
        let original = f.clone();
        evidence_prefixes(&mut f, &m, false).expect("project");
        assert!(f["entries"][0]["result"]["worker_reply"]["evidence"]["content_utf8"].is_object());
        evidence_prefixes(&mut f, &m, true).expect("restore");
        assert_eq!(f, original);
        f["entries"][0]["result"]["worker_reply"]["evidence"]["content_utf8"] =
            json!("unrelated original evidence");
        let unrelated = f.clone();
        evidence_prefixes(&mut f, &m, false).expect("keep unrelated");
        assert_eq!(f, unrelated);
    }
    #[test]
    fn literal_ranges_preserve_offsets_and_escaping_and_refuse_malformed_or_foreign_ranges() {
        let text = "引文\"\\\n".repeat(100);
        let m = messages(&text);
        let encoded = format!(
            "{{\"complete_source_in_worker\":false,\"document\":{{\"content\":{}",
            serde_json::to_string(&text).expect("escape")
        );
        let start = encoded
            .char_indices()
            .find_map(|(i, c)| (i > 256 && c == '引').then_some(i))
            .expect("start");
        let end = encoded
            .char_indices()
            .find_map(|(i, c)| (i > start + 256 && c == '引').then_some(i))
            .expect("end");
        let bytes = end - start;
        assert_eq!(
            literal_range(&m, start, bytes).as_deref(),
            encoded.get(start..end)
        );
        for (offset, bytes) in [
            (start + 1, bytes),
            (start, bytes + 1),
            (usize::MAX, bytes),
            (start, 0),
            (start, 4097),
        ] {
            assert!(literal_range(&m, offset, bytes).is_none());
        }
        let mut frame = json!({"entries":[{"proposed_function":"read_evidence","proposed_arguments":{"offset":start},"result":{"available":true,"worker_reply":{"evidence":{"content_utf8":&encoded[start..end]}}}}]});
        let original = frame.clone();
        evidence_ranges(&mut frame, &m, false).expect("encode");
        assert_eq!(
            frame["entries"][0]["result"]["worker_reply"]["evidence"]["content_utf8"],
            json!({SLICE:[start,bytes]})
        );
        let encoded_frame = frame.clone();
        evidence_ranges(&mut frame, &m, true).expect("restore");
        assert_eq!(frame, original);
        for bad in [
            json!({SLICE:[start+1,bytes]}),
            json!({SLICE:[start]}),
            json!({SLICE:[start,bytes],"extra":true}),
            json!({SLICE:[-1,bytes]}),
        ] {
            let mut invalid = encoded_frame.clone();
            invalid["entries"][0]["result"]["worker_reply"]["evidence"]["content_utf8"] = bad;
            assert!(evidence_ranges(&mut invalid, &m, true).is_err());
        }
    }
    #[test]
    fn hostile_nesting_and_reserved_pair_keys_are_bounded_and_refused() {
        let mut deep = json!(false);
        for _ in 0..66 {
            deep = json!([deep]);
        }
        assert!(matches!(
            gather(&deep, &mut BTreeMap::new(), 0),
            Err(OpenAiError::Capacity)
        ));
        for v in [json!({"$p":[0]}), json!({"field_pairs":{}})] {
            assert!(gather(&v, &mut BTreeMap::new(), 0).is_err());
        }
        let pairs = vec![json!(["bound", false])];
        for mut v in [
            json!({"$p":[0,0]}),
            json!({"$p":[1]}),
            json!({"$p":[0],"bound":true}),
        ] {
            assert!(decode(&mut v, &pairs, 0).is_err());
        }
    }
}
