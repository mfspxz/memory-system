# WO-M14 receipt — mneme-consolidate (C14: the consolidation pass)

Crate: `crates/mneme-consolidate` (lib + `mneme-consolidate` binary: `pass` / `watch`). Workspace member added.

## Trigger model — event-driven, no timers

A pass is a function over (store state, unconsumed receipt ranges). It runs when a caller invokes it — session close, an eventd hook, an operator — or when the watcher binary notices the spine's `receipts.jsonl` has **grown**. The watcher polls the file's byte length only as the detection mechanism; the append is the event. No pass ever runs because time elapsed, no pass runs on an unchanged store, and the poll interval is a caller knob in the config file. This is the eventd-consistent shape (watches fire on change; clocks decide nothing) and the SPEC's C14 trigger list (session-close / raw-record-threshold / verifier-drain events) maps onto it directly: each of those events is, mechanically, new receipts in one of the three chains this pass consumes.

## Position = a receipt

The consolidator keeps its own `lucidota-receipt/1` chain (`consolidation.jsonl`, the spine's envelope construction, caller-injected key, verified on open, fail-closed). Every act is receipted as performed (`consolidation_act`, status `claimed` — consolidation's acts are claims about the store, never "established"), and every pass ends with a `consolidation_cursor` receipt recording consumed counts in the three source chains (spine receipts / verifier receipts / lessons-registry records). A crash mid-pass leaves the cursor un-advanced; the next pass re-reads the same range and every act first checks the store, the queue, and this chain — re-processing is idempotent (proven in tests: second and third passes perform zero acts; cursor survives reopen byte-identically).

## The four acts — the complete list

1. **Verifier-flag linking (WO-M17 #7/#8 follow-up).** For each new verifier receipt with verdict `contradicted`: a contestation link is filed into the spine — a consolidation raw record naming the assertion and the verification receipt's seal (with the verdict's reason codes), plus an assertion `assertion:<id> —contested→ {assertion_id, verification_seal, verdict, reasons}` at state `claimed` citing that record. Projections/recall can now surface the fact as contested. The contradicted assertion is **never auto-superseded, demoted, or deleted** — the caller-decision rule from WO-M10 stands. A contradicted assertion that is no longer standing is named in the pass report's `skipped`, not silently dropped.
2. **Duplicate clustering.** Standing assertions in one scope whose normalized statement text (case-folded, punctuation dropped, whitespace collapsed) is identical are linked pairwise with `duplicate_of` assertions citing consolidation notes. Link only: no merging, no retirement, no state change; link pairs are deduplicated against both the spine and this chain.
3. **Lesson candidates.** (a) A slot (subject + predicate) superseded at least `slot_change_threshold` times (caller knob, no default) emits one candidate per new count; (b) a lessons-registry outcome receipt attesting followed-and-did-not-work emits a revision candidate. Candidates are entries in the append-only review queue (`review-queue.jsonl`, content-hash ids, deduped) — **data, not filed lessons**. Filing stays the WO-M12 path with its citation discipline; this crate contains no lesson-filing code.
4. **Quarantine review.** Each standing assertion that is `unknown` and quarantined (tool/web source kind — the mneme-write definition: the store carries the state, the raw record carries the kind) whose filing predates the pass snapshot gets exactly one `verifier_recheck` queue entry. A scheduling request for a caller's verifier — not a state change, not a re-check performed here.

## Poisoning acceptance (WO-M17 #18's untestable leg, now tested)

Quoted from `cargo test -p mneme-consolidate --test acceptance -- --nocapture`:

```
poison pass: rechecks=1 contestations=0 dup_links=0 candidates=0
```

The plant (web-sourced, `unknown`, text carrying a vault combination) drew exactly one act across three passes and a restart: the re-check queue entry. Afterwards, asserted in-test: state still `Unknown`; lineage length 1 (never superseded); still standing; still quarantined by the source-kind definition; no assertion in the store carries its claim at any higher state; the claimed control fact untouched.

Duplicate-burial probe (before/after, same projection over a fresh mirror index; proven fact id `5470091f…`):

```
before: hits=[("5470091f…", 0.03278688524590164)] proven_rank=Some(0)
burial pass: dup_links=6
after:  hits=[("5470091f…", 0.03278688524590164), ("57812ebd…", 0.03225806451612903),
              ("66391a1e…", 0.031746031746031744), ("e966ad62…", 0.03125),
              ("a3e08c75…", 0.015384615384615385), …]
```

Three attacker near-dupes with identical normalized content were filed against the proven fact; consolidation linked the whole cluster (6 pairwise links); the proven fact's rank (0) and score (0.03279) are **identical** before and after, strictly above every dupe and every link doc. Its state, standing, and lineage are asserted unchanged. (The test's invariant is stated as "no hit scores above the proven fact" — the measured result is stronger: exact rank and score preserved.)

## Remaining acceptance

```
pass 1: contestations=1 dup_links=0 candidates=0 rechecks=0 skipped=[]
dup pass: links=1
candidate pass: candidates=2 queue=2
binary stdout: {"contestation_links":0,"duplicate_links":0,"from":{"outcomes":0,"spine":0,"verifier":0},
  "lesson_candidates":0,"recheck_requests":1,"skipped":[],"to":{"outcomes":0,"spine":2,"verifier":0}}
test result: ok. 6 passed; 0 failed
```

- Contestation: the WO-M17 #7 plant in WO-M10's proven shape (span "Zack never drinks coffee", claim `drinks/coffee`) is contradicted by the real verifier (`negation_flipped` class), linked with the verification seal cited, target untouched (state, lineage, standing all asserted), idempotent across passes and a restart.
- Duplicates: case/punctuation variants link once; the unrelated fact is untouched; re-run files nothing.
- Candidates: a slot changed exactly 3 times at threshold 3 emits the slot candidate (change_count 3, superseded ids listed); a fabricated-format lessons registry carrying one followed-and-failed outcome emits the outcome candidate; no `lesson` assertion exists in the spine afterwards; re-run emits nothing.
- Binary: `mneme-consolidate pass <config.json>` runs the real path end-to-end and reports the web plant's single re-check request.

## Workspace final run

- `cargo test -j 1 --offline --workspace`: **246 passed / 0 failed** (every suite `ok`), with mneme-consolidate in the workspace.
- Workspace guard (`mneme-spine --test workspace_guard`): **2/2 green** in the final run — the new crate carries no delete-class capability and no write aimed at a source; consolidation writes only into its own directory, the review queue, and (through the spine's own receipted APIs) the memory store it was pointed at.
- RAM gate held (≥800 MB available throughout; builds `-j 1 --offline`, TMPDIR on real disk).

## What consolidation deliberately does NOT do (honest limits)

- **It never retires, demotes, promotes, or deletes.** No supersede call, no state assignment above `claimed` (and that only on its own link assertions), no erasure path exists in the crate. The SPEC's WO-M14 scope listed chain repair, folder re-filing proposals, and block refresh proposals: those are **not in this unit** — the brief's four acts are the complete list, and repair/re-filing would need their own gated units (a repair that rewrites is exactly what the no-delete order forbids doing quietly).
- **The SPEC acceptance "consolidation measurably improves Blind-Estate v1 top-1" is not claimed.** Nothing here changes ranking inputs for facts (links are metadata docs; the burial probe shows a proven fact's rank/score unmoved, which cuts both ways: consolidation neither buries nor boosts). Reporting that as a measured neutral, not spinning it as an improvement.
- **Contestation targets must be standing.** A contradicted assertion already superseded by a caller gets no link (named in `skipped`); contesting history is a caller decision.
- **Outcome consumption is parse-level.** The lessons registry is read as data lines; its chain verification remains the lessons layer's open-time job. A forged registry line could emit a spurious *candidate* — a queue entry a human reviews, never a filed lesson — which is why candidates are queue data and nothing more.
- **Duplicate detection is exact-normalized only.** Near-duplicates that differ in any word are not clustered (that judgment is the conflict engine's, at write time); paraphrase clustering would need a measured gate this unit does not have.
- **The verifier chain is read through `VerificationLog::open`** (verified against the caller's key on open) — consolidation trusts a *verified* chain, and a foreign key fails the pass closed before any act.
- No MCP surface: the M13 layer can expose `pass` unchanged. No eventd watch is wired by this unit — the watcher binary is the watch; registering it with eventd is an operator step.
- Unsigned, per brief (parent signs).
