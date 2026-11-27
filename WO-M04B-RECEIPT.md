# WO-M04B receipt — census D3 closure: spine enumeration + index persistence

Date: 2026-11-23. Worker: memory-track lane (WO-M04B).
Ledger: start seq 17769. Status: **complete at
TEST-VERIFIED** (ladder boundary in §7). This receipt is
unsigned — the parent signs.

## 1. The gaps, reproduced first (before-evidence)

Census D3 (BUILD-STATE.md) recorded two gaps. Both were
reproduced on the untouched tree before any change;
full text preserved at `.tmp/m04b/before-evidence.txt`
(2026-11-23T17:12:30Z):

- **(a) No spine enumeration API.** A probe example
  calling `assertion_count()` / `enumerate_assertions(..)`
  failed to compile with **E0599 ×2** — neither method
  existed. The only ways to read assertions back were
  per-id `get_assertion` and recall (query-shaped).
- **(b) Index state is session-only.** A probe test
  ingested s1/s2/s3 into an index over a temp spine,
  dropped the index, and reopened an index over the same
  spine dir: **doc_count 0 (was 3)** while the spine
  underneath held **6 receipts**. A reopened index started
  empty over a full store — the D3 finding exactly.

## 2. What changed (smallest targeted change)

**mneme-spine** (`crates/mneme-spine/src/lib.rs`):

- `Spine::assertion_count(&self) -> usize` — the store's
  assertion count (via the graph store's stats).
- `Spine::enumerate_assertions(&self, scope: Option<&str>)
  -> AssertionEnumeration` — a **streaming** iterator:
  assertions are fetched one at a time from the graph as
  the consumer pulls (no load-all). Order is receipt-chain
  order of first mention: an assertion is yielded when the
  chain first names it (at `assertion_filed`, or as the
  closed/successor/link id of an `assertion_superseded`
  receipt, after that receipt's original). Each item is
  the full sealed `Assertion` record — statement,
  provenance span, state, dates — the same record recall
  returns; there is no bare-fact path. The scope filter
  resolves each assertion's provenance raw record and
  matches its `scope`; an assertion whose raw record
  cannot be resolved is skipped under a filter (and
  yielded under `None`). A chain-named id missing from
  the graph yields one typed `SpineError::Store` item and
  ends the iteration — never a silent skip.

**mneme-index** (`crates/mneme-index/src/lib.rs`):

- `Index::save_state(&self, dir)` — writes
  `index-state.json` (format `mneme-index-state/1`) into
  a caller-supplied directory: every document (key,
  assertion id, raw id, scope, date, text, lifecycle
  state, embedding vector) plus the successor map. The
  payload carries a **sha256 seal** and the encoder tag.
- `Index::restore_state(&mut self, dir) ->
  Result<RestoreOutcome>` — `NoState` when no state file
  exists; otherwise fail-closed. Typed
  `IndexError::StateRefused` on: format mismatch, **hash
  mismatch**, encoder-tag mismatch, malformed entries,
  vector-dimension mismatch, or any document whose
  assertion/raw record is absent from the spine
  underneath (state is only valid over the spine it was
  saved from). Restoring into a non-empty index is
  `IndexError::Invalid`. All checks complete before any
  state is installed — a refused restore leaves the index
  untouched, and nothing is ever silently rebuilt.
- Vectors are restored from the state file, never
  re-embedded; the encoder tag is checked so vectors are
  never mixed across encoders.

**mneme-bench** (`crates/mneme-bench/src/systems.rs`,
`src/main.rs`): a `hybrid-reopen` system + a
`reopen-helper` subcommand implementing the §3 proof
ceremony. No existing system changed; the frozen hybrid
config is reused verbatim.

## 3. A defect the verification caught (and the fix)

The first round-trip test failed on an **untouched**
state file: recorded sha256 ≠ recomputed sha256. A probe
isolated the divergence to one float: save serialized an
f32 widened to f64 as `0.09205745905637741` (17 digits);
after a parse + re-serialize cycle the same value printed
as `0.0920574590563774` (16 digits) — serde_json's default
float parser can land one ulp off on 17-digit decimals,
so any seal computed over re-serialized float text is
unsound. (Two negative tests passed spuriously during
this window because hash-mismatch is also `StateRefused`;
the round-trip test is what caught it.)

Fix: the payload travels in the envelope **as a string**.
The seal is verified over the payload's exact bytes
before any parsing; no float is ever re-serialized on the
verify path. The tamper test still proves detection
(same-length, still-valid-JSON edit → `StateRefused`).

## 4. Proof

**New tests** (all green; names are the claims):

- `crates/mneme-spine/tests/m04b_enumeration.rs` (4):
  enumeration count **equals `assertion_count()`** on the
  same store (6 assertions: 3 filed + supersession triple);
  exact chain order `[a1, a2, a3, closed, successor,
  link]`; scope filter partitions user/work exactly;
  streaming pull (`take(2)`) then a fresh full pass
  repeats identically; empty spine enumerates empty.
- `crates/mneme-index/tests/m04b_persistence.rs` (6):
  round-trip restores `doc_metas()` exactly, successor
  links, and the top search hit; `NoState` on a fresh dir;
  tampered state → `StateRefused`; encoder-tag mismatch →
  `StateRefused`; state over a foreign (empty) spine →
  `StateRefused`; restore into a non-empty index →
  `Invalid`.

**Reopen reproduction (the headline property).** A new
bench system `hybrid-reopen` ingests exactly like the
frozen M04 hybrid; at its first search it (a) saves the
index state, records doc count + state-file sha256, and
drops the ingesting index; (b) spawns a **fresh OS
process** (`reopen-helper`) that restores the state over
the same spine and re-saves it — the re-save must be
**byte-identical** and the doc count equal, or the bench
panics; (c) restores the state into a fresh in-process
index and answers every search from it. Runs on
Blind-Estate v1 test split (freeze verified by the CLI):

| run | top-1 | top-3 | R@10 | stale-first | change R | change P | wrong |
|---|---|---|---|---|---|---|---|
| M04 recorded (`results/estate-v1_hybrid_question.json`) | 61.1 | 78.4 | 78.9 | 6.0 | 61.7 (95/154) | 52.8 (95/180) | 54 |
| control re-run, plain `hybrid`, this tree | 61.1 | 78.4 | 78.9 | 6.0 | 61.7 | 52.8 | 54 |
| **`hybrid-reopen` (restored index)** | **61.1** | **78.4** | **78.9** | **6.0** | **61.7** | **52.8** | **54** |

n = 167 answerable / 84 current-bearing, 192 questions.
Stronger than the aggregates: **all 192 per-question
records are byte-identical** between the recorded run and
both re-runs (machine-compared). Delta: **zero**. The
ceremony passed in all 12 scenarios; spot-check on
scenario 0: state file 280,922 bytes, 29 docs / 14
successor pairs, helper re-save sha256 identical to the
original file (`b613c6d6…`). Reopen run preserved at
`results/estate-v1_hybrid-reopen_question.json`.

## 5. Full workspace

Counting method (one method, both runs): sum of
passed/failed over every `test result:` line of
`cargo test -j 1 --offline`.

- Baseline (pre-change, this session): **256 passed /
  0 failed** — matches the FIX-5 close figure.
- Final: **272 passed / 0 failed.** Delta +16, fully
  accounted: +4 `m04b_enumeration`, +6 `m04b_persistence`
  (this WO), +6 `crates/mneme-head/tests/head2_tests.rs` —
  a concurrent lane's file (mtime 2026-11-23 17:21Z; not
  part of this WO) that landed in the shared workspace
  mid-session and passes.
- Process note: the first final run died with its exec
  session mid-compile (SIGTERM, no error in log — the
  same silent-kill pattern seen elsewhere on this box
  today). Re-run detached (`setsid`, done-marker file)
  to completion: **EXIT=0**.

## 6. What the consumers get

- WO-M16 (batch): pull-based enumeration —
  `spine.enumerate_assertions(Some(scope))` streams
  sealed assertions in chain order;
  `spine.assertion_count()` is the reconciliation target.
- Steering §13 / any restart-shaped consumer:
  `index.save_state(dir)` / `index.restore_state(dir)`
  with a sha256-sealed, encoder-tagged state file and
  typed refusals. Known scale note, stated plainly: the
  state file carries vectors inline (280,922 B for one
  29-doc scenario), so a full-corpus state file will be
  large, and restore cross-checks every document against
  the spine (O(n) spine reads). Both are acceptable for a
  batch consumer; neither is hidden.

## 7. Ladder boundary

**TEST-VERIFIED.** The properties are proven by the
workspace's own tests and by the bench reproduction
above. Not claimed: INTEGRATION-VERIFIED (no downstream
consumer — M16's full-corpus run, the §13 demonstration —
has run against these APIs yet) and nothing above it.
Those runs are the integration proof and remain owed.

## 8. Generation provenance

Per standing order, first drafts of the spine API, the
index persistence code, the bench system, and both test
files were generated by DeepSeek (`deepseek-chat` via the
estate DeepSeek CLI) and then integrated and verified
deterministically. Defects found in the drafts during
integration (all fixed before the green runs): receipt
payload nesting misread (ids live under `payload`, not
the envelope top level); a workspace-guard-banned token
(`truncate(`) in the state writer; a wrong `Date` import
path and a wrong intra-crate path in the bench draft; a
date-parse panic where the frozen system returns empty;
a nonexistent `SourceKind::Conversation` variant in the
test draft; and the float-seal defect in §3, which was in
the design the draft implemented and was caught by the
round-trip test, not by reading.
