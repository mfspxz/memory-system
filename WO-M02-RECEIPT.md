# WO-M02 RECEIPT — raw + assertion spine

**Crates** (workspace `~/workspace/memory-system`, members added):
- `crates/mneme-raw` — C1 raw store. Immutable `RawRecord` (source_kind, speaker, session_id, ts_observed_ms, ts_valid_ms, exact bytes hex-encoded, provenance_ref, scope); id = sha256 of canonical content. Append-only `records.jsonl` + `tombstones.json` in the store dir; put-replay returns the stored record, appends nothing; tombstoned content is unreturnable and re-put is refused.
- `crates/mneme-spine` — composition layer. Assertions via org-033 `ref-graph-store` (`default-features = false, features = ["sqlite"]`, SQLite backend at `graph.sqlite`); spine builds provenance as `raw:<id>#<span>` and refuses assertions citing raw records it doesn't hold. Receipts: `receipts.jsonl`, one `lucidota-receipt/1` envelope per transition (raw_stored / assertion_filed / assertion_superseded / raw_erased / assertion_erased), hash-chained, chain verified on open (fail-closed).
- `crates/mneme-spine/src/receipt.rs` — envelope shape re-implemented exactly from `~/workspace/proof-ledger/rs/src/envelope.rs` + `canon.rs` (canonical sorted-key JSON, payload_hash, HS256 HMAC sig over envelope minus seal/sig, seal over sig, prev_hash chain, GENESIS head). Not a path dep on `pl`: that pulls the whole proof-ledger binary graph (clap/ed25519/blake3/chacha/criterion) into every consumer. Key is caller-injected; this crate never reads the authority key file.

**Supersede on org-033's insert-only store** (original never mutated): writes (1) closed version — original's exact triple/state/provenance with `valid_to_ms` set, new content id; (2) successor, valid from close time; (3) link `successor —supersedes→ original`. `lookup_current(t)` resolves lineage (superseded originals and link assertions never surface as facts); `lineage(id)` returns original + closed + successors in chain order. Double-supersede of a retired original is refused.

**Tests** — `cargo test -p mneme-raw -p mneme-spine -j 1 --offline`, RAM 3397 MB available at start, TMPDIR on real disk:
- mneme-raw: 4/4 pass (byte-identical round-trip incl. non-UTF8 bytes + restart, content-hash ids, provenance required, erasure/tombstone/no-resurrection incl. restart).
- mneme-spine: 5/5 pass — receipt wrap/verify/chain + tamper/wrong-key rejection; citation-required; **acceptance proof**; double-supersede refusal + erasure.
- mneme-bench: `cargo check` still green after workspace member addition.

**Acceptance proof output** (`tests::acceptance_round_trip_supersede_receipts`, asserted in-test):
```
ingest "Zack is allergic to shellfish"        -> Stored, receipts=1
reopen spine                                  -> raw bytes identical, chain verifies on open
file assertion (zack, allergic_to, "shellfish", Claimed, raw:<id>#21..30, [1000, -))
lookup_current(1500)                          -> exactly that assertion, state+provenance+interval attached
re-ingest identical raw                       -> Replay, raw_len=1, receipts still 2
supersede @2000 (successor Proven, [2000, -)) -> original get == original (valid_to still None, byte-intact)
                                                 closed.valid_to_ms = 2000, same triple+provenance
                                                 link: successor -supersedes-> original
lineage(original)                             -> 3 assertions (original, closed, successor)
lookup_current(1500)                          -> closed version only
lookup_current(2500)                          -> successor only, state Proven
receipts                                      -> 3 envelopes, kinds [raw_stored, assertion_filed, assertion_superseded], verify_chain OK
reopen spine                                  -> all of the above persists, chain re-verifies
test result: ok. 5 passed; 0 failed (mneme-spine) / 4 passed; 0 failed (mneme-raw)
```

**Blockers / notes:**
- Erasure of assertions is enforced at the spine boundary (read/write filtering + re-file refusal + tombstone set): org-033 is insert-only with no delete op, so the underlying SQLite row remains in `graph.sqlite`. Every consumer reads through the spine, so the erased assertion is unreturnable through the only API that exists — but a future org-033 delete/tombstone op is the clean fix if raw-file access ever becomes a consumer path.
- Receipt `ts` is caller-supplied (store never reads a clock, org-033 doctrine).
