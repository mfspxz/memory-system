//! MSX-109 — fuzz the TOKEN-CONTRACT-v1 token parser.
//!
//! Acceptance (verbatim): "fuzz run completes with 0
//! panics; every rejection is a typed RailError."
//!
//! A deterministic xorshift fuzzer (fixed seed — the run
//! is reproducible byte for byte) drives `parse_token`
//! with: bit/byte mutations of a real issued token's JSON,
//! truncations at every length class, field deletions,
//! type swaps, and pure random byte strings. Every input
//! must produce Ok (only possible for the unmutated token
//! and semantically identical re-encodings) or
//! Err(RailError::Invalid) — never a panic, never another
//! error variant.

use mneme_rail::{parse_token, RailError, RailToken, TokenCaps};

struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % (n as u64)) as usize
    }
}

fn valid_token() -> RailToken {
    RailToken {
        v: 1,
        sub: "agent-fuzz".to_string(),
        caps: TokenCaps {
            scopes: vec!["scope-beta".to_string()],
            layers: vec!["semantic".to_string()],
            max_state: "claimed".to_string(),
            ops: vec!["read".to_string()],
        },
        iat: 1_700_000_000_000,
        exp: 1_700_003_600_000,
        jti: "fuzz-grant-1".to_string(),
        single_use: true,
        aud: "memory-mcp".to_string(),
    }
}

fn check(bytes: &[u8], stats: &mut (u64, u64)) {
    match parse_token(bytes) {
        Ok(_) => stats.0 += 1,
        Err(RailError::Invalid(_)) => stats.1 += 1,
        Err(other) => panic!("non-Invalid typed error from the parser: {other:?}"),
    }
}

#[test]
fn fuzz_token_parser_no_panics_all_rejections_typed() {
    let valid = serde_json::to_vec(&valid_token()).unwrap();
    let mut rng = XorShift(0x9E37_79B9_7F4A_7C15);
    // (accepted, invalid-refused)
    let mut stats = (0u64, 0u64);

    // The valid token itself parses.
    check(&valid, &mut stats);
    assert_eq!(stats.0, 1);

    // 1) Random byte mutations of the valid token.
    for _ in 0..8_000 {
        let mut mutated = valid.clone();
        let flips = 1 + rng.below(6);
        for _ in 0..flips {
            let i = rng.below(mutated.len());
            mutated[i] = rng.next() as u8;
        }
        check(&mutated, &mut stats);
    }
    // 2) Truncations at random lengths.
    for _ in 0..2_000 {
        let n = rng.below(valid.len());
        check(&valid[..n], &mut stats);
    }
    // 3) Pure random bytes, random lengths.
    for _ in 0..2_000 {
        let n = rng.below(300);
        let bytes: Vec<u8> = (0..n).map(|_| rng.next() as u8).collect();
        check(&bytes, &mut stats);
    }
    // 4) Structured sabotage: parse the JSON, break it
    // semantically, re-encode.
    let sabotages: Vec<serde_json::Value> = {
        let base: serde_json::Value = serde_json::from_slice(&valid).unwrap();
        let mut out = Vec::new();
        let mut push = |mut v: serde_json::Value, key: &str, val: serde_json::Value| {
            v.as_object_mut().unwrap().insert(key.to_string(), val);
            out.push(v);
        };
        push(base.clone(), "v", serde_json::json!(2));
        push(base.clone(), "v", serde_json::json!("1"));
        push(base.clone(), "exp", serde_json::json!(1_700_000_000_000i64)); // exp == iat
        push(base.clone(), "exp", serde_json::json!(1)); // exp < iat
        push(base.clone(), "jti", serde_json::json!(""));
        push(base.clone(), "aud", serde_json::json!(""));
        push(base.clone(), "sub", serde_json::json!(""));
        push(base.clone(), "single_use", serde_json::json!("yes"));
        push(base.clone(), "extra_field", serde_json::json!(true));
        push(base.clone(), "caps", serde_json::json!({"scopes": [], "layers": ["semantic"], "max_state": "claimed", "ops": ["read"]}));
        push(base.clone(), "caps", serde_json::json!({"scopes": ["scope-beta"], "layers": ["semantic"], "max_state": "bogus", "ops": ["read"]}));
        push(base.clone(), "caps", serde_json::json!({"scopes": ["scope-beta"], "layers": ["semantic"], "max_state": "claimed", "ops": ["read"], "sneaky": 1}));
        // Missing fields, one at a time.
        for key in ["v", "sub", "caps", "iat", "exp", "jti", "single_use", "aud"] {
            let mut v = base.clone();
            v.as_object_mut().unwrap().remove(key);
            out.push(v);
        }
        out
    };
    for s in &sabotages {
        let bytes = serde_json::to_vec(s).unwrap();
        match parse_token(&bytes) {
            Err(RailError::Invalid(_)) => stats.1 += 1,
            other => panic!("sabotaged token not refused as Invalid: {other:?} from {s}"),
        }
    }

    // The run: 12,000+ mutated/random inputs plus the
    // structured sabotages. Mutations that land inside a
    // string's characters can leave a still-valid token —
    // those acceptances are correct behaviour, counted
    // here; every REJECTION must be the typed Invalid.
    assert!(stats.0 >= 1, "the valid token itself must parse");
    assert!(stats.1 >= 10_000, "refusals: {}", stats.1);
    println!(
        "fuzz: {} inputs, {} accepted, {} typed Invalid refusals, 0 panics",
        stats.0 + stats.1,
        stats.0,
        stats.1
    );
}
