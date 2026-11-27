# MSX-129 — Disk-full drill for mneme-spine appends

- Acceptance (verbatim): "append returns a typed NoSpace error, the chain stays valid, and appends recover when space frees."
- What was built: `SpineError::NoSpace(String)` in `crates/mneme-spine/src/lib.rs`; append paths (receipt + witness open/write/sync) map io errors with raw OS error 28 (ENOSPC) or 122 (EDQUOT) to the typed variant via `store_io`. All other io errors stay `SpineError::Store`.
- Drill (integration test `disk_full_append_is_typed_nospace_and_recovers`, `crates/mneme-spine/tests/msx_drills.rs`): a real store's `receipts.jsonl` is replaced by a symlink to `/dev/full`; an ingest then fails with exactly `SpineError::NoSpace`, the in-memory chain length is unchanged and `verify_receipts()` passes; the real file is restored ("space frees"), the store reopens, the chain verifies, and the same ingest then commits successfully (the FIX-5 committing-replay path).
- Command + result: `cargo test -p mneme-spine -j 1 --offline --test msx_drills` → **3 passed / 0 failed**, including this test.
- Verdict: EXECUTED — all three acceptance clauses proven by test.
