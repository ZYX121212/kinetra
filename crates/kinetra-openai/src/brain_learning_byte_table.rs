//! Bounded reversible byte-table encoding; source text and native arguments stay literal.
use super::{OpenAiError, Value, json};
const KEY: &str = "bytes_base85";
const CODEC: &str = "b85-block32-v1";
const ALPHABET: &[u8; 85] =
    b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz!#$%&()*+-;<=>?@^_`{|}~";
const LIMIT: usize = 512;
const OLD_BYTES: &str = "hex_bytes[index] as exact octets";
const OLD_HEX: &str = "hex_bytes[index] as exact string";
const NEW_BYTES: &str = "bytes_base85.values[index] as octets";
const NEW_HEX: &str = "bytes_base85.values[index] as hex";
fn encode(hex: &str) -> Result<String, OpenAiError> {
    if !matches!(hex.len(), 32 | 64)
        || !hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(OpenAiError::InvalidResponse);
    }
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| OpenAiError::InvalidResponse))
        .collect::<Result<Vec<_>, _>>()?;
    let mut output = String::with_capacity(bytes.len() / 4 * 5);
    for group in bytes.chunks_exact(4) {
        let mut word =
            u32::from_be_bytes(group.try_into().map_err(|_| OpenAiError::InvalidResponse)?);
        let mut digits = [0_u8; 5];
        for i in (0..5).rev() {
            digits[i] =
                ALPHABET[usize::try_from(word % 85).map_err(|_| OpenAiError::InvalidResponse)?];
            word /= 85;
        }
        output.extend(digits.into_iter().map(char::from));
    }
    Ok(output)
}
fn hex_string(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    bytes
        .iter()
        .flat_map(|b| {
            [
                char::from(DIGITS[usize::from(b >> 4)]),
                char::from(DIGITS[usize::from(b & 15)]),
            ]
        })
        .collect()
}
fn decode(encoded: &str) -> Result<String, OpenAiError> {
    if !matches!(encoded.len(), 20 | 40) || !encoded.is_ascii() {
        return Err(OpenAiError::InvalidResponse);
    }
    let mut bytes = Vec::with_capacity(encoded.len() / 5 * 4);
    for group in encoded.as_bytes().chunks_exact(5) {
        let mut word = 0_u64;
        for byte in group {
            let digit = ALPHABET
                .iter()
                .position(|x| x == byte)
                .ok_or(OpenAiError::InvalidResponse)?;
            word = word
                .checked_mul(85)
                .and_then(|n| n.checked_add(u64::try_from(digit).ok()?))
                .ok_or(OpenAiError::InvalidResponse)?;
        }
        bytes.extend_from_slice(
            &u32::try_from(word)
                .map_err(|_| OpenAiError::InvalidResponse)?
                .to_be_bytes(),
        );
    }
    let hex = hex_string(&bytes);
    if encode(&hex)? != encoded {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok(hex)
}
pub(super) fn pack(value: &mut Value) -> Result<bool, OpenAiError> {
    let Some(raw) = value.get("hex_bytes") else {
        return Ok(false);
    };
    if value.get(KEY).is_some()
        || value["encoding"]["$b"] != OLD_BYTES
        || value["encoding"]["$h"] != OLD_HEX
    {
        return Err(OpenAiError::InvalidResponse);
    }
    let table = raw
        .as_array()
        .filter(|a| a.len() <= LIMIT)
        .ok_or(OpenAiError::Capacity)?;
    let encoded = table
        .iter()
        .map(|v| encode(v.as_str().ok_or(OpenAiError::InvalidResponse)?).map(Value::String))
        .collect::<Result<Vec<_>, _>>()?;
    value
        .as_object_mut()
        .ok_or(OpenAiError::InvalidResponse)?
        .remove("hex_bytes");
    value[KEY] = json!({"version":1,"encoding":CODEC,"values":encoded});
    value["encoding"]["$b"] = json!(NEW_BYTES);
    value["encoding"]["$h"] = json!(NEW_HEX);
    Ok(true)
}
pub(super) fn restore_frame(value: &mut Value) -> Result<bool, OpenAiError> {
    let Some(marker) = value.get(KEY) else {
        return Ok(false);
    };
    crate::learning_context_feedback::keys(marker, &["version", "encoding", "values"])
        .map_err(|_| OpenAiError::InvalidResponse)?;
    if marker["version"] != 1
        || marker["encoding"] != CODEC
        || value.get("hex_bytes").is_some()
        || value["encoding"]["$b"] != NEW_BYTES
        || value["encoding"]["$h"] != NEW_HEX
    {
        return Err(OpenAiError::InvalidResponse);
    }
    let raw = marker["values"]
        .as_array()
        .filter(|a| a.len() <= LIMIT)
        .ok_or(OpenAiError::Capacity)?;
    let mut decoded = Vec::with_capacity(raw.len());
    for v in raw {
        let hex = decode(v.as_str().ok_or(OpenAiError::InvalidResponse)?)?;
        if decoded.contains(&Value::String(hex.clone())) {
            return Err(OpenAiError::InvalidResponse);
        }
        decoded.push(Value::String(hex));
    }
    value
        .as_object_mut()
        .ok_or(OpenAiError::InvalidResponse)?
        .remove(KEY);
    value["hex_bytes"] = json!(decoded);
    value["encoding"]["$b"] = json!(OLD_BYTES);
    value["encoding"]["$h"] = json!(OLD_HEX);
    Ok(true)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn byte_blocks_roundtrip_fixed_width_and_reject_overflow_or_noncanonical_shapes() {
        for hex in [
            "00".repeat(16),
            "ff".repeat(32),
            hex_string(&(0_u8..32).collect::<Vec<_>>()),
        ] {
            let encoded = encode(&hex).expect("encode");
            assert_eq!(decode(&encoded).expect("decode"), hex);
        }
        assert_eq!(
            encode("000102030405060708090a0b0c0d0e0f").expect("known block vector"),
            "009C61O)~M2nh-c3=Iws"
        );
        assert_eq!(encode(&"00".repeat(16)).expect("zeros"), "0".repeat(20));
        for encoded in [
            "~".repeat(20),
            ":".repeat(20),
            "0".repeat(19),
            "引".repeat(20),
        ] {
            assert!(decode(&encoded).is_err());
        }
        for hex in [
            "A".repeat(32),
            "0".repeat(31),
            "g".repeat(64),
            "0".repeat(1024),
        ] {
            assert!(encode(&hex).is_err());
        }
    }
    #[test]
    fn table_decoder_rejects_shadow_tables_unknown_versions_duplicates_and_oversized_input() {
        let mut value =
            json!({"encoding":{"$b":OLD_BYTES,"$h":OLD_HEX},"hex_bytes":["00".repeat(16)]});
        let original = value.clone();
        pack(&mut value).expect("pack");
        let encoded = value.clone();
        restore_frame(&mut value).expect("restore");
        assert_eq!(value, original);
        for n in 0..4 {
            let mut value = encoded.clone();
            match n {
                0 => value[KEY]["version"] = json!(2),
                1 => value["hex_bytes"] = json!([]),
                2 => value[KEY]["values"] = json!(["0".repeat(20), "0".repeat(20)]),
                _ => value[KEY]["values"] = json!(vec!["0".repeat(20); 513]),
            }
            assert!(restore_frame(&mut value).is_err());
        }
    }
}
