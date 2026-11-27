# WO-FIX-7 — Duplicate veto in mneme-conflict file_with_conflict (the FIX-6 untreated twin)

Date: 2026-11-23 · Treatment standard: reproduce → preserve before-evidence → smallest targeted change → prove defect gone → prove legitimate behaviour intact → full workspace → state the boundary.
Executed by: never-done-memory hook worker (fix + regression tests, ledger start seq 17844). Close-out (workspace run, receipt, signing) by main.

## Defect
`mneme_conflict::spine::file_with_conflict` (crates/mneme-conflict/src/spine.rs) returned early on ANY Duplicate outcome before looking for an effective supersession — the identical veto WO-FIX-6 fixed in mneme-folders' `file_with_folders`, named in the WO-FIX-6 receipt as the untreated twin. A successor filed as traffic first duplicates against its own copy while superseding its predecessor; the veto made the predecessor un-supersedable through this surface.

## Before-evidence
Pre-fix `crates/mneme-conflict/src/spine.rs` preserved at `~/workspace/memory-system-fix7-before/spine.rs`, sha256 ef3a2a5f6ea465e662a44ed9124e2f3cf6fa7f440f7120b45f5befaaa37c14cf (verified by main against the pre-fix tree).

## Reproduction (pre-fix)
New regression test `crates/mneme-conflict/tests/fix7_duplicate_veto.rs` (Blind-Estate shifts pair s5→s14 + rate control):
- `duplicate_decision_cannot_veto_a_decided_supersession` FAILED pre-fix exactly as predicted (superseded [] vs expected [old id]).
- `plain_duplicate_filing_still_suppressed` PASSED pre-fix (control: legitimate duplicate suppression intact).

## Change
Smallest targeted change, mirroring WO-FIX-6: compute `first_supersede` BEFORE the Duplicate check in `file_with_conflict`; Duplicate suppresses only when no supersession was decided. Doc comment updated; WO-FIX-7 comment in code.

## Proof
- Post-fix: fix7 tests 2/2 pass; full mneme-conflict package green (incl. 20 pair_suite + 2 spine_integration).
- Full workspace, re-run by main (cargo test --workspace --offline -j 1): **278 passed / 0 failed** = 276 (FIX-6 baseline) + 2 new fix7 tests. No regressions.
- Legitimate behaviour intact: the plain-duplicate control passes on both sides of the fix.

## Boundary
TEST-VERIFIED. Not OPERATIONALLY-VERIFIED — no deployment, no live-traffic evidence. With FIX-6 + FIX-7, both known instances of the duplicate-veto pattern are treated; the pattern itself is now a named audit item for future spine surfaces.
