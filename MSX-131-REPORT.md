# MSX-131 — Schema downgrade guard for the spine store

- Acceptance (verbatim): "opening a newer-format store with older code returns SchemaTooNew and mutates 0 files."
- What was built in `crates/mneme-spine/src/lib.rs`: `SCHEMA_VERSION = 1`; new stores are stamped with `schema.json` (`{"format":"mneme-spine-store","schema_version":1}`) at creation; `Spine::open` runs `check_schema` **before** the raw or graph layers are opened — a store declaring a higher version returns the new typed `SpineError::SchemaTooNew(u32)`. Legacy stores (receipts present, no schema file) are never retro-stamped, so the guard adds no mutation to existing stores.
- Evidence: integration test `schema_downgrade_guard_refuses_and_mutates_nothing` (`crates/mneme-spine/tests/msx_drills.rs`): create a store, rewrite its `schema.json` to version 999, snapshot every file's sha256, attempt open → `SchemaTooNew(999)`, re-snapshot → **snapshots identical (0 files mutated)**.
- Command + result: `cargo test -p mneme-spine -j 1 --offline --test msx_drills` → **3 passed / 0 failed**, including this test.
- Verdict: EXECUTED — acceptance proven by test.
