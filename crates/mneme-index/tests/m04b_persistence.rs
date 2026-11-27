//! WO-M04B acceptance: mneme-index persistent state
//! (census D3 gap (b)). An index saved with
//! `save_state` and restored into a freshly opened index
//! over the same spine reproduces its documents,
//! successor links, and search results exactly; tampered,
//! encoder-mismatched, or foreign-spine state is refused
//! with the typed `StateRefused` error; restoring into a
//! non-empty index is a caller error.

use std::path::PathBuf;
use std::process;
use std::sync::Arc;

use mneme_index::date::Date;
use mneme_index::encoder::{EmbedError, EmbedKind, Encoder};
use mneme_index::{
    DeciderConfig, Fusion, Index, IndexError, Pick, RestoreOutcome, RetrievalConfig,
};

const KEY: [u8; 32] = [0x2a; 32];

fn temp_dir(tag: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("mneme-index-m04b-{}-{}", tag, process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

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
            min_cosine: 0.05,
            min_bm25_ratio: 0.05,
            require_trusted: true,
        },
    }
}

fn date(s: &str) -> Date {
    Date::parse(s).unwrap()
}

// Builds the standard three-document fixture. s3 retires
// s1 (established behavior of this fixture, shared with
// the crate's own unit tests).
fn build_fixture(dir: &std::path::Path) -> Index {
    let mut idx = Index::open(dir, "tester", &KEY, config()).unwrap();
    idx.ingest(
        "s1",
        date("2026-01-05"),
        "My phone is an iPhone 12 and the battery still lasts all day",
    )
    .unwrap();
    idx.ingest(
        "s2",
        date("2026-03-14"),
        "Took the bus to the market on Saturday and bought tulips",
    )
    .unwrap();
    let retired = idx
        .ingest(
            "s3",
            date("2026-06-10"),
            "Got a Pixel 9 today, finally replaced the old iPhone",
        )
        .unwrap();
    assert!(
        retired.contains(&"s1".to_string()),
        "fixture expects s3 to retire s1, got {retired:?}"
    );
    idx
}

// Proves that save_state followed by restore_state on a
// reopened index reproduces the exact document metadata,
// successor links, and search results.
#[test]
fn state_round_trip_restores_documents_and_search() {
    let dir = temp_dir("round-trip");

    let idx = build_fixture(&dir);
    let before = idx.doc_metas();
    assert_eq!(before.len(), 3);
    idx.save_state(&dir).unwrap();
    drop(idx);

    let mut reopened = Index::open(&dir, "tester", &KEY, config()).unwrap();
    assert_eq!(reopened.doc_count(), 0, "reopened index starts empty");

    let outcome = reopened.restore_state(&dir).unwrap();
    match outcome {
        RestoreOutcome::Restored { docs } => assert_eq!(docs, 3),
        RestoreOutcome::NoState => panic!("expected Restored, got NoState"),
    }

    let after = reopened.doc_metas();
    assert_eq!(after, before, "doc_metas must be identical after restore");

    assert_eq!(reopened.successor_of("s1"), Some("s3".to_string()));

    let hits = reopened.search("What phone do I have?", date("2026-11-01"), 10);
    assert!(!hits.is_empty(), "search must return hits after restore");
    assert_eq!(hits[0].key, "s3", "top hit should be the successor doc");

    let _ = std::fs::remove_dir_all(&dir);
}

// Proves that restoring from a directory with no state
// file reports NoState and leaves the index empty.
#[test]
fn restore_with_no_state_file_is_nostate() {
    let dir = temp_dir("nostate");
    let mut idx = Index::open(&dir, "tester", &KEY, config()).unwrap();

    let outcome = idx.restore_state(&dir).unwrap();
    match outcome {
        RestoreOutcome::NoState => {}
        RestoreOutcome::Restored { docs } => {
            panic!("expected NoState, got Restored({docs})")
        }
    }
    assert_eq!(idx.doc_count(), 0);

    let _ = std::fs::remove_dir_all(&dir);
}

// Proves that a state file whose contents have been
// altered (same length, still valid JSON) is refused
// with the typed StateRefused error — the hash seal
// catches what JSON validity cannot.
#[test]
fn tampered_state_is_refused() {
    let dir = temp_dir("tampered");

    let idx = build_fixture(&dir);
    idx.save_state(&dir).unwrap();
    drop(idx);

    let state_path = dir.join(mneme_index::STATE_FILE);
    let original = std::fs::read_to_string(&state_path).unwrap();
    assert!(original.contains("iPhone"), "fixture text should be in state");
    let tampered = original.replace("iPhone", "iPhonf");
    assert_eq!(tampered.len(), original.len(), "tamper must preserve length");
    std::fs::write(&state_path, tampered).unwrap();

    let mut reopened = Index::open(&dir, "tester", &KEY, config()).unwrap();
    match reopened.restore_state(&dir) {
        Err(IndexError::StateRefused(_)) => {}
        Err(other) => panic!("expected StateRefused, got {other:?}"),
        Ok(_) => panic!("expected StateRefused, got Ok"),
    }

    let _ = std::fs::remove_dir_all(&dir);
}

struct OtherEncoder;

impl Encoder for OtherEncoder {
    fn tag(&self) -> &str {
        "other-tag-v1"
    }
    fn dim(&self) -> usize {
        2048
    }
    fn embed_batch(&self, texts: &[&str], _kind: EmbedKind) -> Result<Vec<Vec<f32>>, EmbedError> {
        Ok(vec![vec![0.0; 2048]; texts.len()])
    }
}

// Proves that state saved under one encoder tag is
// refused when restored under an index built with a
// different encoder — vectors are never mixed across
// encoder tags.
#[test]
fn encoder_tag_mismatch_is_refused() {
    let dir = temp_dir("encoder-mismatch");

    let idx = build_fixture(&dir);
    idx.save_state(&dir).unwrap();
    drop(idx);

    let mut reopened =
        Index::open_with_encoder(&dir, "tester", &KEY, config(), Arc::new(OtherEncoder)).unwrap();

    match reopened.restore_state(&dir) {
        Err(IndexError::StateRefused(_)) => {}
        Err(other) => panic!("expected StateRefused, got {other:?}"),
        Ok(_) => panic!("expected StateRefused, got Ok"),
    }

    let _ = std::fs::remove_dir_all(&dir);
}

// Proves that state saved against one spine is refused
// when restored into an index backed by a different
// (empty) spine, because the state names assertions the
// target spine does not hold.
#[test]
fn state_over_a_foreign_spine_is_refused() {
    let dir1 = temp_dir("foreign-src");
    let dir2 = temp_dir("foreign-dst");

    let idx1 = build_fixture(&dir1);
    idx1.save_state(&dir1).unwrap();
    drop(idx1);

    let mut idx2 = Index::open(&dir2, "tester", &KEY, config()).unwrap();
    match idx2.restore_state(&dir1) {
        Err(IndexError::StateRefused(_)) => {}
        Err(other) => panic!("expected StateRefused, got {other:?}"),
        Ok(_) => panic!("expected StateRefused, got Ok"),
    }

    let _ = std::fs::remove_dir_all(&dir1);
    let _ = std::fs::remove_dir_all(&dir2);
}

// Proves that restoring into an index that already holds
// documents is rejected as a caller error (Invalid), not
// silently merged.
#[test]
fn restore_into_nonempty_index_is_refused() {
    let dir = temp_dir("nonempty");

    let mut idx = build_fixture(&dir);
    idx.save_state(&dir).unwrap();

    match idx.restore_state(&dir) {
        Err(IndexError::Invalid(_)) => {}
        Err(other) => panic!("expected Invalid, got {other:?}"),
        Ok(_) => panic!("expected Invalid, got Ok"),
    }

    let _ = std::fs::remove_dir_all(&dir);
}
