# WO-M02-FIX receipt — delete capability removed, source-mutation guard wired

## Removed (file/op level)

**crates/mneme-raw/src/lib.rs**
- Tombstone-erasure feature deleted: `tombstones` field, `tombstone_path` / `load_tombstones` / `save_tombstones`, `tombstones.json` persistence, `is_tombstoned`.
- `RawError::Tombstoned` variant deleted. `put` / `get` / `list` / `len` no longer consult any hidden set — every stored record is returnable.
- `erase()` is now a refusal stub: returns typed `RawError::ErasureRefused(id)`, mutates nothing.
- Test `erasure_tombstones_and_blocks_resurrection` replaced by `erasure_is_refused_and_record_survives` (refusal + record intact + replay + refusal after restart).

**crates/mneme-spine/src/lib.rs**
- Assertion-erasure boundary deleted: `erased_assertions` field, `erased_path` / `load_erased` / `save_erased`, `erased-assertions.json` persistence, and every erased-check in `assert_internal`, `get_assertion`, `lookup_current`, `supersede`.
- `erase_raw()` and `erase_assertion()` are now refusal stubs: typed `SpineError::ErasureRefused(id)` (new variant), no receipt appended, nothing hidden or deleted.
- Test `double_supersede_refused_and_erasure_blocks_resurrection` replaced by `double_supersede_refused_and_erasure_is_refused` (both layers refuse, records intact, receipt count unchanged, chain verifies).
- Supersede untouched — it never deleted anything (closed version + successor + link, original byte-intact).

**Receipt kinds retired:** `raw_erased`, `assertion_erased` are emitted nowhere. Handling of historical chains: `receipt::verify_chain_with` verifies signature + seal + prev_hash only — it never whitelisted kinds — so first-build chains containing erasure receipts still verify, and records already written stay valid. Proven by new permanent test `historical_erasure_receipts_still_verify` (hand-built chain with both retired kinds verifies). Legacy `tombstones.json` / `erased-assertions.json` files in existing store dirs are no longer loaded by anything; they are inert and were not deleted.

## Workspace guard

`crates/mneme-spine/tests/workspace_guard.rs` — runs in the workspace `cargo test`. Statically scans production code of every crate (`crates/*/src/**.rs`; `#[cfg(test)]` modules and full-line comments stripped — fixtures/prose are not shipped capability). Fails on:
- (a) delete-class mutation tokens anywhere, any target: `delete from`, `drop table`, `drop database`, `remove_file`, `remove_dir`, `truncate(`, `set_len(0`, `tombston`;
- (b) a write token (writable open / create / `fs::write` / DB open) within ±3 lines of a source-path literal (`/ledger`, `ledger-0001`, `drive-archive-embed`, `ouroboros`, `hypertimeline`, `state-2026-11-18`) — a write aimed at a source;
- (c) a write token within ±3 lines of a hardcoded outside-tree absolute path (`/home/`, `$home`, `~/`) not naming memory-system.

Reads are never flagged: a read-only open or read of any source path matches no rule (per Zack's correction — full read access is by design; the guard polices mutation only).

**Planted-violation proof (live, against the real tree):**
1. Plant `crates/mneme-raw/src/plant.rs` (`fs::remove_file` + `"DELETE FROM assertions"`) → guard FAILED, naming both tokens. Plant removed.
2. Plant `crates/mneme-gate/src/plant.rs` (`OpenOptions::new().write(true).open("/home/hatch/ledger/ledger-0001.jsonl")`) → guard FAILED, naming `/ledger`, `ledger-0001`, and `/home/`. Plant removed.
3. Permanent self-test `guard_detects_plants_and_ignores_reads` builds a synthetic tree each run: dirty crate trips all rules; clean crate (own-store appends + read-only opens of ledger/ouroboros paths) trips none.

## Tests

Full workspace `cargo test -j 1` (TMPDIR on real disk, RAM gate satisfied): **39 passed, 0 failed, exit 0** — mneme-bench 2, mneme-filter 12 (5 unit + 7 acceptance; a parallel lane's crate, covered by the guard scan like every `crates/*/src`), mneme-gate 13 (12 gate-acceptance + 1 no-policy-data), mneme-raw 4, mneme-spine 6, workspace guard 2, doc-tests 0.
