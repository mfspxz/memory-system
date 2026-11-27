# MSX-127 — Store backup command (archive + per-segment sha256 manifest)

- Acceptance (verbatim): "restore-then-verify yields an identical chain head hash (brainstorm wave, crate corrected to mneme-spine)."
- What was built: `crates/mneme-spine/src/archive.rs` — `write_archive` / `restore_archive` over the whole store directory: a single archive file (`MNEME-ARCHIVE-1` segment format, sorted relative paths) plus a manifest JSON carrying a sha256 **per segment**, the chain height, and the chain head seal. Restore verifies every segment's sha256 against the manifest before writing it and refuses a non-empty destination. CLI: `mneme-store backup|restore` (`crates/mneme-spine/src/bin/mneme-store.rs`).
- Evidence: integration test `backup_restore_yields_identical_chain_head` in `crates/mneme-spine/tests/msx_drills.rs` — seeds a store (raw + assertion), backs up, restores into a fresh directory, reopens, verifies the chain, and asserts the head seal is byte-identical before and after.
- Command + result: `TMPDIR=$PWD/.tmp cargo test -p mneme-spine -j 1 --offline --test msx_drills` (lane-private target dir) → **3 passed / 0 failed**, including this test (3.40 s suite).
- Verdict: EXECUTED — acceptance met (identical chain head hash after restore-then-verify).
