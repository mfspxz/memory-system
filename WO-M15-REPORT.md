# WO-M15 — Mem0 agent account stand-up + Blind-Estate v1 comparator

Run 2026-11-23 by the M15 lane. Driver: `crates/mneme-mem0-compare`
(Rust, this workspace) over org-039 (`ref-mem0-client`, V1 shapes).
Scoring: `mneme-bench`'s own `score_question` — the same code that
produced every other column on the harness. Result file:
`results/estate-v1_mem0_question.json`; per-hit mapping audit:
`results/estate-v1_mem0_mapping.jsonl`; raw search results and
org-039 receipts: `mem0-compare-state/` (`raw_results.jsonl`,
`progress.jsonl`, `receipts.jsonl`).

## Quota ledger (account first, spend second)

| Item | Figure | Source |
|---|---|---|
| Account type | Mem0 **Agent Mode**, unclaimed, agent-caller `lucidota` | CLI output at init |
| Default user_id | `user_c592d707e435` | CLI output at init |
| Key location | `~/.mem0/config.json`, mode **0600** (verified by stat) — value never printed or filed anywhere in this run | stat + config field inspection (values redacted) |
| Signup limit | 5 signups/day/IP — **1 used** | agent-signup doc |
| Adds quota | **10,000 / month** (free plan, first 30 days; Mem0 covers the extraction model in that window) | manual §4.9, from the provider docs snapshot |
| Retrieval quota | **1,000 / month** (same window) | manual §4.9 |
| Adds spent | **346** — 343 comparator + 2 probe (org-039 receipts) + 1 CLI smoke | `mem0-compare-state/receipts.jsonl` (345 adds, all `ok`) + CLI |
| Searches spent | **194** — 192 comparator + 1 probe (receipts) + 1 CLI smoke | receipts (193 searches, all `ok`) |
| Lists spent | **73** (probe + extraction-settle polls; all `ok`) | receipts |
| Total API calls | **613**, zero errors, zero 429s, zero quota walls | receipts + CLI |
| Remaining (arithmetic vs the docs' limits, **not** meter-read) | adds ≈ 9,654 of 10,000; retrievals ≈ 806 of 1,000 | computed |

Two honesty notes on this table. (1) An unclaimed agent account has
no dashboard, so no live usage meter exists to read — the quota
figures are the provider's documented free-plan limits, and
"remaining" is subtraction, not a reading. (2) Searches are counted
against the retrieval meter per the estate's standing assumption
(AGENT-USAGE.md); how list calls meter is undocumented, so they are
counted as general API calls only. After the 30-day covered window,
the documented free-plan terms change (bring-your-own-LLM-key raises
limits; without a key, adds error while searches continue) — that
transition is documented, not observed.

## Claim instructions for Zack (verbatim from the CLI)

The CLI prints this reminder on every command until the account is
claimed:

> "I set up a Mem0 memory account for you. Please claim it by
> running `mem0 init --email <your-email>` in your terminal — same
> API key, memories preserved, no disruption."

Mechanics, from the docs and the CLI help: install the CLI if it is
not present (`pip install mem0-cli` or `npm install -g @mem0/cli`),
then run `mem0 init --email <your-email>` **on this machine** — the
claim flow reads the existing Agent Mode config at
`~/.mem0/config.json`. The CLI emails a verification code and
upgrades the account in place; `mem0 init --email <your-email>
--code 123456` is the non-interactive form. The API key never
changes on claim and all memories transfer.

## Stand-up — what actually happened

1. `pip install mem0-cli` (system pip is PEP-668 managed, so:
   `pip install --user --break-system-packages mem0-cli`) →
   mem0-cli 0.2.13 at `~/.local/bin/mem0`.
2. First `mem0 init --agent --agent-caller lucidota` crashed inside
   httpx before any request was sent: this box's `no_proxy` env
   contains bracketed IPv6 entries (`[::1]`, `[fd8b:…]`) that httpx
   cannot parse as URL patterns (`Invalid port: ':1]'`). No account
   was consumed by the failed attempts. Fix: run the CLI with
   `no_proxy=localhost,127.0.0.1` (the egress proxy itself is
   unchanged). The REST fallback was therefore not needed — the CLI
   path worked.
3. `mem0 init --agent --agent-caller lucidota` → account created,
   config written mode 0600, default user_id above.
4. Smoke under the default user_id: `mem0 add` of a marker fact →
   event queued; after ~30 s `mem0 search` returned it ("User's
   comparator smoke probe marker is ZEPHYR-4419…", score 0.34).
   Add + search both proven on the account's own scope.

The REST/org-039 path was then used for everything else (the
comparator). Zack's trial scope (`user_id = "zack"`) was never
touched — every call in this run is on the agent account: the
default user for the CLI smoke, `blind-estate-v1` for the
comparator.

## Comparator design

- **Scope per scenario**, the Mem0 analogue of the harness's fresh
  system per scenario: `user_id = "blind-estate-v1"`,
  `run_id = <scenario slug>`. A pre-run probe verified the
  isolation before 343 adds rode on it: two conflicting probe facts
  ($28 vs $35 tour rate) filed under probe-a / probe-b runs landed
  as two separate memories, each run's list returned exactly its
  own, neither contained the other's value, and a run-scoped search
  returned only its own run's memory.
- **Filing (SPEC §5.1.5 bleed-free):** one fact per add call, per
  scenario in (date, id) order, statement text as a single user
  message, metadata `{scenario, stmt_id, stmt_date}` on every add.
  343/343 accepted, zero errors (≈5.4 min wall).
- **Extraction settle:** Mem0 extraction is async. Readiness was
  per-scenario list counts polled every 20 s until stable across
  two consecutive polls (settled at poll 5, ~100 s after filing):
  **352 extracted memories from 343 statements** (per scenario
  26–32) — extraction split some statements and, net, added 9.
- **Searches:** all 192 questions (the 167 answerable drive the
  headline rates; the 25 absent questions complete the result file
  exactly as the harness's own files carry them). Server default
  returned exactly 10 results in 185 of 192 searches; scoring
  truncates to the top 10 regardless, matching the harness rows.
- **Mapping returned memories → statement ids** (extraction
  rewrites text, so a mapping step exists and is audited per hit in
  `estate-v1_mem0_mapping.jsonl`, 1,893 hits): primary rule =
  origin metadata `stmt_id`, overridden by text match (token-set
  Jaccard over the scenario's statements, accept ≥ 0.22) when the
  text clearly points at a different statement, metadata winning
  near-ties. Rule counts: metadata 1,799 (95.0%),
  text-over-metadata 74, tie→metadata 20, unmatched 0. Sensitivity
  rows under metadata-only and text-only mappings are reported
  below; no conclusion changes under any of the three.

## The Mem0 column, beside the existing rows

Answerable n = 167; stale-first over the 84 current-type questions.
All rows computed by the same scorer on the same frozen set.

| System | top-1 | top-3 | R@10 | stale-first |
|---|---|---|---|---|
| **Mem0 (agent account, platform v1)** | **44.9%** | **82.6%** | **91.8%** | **46.4%** |
| MNEME hybrid, hashed encoder (WO-M04) | 61.1% | 78.4% | 78.9% | 6.0% |
| MNEME hybrid, NIM encoder (WO-M04C) | 63.5% | 81.4% | 82.8% | 6.0% |
| Floor: similarity baseline | 35.3% | 65.3% | 79.9% | 44.0% |
| Floor: BM25 baseline | 37.7% | 74.3% | 86.3% | 50.0% |

Mapping sensitivity (Mem0 only): metadata-only mapping →
44.9 / 85.0 / 95.4 / 45.2; text-only mapping → 39.5 / 76.0 / 84.6 /
41.7. The stale-first figure is 41.7–46.4% under every mapping —
the finding does not hinge on the mapping rule.

Per-type, primary mapping: current (n=84) top-1 48.8%, top-3
83.3%; past (n=47) top-1 36.2%, top-3 80.9%; multi (n=36) top-1
47.2%, top-3 83.3%.

**Reading of the column.** Mem0's recall depth is the best ever
measured on this harness — R@10 91.8% beats every MNEME row and
both floors, and its top-3 (82.6%) edges even the NIM-encoder
hybrid. Its top-1 (44.9%) beats both floors but trails MNEME by
~17–19 points. And its stale-first rate (46.4%) is floor-class —
statistically indistinguishable from the raw similarity baseline
(44.0%) and ~7.7× MNEME's 6.0%: on current-state questions Mem0
serves a superseded fact first nearly half the time. The mechanism
is visible in the run's own numbers: 352 memories out of 343
statements means superseding statements mostly extracted to *new*
memories alongside the old ones rather than replacing them, and
the ranking carries no temporal resolution. Mem0 finds everything
and knows nothing about what is still true. That is exactly the
division of labour the SPEC assumes: Mem0 as comparator and
optional mirror, never the store of record.

**Change detection is not scored for Mem0** — the platform exposes
no supersession decisions to count, so the result file records
`predicted: 0` against the set's 154 gold pairs rather than
inventing a number. Its change handling is visible only through
the stale-first row above.

## org-039 gaps found (named, worked around, not hidden)

1. **`SearchRequest` has no `top_k`.** The server default applied
   (10 in 185/192 searches; 3–9 in the rest, where fewer candidates
   existed). Scoring truncates to 10, so the rows are unaffected,
   but a caller cannot *ask* for a depth. The driver used org-039
   as-is; no REST bypass was needed.
2. **No event-status operation.** Extraction readiness was
   established by list-count stability polling instead of
   `get_event_status`. Workable, but it spends list calls (73)
   where a status endpoint would spend fewer.
3. **`run_id` is not echoed on returned records** (the field is
   null on every record) even though run-scoped list/search
   filtering demonstrably works, and a user-only list returned 0
   for memories filed under a run. All comparator reads were
   run-scoped by design; anyone reading this scope user-wide will
   see an empty store and must not conclude the data is absent.

## Honest limits

- Quotas are the provider's documented free-plan figures, not a
  meter reading (an unclaimed account has no dashboard). Spend is
  receipt-counted exactly; remaining is arithmetic.
- The comparator measures Mem0's extraction + search as a product
  on this set. The mapping step (metadata-first, text-audited) is
  the one judgement call in the pipeline; it is fully auditable in
  the mapping file and bracketed by the two single-signal rows.
- Filing was per-scenario in date order (the harness protocol),
  scenarios sequential — identical treatment to the MNEME rows.
- The optional WO-M15 mirror leg (one-way mirror of proven
  user-scope assertions into Mem0) was **not** run: there is no
  defined proven-assertion export set on the MNEME side yet, and
  inventing one to mirror would have spent quota on an undefined
  artifact. Named here as the open remainder, not silently dropped.
- Post-window behaviour of this agent account (day 31+) is the
  documented BYOK transition in §4.9 of the manual — stated, not
  observed.
