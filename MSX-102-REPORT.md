# MSX-102 — report

Order (QUEUE-NEXT-1000 Wave 5): "mneme-manual staleness: M17 #10
stays HELD (source-tamper detected, rebuild refused). Add
per-section fingerprints so an edited manual names WHICH
sections went stale instead of only the manual."

Acceptance (verbatim): "a deliberately edited source file
trips the check and names the stale section (M17 #10 stays
HELD under edits)."

Status check (2026-11-24): QUEUED in the board mirror
(rows_*.jsonl); no MSX-102 entry in ~/ledger/*.jsonl;
BUILD-STATE Addendum 19 silent on it. Not previously done:
the catalog recorded one sha256 per manual file, so
Catalog::load could only refuse the whole manual as
StaleCatalog — no section could be named.

What was built (crates/mneme-manual):

- `ManualEntry.section_hashes: Vec<SectionHash>` recorded
  at index time (serde default — pre-MSX-102 catalogs still
  load; their entries carry an empty list and fall back to
  the whole-file verdict).
- `Catalog::freshness_check()` — per manual: Fresh, or
  Stale { sections: Vec<String> } naming each section whose
  fingerprint no longer matches ("§2 Design (edited)"),
  plus "(removed)" / "(added)" sections; Unreadable when
  the source is gone.
- CLI: `mneme-manual check <store-dir>` prints one verdict
  line per manual and exits 1 when anything is not fresh.

Evidence:

- `cargo test -j 1 --offline -p mneme-manual --test freshness_check`
  → 3 passed: fresh manual reports Fresh; a body edit to
  section "Beta" reports Stale naming exactly
  "§2 Beta (edited)" and not the untouched section; a
  catalog whose recorded section hash is zeroed reports
  that section stale (the check itself cannot be blinded
  by a hand-edit).
- The M17 #10 hold itself is untouched: `Catalog::load`
  still refuses a tampered catalog as
  ManualError::StaleCatalog (re-proven by the MSX-103 and
  MSX-106 suites in this same wave).
- Production catalog, live run 2026-11-24:
  `./target/debug/mneme-manual check store/manual` →
  "fresh" for all manuals then in the catalog (7 at check
  time; 8 after MSX-105 landed), "check: 8 manuals, 8
  fresh, 0 not fresh", exit 0.

Verdict: EXECUTED. TEST-VERIFIED (integration tests +
live CLI run against the production catalog).
