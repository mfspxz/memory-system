//! WO-FIX-6 — the mneme-index seam behind the read-model
//! fix (demo §13 defect 3.2).
//!
//! `Index::record_supersession` records a supersession
//! the store of record has already executed, so the read
//! model's resolution map follows the spine instead of
//! depending on the ingest-time similarity decider
//! re-deriving the same retirement. With the decider
//! disabled (min_cosine above any real cosine), nothing
//! retires on ingest; the recorded link alone must drive
//! resolution — in Now mode, in as-of mode (the successor
//! only takes over from its own date), and through
//! save/restore.

use std::path::PathBuf;

use mneme_index::date::Date;
use mneme_index::{DeciderConfig, Fusion, Hit, Index, Pick, RetrievalConfig};

const KEY: [u8; 32] = [0x17; 32];

const S5_TEXT: &str = "I usually work Friday to Sunday, 10am to 6pm, no night shifts.";
const S14_TEXT: &str =
    "I switched my regular shifts to Thursday to Monday, 9am to 5pm, because the weekend-only thing wasnt working.";

fn config() -> RetrievalConfig {
    RetrievalConfig {
        fusion: Fusion::TrustedLexical,
        rrf_k: 60.0,
        dense_enabled: true,
        lexical_enabled: true,
        pick: Pick::Mid,
        recency_weight: 0.0,
        state_proven: 1.0,
        state_claimed: 1.0,
        state_unknown: 1.0,
        trusted_max_df_frac: 0.34,
        decider: DeciderConfig {
            // The decider can never fire: cosine is at
            // most 1. Any retirement observed comes from
            // the recorded supersession alone.
            min_cosine: 2.0,
            min_bm25_ratio: 0.0,
            require_trusted: false,
        },
    }
}

fn d(s: &str) -> Date {
    Date::parse(s).unwrap()
}

fn dir(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "mneme-index-fix6-{}-{}-{}",
        std::process::id(),
        tag,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

fn keys(hits: &[Hit]) -> Vec<&str> {
    hits.iter().map(|h| h.key.as_str()).collect()
}

#[test]
fn recorded_supersession_drives_resolution() {
    let store = dir("store");
    let mut ix = Index::open(&store, "tester", &KEY, config()).unwrap();
    let retired = ix.ingest("s5", d("2025-10-03"), S5_TEXT).unwrap();
    assert!(retired.is_empty(), "decider disabled: nothing retires on ingest");
    let retired = ix.ingest("s14", d("2026-01-10"), S14_TEXT).unwrap();
    assert!(retired.is_empty(), "decider disabled: nothing retires on ingest");
    assert_eq!(ix.successor_of("s5"), None);

    // Unknown keys and self-links refuse without effect.
    assert!(!ix.record_supersession("nope", "s14"));
    assert!(!ix.record_supersession("s5", "s5"));
    assert_eq!(ix.successor_of("s5"), None);

    assert!(ix.record_supersession("s5", "s14"));
    assert_eq!(ix.successor_of("s5"), Some("s14".to_string()));
    // Idempotent: recording the same link again is fine.
    assert!(ix.record_supersession("s5", "s14"));

    // Now mode: the retired fact resolves to its
    // successor; the successor is what recall serves.
    let hits = ix.search("regular shifts", d("2026-11-01"), 10);
    assert!(
        !keys(&hits).contains(&"s5"),
        "retired fact served as itself: {hits:?}"
    );
    assert!(keys(&hits).contains(&"s14"), "successor not served: {hits:?}");

    // As-of before the successor's date: the old fact is
    // still the live one for that date.
    let hits = ix.search_asof("regular shifts", d("2025-12-01"), 10);
    assert!(keys(&hits).contains(&"s5"), "as-of view lost the then-live fact: {hits:?}");
    assert!(!keys(&hits).contains(&"s14"), "as-of view served a future fact: {hits:?}");

    // The link survives save/restore (WO-M04B state): a
    // freshly opened index over the same spine restores
    // it and resolves identically.
    let state_dir = dir("state");
    ix.save_state(&state_dir).unwrap();
    let mut ix2 = Index::open(&store, "tester", &KEY, config()).unwrap();
    ix2.restore_state(&state_dir).unwrap();
    assert_eq!(ix2.successor_of("s5"), Some("s14".to_string()));
    let hits = ix2.search("regular shifts", d("2026-11-01"), 10);
    assert!(!keys(&hits).contains(&"s5"), "restored index lost the link: {hits:?}");
    assert!(keys(&hits).contains(&"s14"), "restored index lost the successor: {hits:?}");
}
