# MSX-136 — Portable mneme-export-v1 format with import --verify

- Acceptance (verbatim): "round-trip manifest sha256 matches and 100% of receipt hashes verify post-import."
- What was built: format tag `mneme-export-v1` over the MSX-127 archive mechanism (`crates/mneme-spine/src/archive.rs` — the manifest is timestamp-free, so a restored store re-derives a byte-identical manifest) and the `mneme-store export` / `mneme-store import --verify` CLI (`crates/mneme-spine/src/bin/mneme-store.rs`). Import restores with per-segment sha256 verification, re-derives the manifest from the restored store and compares its sha256 to the exported one, then verifies the full receipt chain under the store key.
- Run (fixture: a 25-assertion drill store, key `[0x2a;32]`; logs in `queue-exec-evidence/msx136/`):
  - export: 5 segments, chain_height=26, head seal `43795af1d65add…`, manifest sha256 `39760f14f42aa5b26ac9a1972b293528471c4d58973ff633f516d39ac9ca7bdc`
  - import --verify: `roundtrip_manifest_sha256` = the same `39760f14…` → **roundtrip_manifest_match=true**; **receipts_verified=26/26, receipts_verified_pct=100**; exit 0.
- Verdict: EXECUTED — both acceptance clauses proven in the run output.
