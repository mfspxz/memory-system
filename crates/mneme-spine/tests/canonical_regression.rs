//! MSX-099 (spine side): 17-digit round-trip regression for the
//! receipt canonicalizer. A 17-significant-digit float must be
//! refused outright; a 17-digit integer inside i64 range must
//! round-trip exactly through parse + canonical re-serialization;
//! canonical bytes are a fixed point. The proof-ledger counterpart
//! lives in proof-ledger/rs canon.rs
//! (`parse_reserialize_cycle_stable`, MSX-094).

use mneme_spine::receipt::canonical;
use serde_json::{json, Value};

#[test]
fn seventeen_digit_float_refused() {
    // 17 significant digits — representable as f64 text, fatal to
    // any seal that re-serializes it.
    let v: Value = serde_json::from_str("{\"x\": 1.2345678901234567}").unwrap();
    assert!(v["x"].is_f64());
    let err = canonical(&v).unwrap_err();
    assert!(err.contains("floats are not permitted"), "got: {err}");
}

#[test]
fn seventeen_digit_integer_round_trips_exactly() {
    let raw = "{\"x\": 12345678901234567}";
    let v: Value = serde_json::from_str(raw).unwrap();
    assert_eq!(v["x"].as_i64(), Some(12345678901234567));
    let bytes = canonical(&v).unwrap();
    assert_eq!(bytes, "{\"x\":12345678901234567}");
    // Parse the canonical bytes again and re-serialize: identical.
    let v2: Value = serde_json::from_str(&bytes).unwrap();
    assert_eq!(canonical(&v2).unwrap(), bytes);
}

#[test]
fn integer_outside_i64_refused_not_rounded() {
    // 19 digits beyond i64::MAX: must refuse, never silently round
    // into a different sealed value.
    let v: Value = serde_json::from_str("{\"x\": 9999999999999999999}").unwrap();
    assert!(canonical(&v).is_err());
}

#[test]
fn cycle_is_stable_on_a_receipt_shaped_record() {
    let raw = "{ \"seq\": 18415, \"kind\": \"note\", \"span\": [975, 1004], \"n\": 12345678901234567 }";
    let v: Value = serde_json::from_str(raw).unwrap();
    let once = canonical(&v).unwrap();
    let v2: Value = serde_json::from_str(&once).unwrap();
    assert_eq!(canonical(&v2).unwrap(), once);
    let _ = json!(null); // keep json! import used in all feature combos
}
