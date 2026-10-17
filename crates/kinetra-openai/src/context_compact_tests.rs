//! Bounded lossless representation tests; no source/authority or provider claim.
use super::*;
#[test]
fn compact_context_roundtrips_distinct_clock_kinds_all_bytes_and_scalar_values() {
    let epoch = (0_u8..16).collect::<Vec<_>>();
    let at = |kind, nanos| json!({"kind":kind,"epoch":epoch,"nanos":nanos});
    let original = json!({"at":at(0,17),"retention":at(1,17),"later":at(0,23),
        "external":at(3,u64::MAX),"control_frame":epoch,"declaration":(0_u8..=255).collect::<Vec<_>>(),
        "world":[{"observed_at":at(2,23),"valid_until":at(2,25),"x":-0.125,"y":1.25,"confidence":0.875}],
        "usage":[1,2,3,4,5,6,7,8],"historical_text":"原字段与来源，不是当前状态", "unknown":null});
    let packed = compact::pack(&original).expect("bounded lossless data");
    assert_eq!(packed["clocks"].as_array().expect("clock domains").len(), 4);
    assert_eq!(
        packed["body"]["at"]["$time"][0],
        packed["body"]["later"]["$time"][0]
    );
    assert_ne!(
        packed["body"]["at"]["$time"][0],
        packed["body"]["retention"]["$time"][0]
    );
    assert_eq!(
        crate::original_context_packet(&packed).expect("exact original data"),
        original
    );
    assert_eq!(
        crate::original_context_packet(&original).expect("legacy raw value retained"),
        original
    );
    assert_eq!(packed["body"]["usage"], original["usage"]);
    let mut changed = packed.clone();
    changed["clocks"][0]["epoch"] = json!("ff".repeat(16));
    assert_ne!(
        crate::original_context_packet(&changed).expect("decoding is not source authentication"),
        original
    );
    println!(
        "context_compact_codec all_original_fields=true clock_domains_distinct=true byte_arrays_exact=true scalar_values_exact=true legacy_data_retained=true source_authentication=false provider=none"
    );
}
#[test]
fn compact_context_decoder_refuses_unknown_encoding_bad_references_hex_and_capacity() {
    let original = json!({"at":{"kind":0,"epoch":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,1],"nanos":5},"observation":[0,1,255]});
    let packed = compact::pack(&original).expect("original compact data");
    for case in 0..7 {
        let mut changed = packed.clone();
        match case {
            0 => changed["encoding"] = json!("unknown-v3"),
            1 => changed["body"]["at"]["$time"][0] = json!(99),
            2 => changed["clocks"][0]["kind"] = json!(4),
            3 => changed["clocks"][0]["epoch"] = json!("00"),
            4 => changed["body"]["observation"]["$bytes"] = json!("0Z"),
            5 => changed["body"]["at"]["extra"] = json!(true),
            _ => changed["extra"] = json!(true),
        }
        assert!(
            crate::original_context_packet(&changed).is_err(),
            "case {case}"
        );
    }
    assert!(
        compact::pack(&json!({"$time":[0,1]})).is_err(),
        "original reserved marker collision refused"
    );
    assert!(
        crate::original_context_packet(&json!("x".repeat(crate::MAX_CONTEXT_BYTES + 1))).is_err()
    );
    let mut deep = Value::Null;
    for _ in 0..34 {
        deep = json!({"child":deep});
    }
    assert!(crate::original_context_packet(&deep).is_err());
    assert!(compact::pack(&deep).is_err());
    println!(
        "context_compact_fault unknown_encoding=refused invalid_clock_reference=refused bad_hex=refused marker_collision=refused depth_and_bytes_bounded=true provider=none"
    );
}

fn restored_shared_rows(value: &Value) -> Value {
    assert_eq!(value["encoding"], "shared-fields-and-rows-v1");
    let shared = value["shared"].as_object().expect("shared original fields");
    let columns = value["columns"].as_array().expect("explicit columns");
    let rows = value["rows"].as_array().expect("exact row count");
    json!(
        rows.iter()
            .map(|row| {
                let row = row.as_array().expect("scalar row");
                assert_eq!(columns.len(), row.len());
                let mut object = shared.clone();
                for (column, value) in columns.iter().zip(row) {
                    assert!(
                        object
                            .insert(column.as_str().expect("column").into(), value.clone())
                            .is_none()
                    );
                }
                Value::Object(object)
            })
            .collect::<Vec<_>>()
    )
}
#[test]
fn typed_context_world_rows_preserve_all_scalars_and_never_share_different_domains() {
    for count in 0_u32..5 {
        let rows:Vec<_>=(0..count).map(|i|json!({"entity_id":format!("{i:032x}"),"frame_id":if i==3 {"foreign"} else {"original"},"observed_at":{"clock_kind":"Monotonic","clock_id":if i==2 {"different"} else {"original"},"nanos":u64::MAX-u64::from(i)},"valid_until":u64::MAX,"confidence":0.875,"x_meters":-0.125,"y_meters":f64::from(i)/8.0,"unknown":null,"label":"原来源"})).collect();
        let encoded = view::shared_rows(&rows).expect("bounded original row guide");
        assert_eq!(restored_shared_rows(&encoded), json!(rows));
        assert_eq!(
            encoded["rows"].as_array().expect("rows").len(),
            usize::try_from(count).expect("bounded row count")
        );
        if count > 1 {
            assert!(encoded["shared"].get("entity_id").is_none());
        }
    }
    assert!(view::shared_rows(&[json!({"id":1}), json!({"id":2,"extra":true})]).is_err());
    assert!(view::shared_rows(&[Value::Null]).is_err());
    println!(
        "context_scalar_rows all_fields_exact=true shared_only_equal=true clock_frame_time_retained=true row_count_exact=true empty_single_distinct=true malformed=refused authority=false provider=none"
    );
}
#[test]
fn typed_context_binary_world_retains_exact_source_bytes_and_legacy_representation() {
    let original = json!({"world":[(0_u8..=255).collect::<Vec<_>>(),vec![0_u8;128]],"numeric":[[0,1,2],[3,4,5]],"usage":[1,2,3,4,5,6,7],"world_labels":["原世界"],"observation":[0,1,255]});
    let old = compact::pack(&original).expect("old complete typed representation");
    let current = compact::pack_world(&original).expect("new exact binary world");
    assert_eq!(old["body"]["world"], original["world"]);
    assert_eq!(
        current["body"]["world"][1]["$bytes"],
        json!("00".repeat(128))
    );
    assert_eq!(current["body"]["numeric"], original["numeric"]);
    assert_eq!(current["body"]["usage"], original["usage"]);
    assert_eq!(
        crate::original_context_packet(&old).expect("old bytes"),
        original
    );
    assert_eq!(
        crate::original_context_packet(&current).expect("new bytes"),
        original
    );
    assert!(
        serde_json::to_vec(&current).expect("compact bytes").len()
            < serde_json::to_vec(&old).expect("original bytes").len()
    );
    println!(
        "context_binary_world exact_full_bytes=true old_v2_unchanged=true scalar_arrays_retained=true existing_decoder=true no_digest_substitution=true provider=none"
    );
}
