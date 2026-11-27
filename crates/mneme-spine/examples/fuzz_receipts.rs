//! MSX-130 — receipt-chain parser fuzz loop.
//!
//! cargo-fuzz is NOT installed on this box (checked:
//! `cargo fuzz --version` → no such subcommand), so this
//! is the closest real fuzz loop available in-workspace:
//! a deterministic mutational fuzzer over real receipt
//! envelopes written by the spine itself. For the
//! requested duration (default 60 s) it mutates chain
//! lines (byte flips, truncations, duplications, splices,
//! garbage), parses them, and runs the real chain
//! verifier (`receipt::verify_chain_with`) — singly and
//! as a whole mutated chain — under `catch_unwind`.
//!
//! Acceptance shape: 0 panics, and every input the
//! verifier ACCEPTS re-serializes to identical bytes.
//!
//! Usage: fuzz_receipts [seconds]

use mneme_raw::{NewRawRecord, SourceKind};
use mneme_spine::receipt;
use mneme_spine::{AssertionInput, IngestOutcome, Spine};
use ref_graph_store::{State, Term};
use serde_json::Value;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const KEY: [u8; 32] = [0x07; 32];

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn mutate(rng: &mut Rng, lines: &[Vec<u8>]) -> Vec<u8> {
    let mut v = lines[rng.below(lines.len())].clone();
    match rng.below(6) {
        0 => {
            // byte flips
            for _ in 0..1 + rng.below(8) {
                if !v.is_empty() {
                    let i = rng.below(v.len());
                    v[i] = rng.next() as u8;
                }
            }
        }
        1 => {
            // truncate
            if v.len() > 1 {
                let cut = rng.below(v.len());
                v.truncate(cut);
            }
        }
        2 => {
            // splice two lines
            let other = &lines[rng.below(lines.len())];
            let a = rng.below(v.len().max(1));
            let b = rng.below(other.len().max(1));
            let mut out = v[..a.min(v.len())].to_vec();
            out.extend_from_slice(&other[b.min(other.len())..]);
            v = out;
        }
        3 => {
            // duplicate a chunk inside the line
            if v.len() > 4 {
                let a = rng.below(v.len() - 2);
                let chunk: Vec<u8> = v[a..a + 2].to_vec();
                let at = rng.below(v.len());
                for (j, b) in chunk.iter().enumerate() {
                    v.insert(at + j, *b);
                }
            }
        }
        4 => {
            // pure garbage of similar length
            for b in v.iter_mut() {
                *b = 32 + (rng.next() % 95) as u8;
            }
        }
        _ => {
            // unmutated control input
        }
    }
    v
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let seconds: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(60);
    // Fixture: a real spine store with a real chain.
    let dir: PathBuf = std::env::temp_dir().join(format!("mneme-fuzz-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    {
        let mut spine = Spine::open(&dir, "msx-130-fuzz", &KEY).map_err(|e| e.to_string())?;
        let rec = match spine
            .ingest(
                NewRawRecord {
                    source_kind: SourceKind::Chat,
                    speaker: "fuzz".into(),
                    session_id: "msx130".into(),
                    ts_observed_ms: 1_000,
                    ts_valid_ms: None,
                    text: b"Zack is allergic to shellfish".to_vec(),
                    provenance_ref: "fuzz:1".into(),
                    scope: "user".into(),
                },
                "t1",
            )
            .map_err(|e| e.to_string())?
        {
            IngestOutcome::Stored(r) => r,
            IngestOutcome::Replay(_) => return Err("fresh store must store".into()),
        };
        for i in 0..12 {
            let input = AssertionInput {
                subject: "zack".into(),
                predicate: format!("fact_{i}"),
                object: Term::literal(serde_json::json!(format!("v{i}"))),
                state: State::Claimed,
                raw_id: rec.id.clone(),
                span: "0..4".into(),
                valid_from_ms: Some(1_000),
            };
            spine.file_assertion(&input, &format!("t{}", i + 2)).map_err(|e| e.to_string())?;
        }
    }
    let chain_text = std::fs::read_to_string(dir.join("receipts.jsonl")).map_err(|e| e.to_string())?;
    let lines: Vec<Vec<u8>> = chain_text
        .lines()
        .map(|l| l.as_bytes().to_vec())
        .collect();
    println!("fixture chain lines: {}", lines.len());
    // Silence the default panic hook: panics are COUNTED,
    // not printed (a panic is a fuzz failure, reported in
    // the summary — never hidden: the run fails if > 0).
    std::panic::set_hook(Box::new(|_| {}));
    let mut rng = Rng(0x1305EED);
    let start = Instant::now();
    let deadline = Duration::from_secs(seconds);
    let (mut iters, mut panics, mut accepted, mut roundtrip_ok, mut roundtrip_bad) =
        (0u64, 0u64, 0u64, 0u64, 0u64);
    // First few round-trip-mismatching accepted inputs are
    // kept (lossy text) so a mismatch can be diagnosed
    // instead of just counted.
    let mut mismatch_samples: Vec<String> = Vec::new();
    while start.elapsed() < deadline {
        iters += 1;
        let mutated = mutate(&mut rng, &lines);
        let whole_chain = rng.below(2) == 0;
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            // MSX-130 fix: parse through the spine's
            // strict envelope parser (duplicate keys
            // rejected) — the same parse the store loads
            // its chain through.
            let parsed = receipt::parse_envelope_bytes(&mutated);
            let Ok(obj) = parsed else { return (false, false) };
            if whole_chain {
                // Mutated line spliced into the full chain at
                // a random position; verify the whole chain.
                let mut envs: Vec<serde_json::Map<String, Value>> = lines
                    .iter()
                    .map(|l| receipt::parse_envelope_bytes(l).unwrap())
                    .collect();
                let pos = rng.below(envs.len());
                envs[pos] = obj;
                let ok = receipt::verify_chain_with(&KEY, &envs).is_ok();
                (ok, ok && mutated == lines[pos])
            } else {
                let ok = receipt::verify_chain_with(&KEY, std::slice::from_ref(&obj)).is_ok();
                let reser = serde_json::to_string(&Value::Object(obj))
                    .map(|s| s.as_bytes() == mutated.as_slice())
                    .unwrap_or(false);
                (ok, reser)
            }
        }));
        match outcome {
            Ok((acc, rt)) => {
                if acc {
                    accepted += 1;
                    if rt {
                        roundtrip_ok += 1;
                    } else {
                        roundtrip_bad += 1;
                        if mismatch_samples.len() < 3 {
                            mismatch_samples
                                .push(String::from_utf8_lossy(&mutated).to_string());
                        }
                    }
                }
            }
            Err(_) => panics += 1,
        }
    }
    println!("duration_s={}", seconds);
    println!("iterations={iters}");
    println!("panics={panics}");
    println!("accepted={accepted}");
    println!("accepted_roundtrip_identical={roundtrip_ok}");
    println!("accepted_roundtrip_mismatch={roundtrip_bad}");
    for (i, s) in mismatch_samples.iter().enumerate() {
        println!("mismatch_sample_{i}={s}");
    }
    let _ = std::fs::remove_dir_all(&dir);
    if panics > 0 {
        return Err(format!("FUZZ FAILURE: {panics} panics"));
    }
    if roundtrip_bad > 0 {
        return Err(format!(
            "FUZZ FAILURE: {roundtrip_bad} accepted inputs did not re-serialize identically"
        ));
    }
    println!("FUZZ PASS");
    Ok(())
}
