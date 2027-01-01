//! Canonical form and hashing.
//!
//! The canonical form of a document is the document minus
//! its top-level `freeze` block, serialised in the
//! format's canonical byte form — the form the format's
//! specification of record (the torogao-format registry
//! entry for `torogao-cel-timeline/1`) pins: object keys
//! sorted, compact separators, strings escaped with the
//! reference escape set (including `\/` for `/`), integers
//! in plain decimal, and floats in C `%.18g` form with
//! `.0` appended when the result carries no `.` and no
//! exponent marker. The byte form is part of the format:
//! a document frozen by any implementation of the format
//! must verify under every other, so this writer
//! reproduces the reference form exactly rather than
//! serde_json's shortest-round-trip float form. This
//! crate enables `float_roundtrip` parsing so a parsed
//! float is the correctly rounded value of its decimal
//! text, which keeps parse(print(x)) == x under the
//! `%.18g` form.

use serde_json::Value;
use sha2::{Digest, Sha256};

/// Lowercase hex SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// The document with its top-level `freeze` block removed.
pub fn canonical_value(doc: &Value) -> Value {
    let mut clone = doc.clone();
    if let Some(obj) = clone.as_object_mut() {
        obj.remove("freeze");
    }
    clone
}

/// Canonical bytes in the format's byte form.
pub fn canonical_bytes(doc: &Value) -> Vec<u8> {
    write_canonical(&canonical_value(doc)).into_bytes()
}

/// SHA-256 of the canonical bytes of `doc` — the freeze
/// hash of the format.
pub fn canonical_hash(doc: &Value) -> String {
    sha256_hex(&canonical_bytes(doc))
}

/// Serialise the full document (including any `freeze`
/// block) in the format's canonical byte form.
pub fn serialize_canonical(doc: &Value) -> String {
    write_canonical(doc)
}

fn write_canonical(value: &Value) -> String {
    let mut out = String::new();
    write_value(value, &mut out);
    out
}

fn write_value(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => {
            if let Some(int) = number.as_i64() {
                out.push_str(&int.to_string());
            } else if let Some(uint) = number.as_u64() {
                out.push_str(&uint.to_string());
            } else if let Some(float) = number.as_f64() {
                out.push_str(&fmt_f64(float));
            }
        }
        Value::String(text) => write_string(text, out),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_value(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            // serde_json without `preserve_order` stores
            // objects in a BTreeMap (already sorted); sort
            // explicitly so the byte form does not depend
            // on the storage order.
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            out.push('{');
            for (index, (key, item)) in entries.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_string(key, out);
                out.push(':');
                write_value(item, out);
            }
            out.push('}');
        }
    }
}

fn write_string(text: &str, out: &mut String) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", ch as u32));
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
}

/// Formats an f64 in the format's canonical float form:
/// C `printf("%.18g")`, then `.0` appended when the result
/// has no `.` and no exponent marker.
pub fn fmt_f64(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.to_string();
    }
    if value == 0.0 {
        return if value.is_sign_negative() {
            "-0.0".to_string()
        } else {
            "0.0".to_string()
        };
    }
    // 18 significant digits, correctly rounded: Rust's
    // exponential formatting with 17 fraction digits
    // produces exactly the %.18g digit sequence.
    let scientific = format!("{:.17e}", value.abs());
    let (mantissa, exponent_text) = scientific
        .split_once('e')
        .expect("exponential format always carries an exponent");
    let exponent: i32 = exponent_text
        .parse()
        .expect("exponential exponent is an integer");
    let mut digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    while digits.len() > 1 && digits.ends_with('0') {
        digits.pop();
    }
    let mut body = String::new();
    if (-4..18).contains(&exponent) {
        // Fixed notation.
        if exponent >= 0 {
            let int_len = (exponent + 1) as usize;
            if digits.len() > int_len {
                body.push_str(&digits[..int_len]);
                body.push('.');
                body.push_str(&digits[int_len..]);
            } else {
                body.push_str(&digits);
                for _ in digits.len()..int_len {
                    body.push('0');
                }
            }
        } else {
            body.push_str("0.");
            for _ in 0..(-exponent - 1) {
                body.push('0');
            }
            body.push_str(&digits);
        }
    } else {
        // Scientific notation: d[.ddd]e±XX, exponent at
        // least two digits, sign always present.
        body.push_str(&digits[..1]);
        if digits.len() > 1 {
            body.push('.');
            body.push_str(&digits[1..]);
        }
        body.push('e');
        body.push(if exponent < 0 { '-' } else { '+' });
        let magnitude = exponent.unsigned_abs();
        if magnitude < 10 {
            body.push('0');
        }
        body.push_str(&magnitude.to_string());
    }
    if !body.contains('.') && !body.contains('e') {
        body.push_str(".0");
    }
    if value < 0.0 {
        format!("-{body}")
    } else {
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keys_are_sorted_and_freeze_is_stripped() {
        let doc = json!({"b": 1, "a": 2, "freeze": {"sha256": "x"}});
        assert_eq!(canonical_bytes(&doc), br#"{"a":2,"b":1}"#.to_vec());
    }

    #[test]
    fn hash_is_stable_and_ignores_the_freeze_block() {
        let a = json!({"format": "torogao-cel-timeline/1", "n": 1.5});
        let mut b = a.clone();
        b["freeze"] = json!({"sha256": "0".repeat(64)});
        assert_eq!(canonical_hash(&a), canonical_hash(&b));
        assert_eq!(canonical_hash(&a).len(), 64);
    }

    #[test]
    fn round_trip_byte_identical() {
        let doc = json!({
            "format": "torogao-cel-timeline/1",
            "fps": 24,
            "tracks": [{"name": "bgm", "kind": "sound",
                        "clips": [{"start_frame": 10, "duration_seconds": 1.5}]}]
        });
        let bytes = canonical_bytes(&doc);
        let reparsed: Value = serde_json::from_slice(&bytes).expect("canonical bytes parse");
        assert_eq!(canonical_bytes(&reparsed), bytes);
    }

    #[test]
    fn float_form_matches_the_format_byte_form() {
        // The format's golden vectors, measured from the
        // reference writer: a non-short float must print
        // in %.18g form, not shortest-round-trip form, or
        // freeze hashes diverge between implementations.
        assert_eq!(fmt_f64(0.1), "0.100000000000000006");
        assert_eq!(fmt_f64(0.3), "0.299999999999999989");
        assert_eq!(fmt_f64(1.0 / 3.0), "0.333333333333333315");
        assert_eq!(fmt_f64(1e20), "1e+20");
        assert_eq!(fmt_f64(100.0), "100.0");
        assert_eq!(fmt_f64(-0.0), "-0.0");
        assert_eq!(fmt_f64(0.0), "0.0");
        assert_eq!(fmt_f64(f64::from(1.03f32)), "1.02999997138977051");
        assert_eq!(fmt_f64(1.23456789e-5), "1.23456789000000003e-05");
    }

    #[test]
    fn non_short_floats_round_trip_under_the_byte_form() {
        let doc = json!({"format": "torogao-cel-timeline/1", "x": 0.1});
        let bytes = canonical_bytes(&doc);
        assert_eq!(
            bytes,
            br#"{"format":"torogao-cel-timeline\/1","x":0.100000000000000006}"#.to_vec()
        );
        let reparsed: Value = serde_json::from_slice(&bytes).expect("canonical bytes parse");
        assert_eq!(canonical_bytes(&reparsed), bytes);
    }
}
