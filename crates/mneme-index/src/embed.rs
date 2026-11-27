//! The dense arm's encoder: a deterministic, offline,
//! hashed-feature embedder (the `Encoder` seam of SPEC §1.4
//! step 3b, filled with the strongest self-contained encoder
//! available to this unit — no network, no model files, same
//! input → same vector on every machine, which the bench's
//! determinism rules require).
//!
//! Features: token unigrams, token bigrams, and character
//! trigrams of each token (the trigram arm is what lets
//! messy typing and inflected forms still meet: "iphone"
//! the statement and "iphone" the question share most of
//! their mass even inside longer words). Signed FNV-1a
//! hashing into 2048 buckets, sqrt term-frequency, L2
//! normalization — cosine is then a plain dot product.
//!
//! Every vector an index holds is tagged with
//! [`ENCODER_TAG`]; the index refuses to mix tags (SPEC's
//! encoder-tag discipline). A future encoder (the estate's
//! nemotron pipeline) enters behind the same seam with its
//! own tag, and its vectors are never compared against
//! these.

pub const ENCODER_TAG: &str = "hashed-ngram-v1";
pub const DIM: usize = 2048;

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn add(v: &mut [f32], feature: &str, weight: f32) {
    let h = fnv1a(feature.as_bytes());
    let bucket = (h % DIM as u64) as usize;
    let sign = if (h >> 32) & 1 == 1 { -1.0 } else { 1.0 };
    v[bucket] += sign * weight;
}

pub fn embed(tokens: &[String]) -> Vec<f32> {
    let mut v = vec![0f32; DIM];
    let mut counts: std::collections::HashMap<String, f32> = std::collections::HashMap::new();
    let bump = |counts: &mut std::collections::HashMap<String, f32>, f: String| {
        *counts.entry(f).or_insert(0.0) += 1.0;
    };
    for t in tokens {
        bump(&mut counts, format!("w:{t}"));
        let chars: Vec<char> = t.chars().collect();
        if chars.len() >= 3 {
            for w in chars.windows(3) {
                let tri: String = w.iter().collect();
                bump(&mut counts, format!("c:{tri}"));
            }
        } else {
            bump(&mut counts, format!("c:{t}"));
        }
    }
    for w in tokens.windows(2) {
        bump(&mut counts, format!("b:{}\u{1}{}", w[0], w[1]));
    }
    for (f, c) in &counts {
        // Char trigrams are supporting evidence, not the
        // headline: half weight.
        let w = if f.starts_with("c:") { 0.5 } else { 1.0 };
        add(&mut v, f, w * c.sqrt());
    }
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        for x in &mut v {
            *x /= norm;
        }
    }
    v
}

pub fn cosine(a: &[f32], b: &[f32]) -> f64 {
    a.iter().zip(b.iter()).map(|(x, y)| (*x * *y) as f64).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::tokenize;

    #[test]
    fn deterministic_and_self_similar() {
        let a = embed(&tokenize("My phone is an iPhone 12"));
        let b = embed(&tokenize("My phone is an iPhone 12"));
        assert_eq!(a, b);
        assert!((cosine(&a, &b) - 1.0).abs() < 1e-5);
        let c = embed(&tokenize("The rent is due on the first of the month"));
        assert!(cosine(&a, &c) < cosine(&a, &b));
    }
}
