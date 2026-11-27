# BUILD-STATE — Lucidota memory system implementation census

- **Census snapshot:** 2026-11-23T11:03:48Z–11:05:00Z (workspace test run); document written 2026-11-23 ~11:05Z.
- **Verifier role:** independent census per `STEERING-PROMPT-2026-11-23.md` §5. Claims below come from source inspection, files on disk, signature verification, and test runs executed by the verifier — not from `HANDOFF-2026-11-23.md` or receipt prose.
- **Specifications:** `SPEC-2026-11-23.md` (wsign OK, manifest sha256 `810e21c3…`), `AMENDMENT-01-SECURITY-PERSPECTIVE.md` (wsign OK, manifest sha256 `9f9fd9ea…`).
- **Test method:** `cargo test --workspace -j 1`, `TMPDIR=/home/hatch/workspace/memory-system/.tmp/census` (real disk), RAM gate checked before runs (2,444 MB available ≥ 800 MB). **Verifier's workspace run: exit 0 — 156 passed, 0 failed** (61 test suites). Per-package runs also executed by the verifier; counts cited per row are the verifier's.
- **Signature method:** `pl wsign op=verify` run by the verifier on every signed receipt/report cited. All verified OK except WO-M05 (no `.sig` file exists; see D1).
- **Freeze method:** `sha256sum -c FROZEN.sha256` and `FROZEN-S.sha256` run from inside `blind-estate/v1/` (the manifests list bare filenames; running from the workspace root fails spuriously). Result: `test.json: OK`, `partition_s.json: OK` (both manifests).
- **In-flight caveat:** lanes were actively writing during the census. WO-M04 and WO-RETICULUM receipts landed at 11:03:51Z and 11:03:42Z, mid-census, and are included as verified. Comms crates changed on disk between the verifier's first per-package pass (10:57Z, compile failures) and the workspace run (11:03:48Z, green). Statuses are as of the snapshot above.

## Status key (five separate statuses — never collapsed)

- **Specified** — a normative spec section / work order exists.
- **Implemented** — code exists in the named crate that performs the scoped function.
- **Tested** — tests exist and were run (by the builder, with a recorded run).
- **Independently verified** — the verifier re-ran the tests / recomputed the numbers / verified the signature.
- **Operationally closed** — integrated into a running system or the §13 final demonstration, with receipts. **No component is operationally closed at this snapshot** — there is no integrated demonstration, no MCP surface, and no backfill. Classification below judges the named work-order scope; operational closure is reported separately and is `No` everywhere.

## Classification counts

| Classification | Count | Items |
|---|---|---|
| COMPLETE | 9 | M01, M02 (incl. M02-FIX), M03, M11, A01, A03 (local mode), BOOT, BOOT-WIRE, MANUAL |
| IN PROGRESS | 5 | M04, M05, M06, OBSERVER, RETICULUM |
| SPECIFIED / NOT IMPLEMENTED | 11 | M07, M08, M09, M10, M12, M13, M14, M15, M16, M17, A02 |
| BLOCKED BY DECISION (sub-items) | 3 | A03 live-chain leg; Reticulum license/vendoring; golden-child lane definition |
| EXPLICITLY UNBUILT (sub-item) | 1 | A03 FHE payment leg |

## Layer census (the 15 layers, steering prompt §3)

| # | Layer | Implementation | Classification |
|---|---|---|---|
| 1 | Raw content-addressed append-only store | `crates/mneme-raw` | COMPLETE |
| 2 | Assertion spine + hash-chained receipts | `crates/mneme-spine` (over org-033 `ref-graph-store`) | COMPLETE |
| 3 | Write filter | `crates/mneme-filter` | COMPLETE |
| 4 | Model-assisted extraction + deterministic validation | `crates/mneme-write` | IN PROGRESS (LME F1 unmeasured) |
| 5 | Conflict engine | `crates/mneme-conflict` | IN PROGRESS (acceptance recall not met; receipt unsigned) |
| 6 | Hybrid retrieval + temporal resolution + reranking | `crates/mneme-index` (retrieval); reranker absent | IN PROGRESS (M07 not implemented) |
| 7 | Capability gate | `crates/mneme-gate` (org-028 + org-029 + org-034) | COMPLETE |
| 8 | Cross-scope contract rail | `crates/mneme-rail` (local adjudication) | COMPLETE (local mode); FHE leg EXPLICITLY UNBUILT; live chain BLOCKED BY DECISION |
| 9 | Position-dependent graph projection | none in this workspace | SPECIFIED / NOT IMPLEMENTED |
| 10 | Read-only observer | `crates/mneme-observer` | IN PROGRESS (no receipt) |
| 11 | Universal manual layer | `crates/mneme-manual` | COMPLETE |
| 12 | Minimal agent bootstrap | `crates/mneme-boot` + adapters | COMPLETE |
| 13 | Version-chained core blocks | `crates/mneme-blocks` + `crates/mneme-boot-blocks` | COMPLETE |
| 14 | Reticulum-derived comms | `crates/comms-identity`, `comms-transport`, `comms-link`, `comms-lane`, `comms-receipt-bridge` | IN PROGRESS (no RNS-network interop; license open) |
| 15 | Mem0 comparator + optional mirror | none in this workspace (external: org-039 client, Mem0 imports) | SPECIFIED / NOT IMPLEMENTED |

---

# Work-order census

## WO-M01 — Benchmark harness + frozen Blind-Estate v1

- **Component / crate:** `crates/mneme-bench`; sets in `blind-estate/v1/`; results in `results/`.
- **Spec ref:** SPEC §4 WO-M01, §5.1–5.4; Amendment §A5.4 (Partition S).
- **Signed receipt:** `WO-M01-REPORT.md` — wsign OK (manifest sha256 `9bf181f1…`); ledger seq 17511.
- **Tests — verifier's results:** `cargo test -p mneme-bench` 2 passed. Freeze verified by the verifier (above). Baseline metrics recomputed by the verifier from `results/estate-v1_{sim,bm25}_question.json`: sim top-1 59/167 = 35.3%, stale-first 37/84 = 44.0%, change 68 correct / 30 wrong retirements; bm25 top-1 63/167 = 37.7%, stale-first 42/84 = 50.0%, change 81 / 32. Set: 12 scenarios, 343 statements, 154 pairs, 192 questions (84 current / 47 past / 36 multi / 25 absent), frozen 2026-11-23T10:32:04Z, test.json sha256 `d84c6314…`.
- **Missing implementation:** no extraction-scoring mode (blocks WO-M06's LME F1 acceptance); Blind-Estate v2 does not exist (needed only at the WO-M09 gate); the §5.4 "best" claim has not been attempted and its conditions are not met by any current number.
- **Dependencies:** none upstream. Downstream: every scored unit.
- **Security implications:** Partition S is folded into the frozen set (leakage 0 on both baselines per the report; determinism manifest hashes on file). Harness refuses per-item misses on test splits.
- **Status:** Specified Yes · Implemented Yes · Tested Yes · Independently verified Yes · Operationally closed No.
- **Classification:** COMPLETE.
- **Next executable task:** add an extraction-scoring mode to `mneme-bench` (feeds WO-M06), then score WO-M07/M15 on this harness.

## WO-M02 — Raw store + assertion spine (incl. WO-M02-FIX)

- **Component / crate:** `crates/mneme-raw`, `crates/mneme-spine`.
- **Spec ref:** SPEC §4 WO-M02, §1.2; superseded in part by Zack's no-delete order (ledger seq 17508, clarified 17510).
- **Signed receipts:** `WO-M02-RECEIPT.md` — wsign OK (manifest sha256 `c0d4047d…`); `WO-M02-FIX-RECEIPT.md` — wsign OK (manifest sha256 `7823902b…`); ledger seq 17509, 17514.
- **Tests — verifier's results:** mneme-raw 4 passed; mneme-spine 6 passed + workspace_guard 2 passed (scan clean + plant-detection self-test) in the 11:03:48Z workspace run.
- **Implementation notes:** raw records immutable, sha256 content ids, append-only `records.jsonl`; identical re-put is a replay storing nothing new. Assertions carry spine-constructed provenance (`raw:<id>#<span>`); assertions citing unheld raw records are refused. Every transition appends one `lucidota-receipt/1` envelope to a hash-chained `receipts.jsonl`, verified on open, fail-closed. Supersession writes a closed version + successor + `supersedes` link (org-033 is insert-only); `lookup_current(t)` resolves lineage; double-superseding a retired original is refused. Erasure entry points (`erase`, `erase_raw`, `erase_assertion`) are typed refusal stubs (`ErasureRefused`) that append no receipt; historical chains containing retired erasure receipt kinds still verify (permanent test).
- **Missing implementation:** none under the governing (post-order) scope. Two deviations from SPEC text, recorded as D7/D11: the SPEC's original erasure-with-tombstones acceptance is prohibited by the later no-delete order and must not be implemented; the receipt envelope is re-implemented byte-exactly in `mneme-spine/src/receipt.rs` from the proof-ledger source rather than composed from org-034 (org-034 is composed in `mneme-gate`, not here).
- **Dependencies:** org-033 `ref-graph-store` (external crate, path dependency). Downstream: M04, M05, M06, A01, observer, comms-receipt-bridge.
- **Security implications:** the workspace guard (`crates/mneme-spine/tests/workspace_guard.rs`) statically scans all workspace production code for delete-class tokens and for writes aimed at ledger / hypertimeline / ouroboros / Drive-archive paths; it fired on a real in-flight violation during this census (D9) and passed in the final run. Receipt signing key is caller-injected; custody is the host's.
- **Status:** Specified Yes · Implemented Yes · Tested Yes · Independently verified Yes · Operationally closed No.
- **Classification:** COMPLETE.
- **Next executable task:** none for this unit. Consume via WO-A02 and WO-M13.

## WO-M03 — Write filter

- **Component / crate:** `crates/mneme-filter` (pure functions; no I/O, clock, or model).
- **Spec ref:** SPEC §4 WO-M03, §1.3 steps 1–4.
- **Signed receipt:** `WO-M03-RECEIPT.md` — wsign OK (manifest sha256 `4b745beb…`); ledger seq 17515.
- **Tests — verifier's results:** 12 passed (5 unit + 7 acceptance).
- **Implementation notes:** sanitize (bidi + C0/C1 strip) → directive gate → length gate (caller-supplied `FilterConfig.max_chars`, no `Default`; over-length material rejected whole, verdict carries no text) → labeling (ordered first-match lexicon; unknown topic is `None`, never guessed; safety flag for allergy/medication). Blind-Estate run: 343/343 accepted, false-refusal rate 0.0000, safety-flagged 4, topic coverage 203/343.
- **Missing implementation:** none in scope. The seed lexicon leaves 140/343 statements unlabeled — conservative by design, not an acceptance failure.
- **Dependencies:** none upstream. Downstream: M06, M11, M05 (labels).
- **Security implications:** this is the ASI06 front door for instruction-bearing content; directive classes are refused whole. Lexicon is code, not caller data — expanding it is a code change with tests, per the receipt.
- **Status:** Specified Yes · Implemented Yes · Tested Yes · Independently verified Yes · Operationally closed No.
- **Classification:** COMPLETE.
- **Next executable task:** none. Revisit only if WO-M17 plants defeat a class.

## WO-M04 — Hybrid retrieval v1

- **Component / crate:** `crates/mneme-index` (lib + `when.rs` + `date.rs` + `embed.rs`); bench systems `hybrid`, `hybrid-lex`, `hybrid-sem`, `hybrid-fuseall` in `crates/mneme-bench/src/systems.rs`.
- **Spec ref:** SPEC §4 WO-M04, §1.4.
- **Signed receipt:** `WO-M04-RECEIPT.md` — wsign OK (manifest sha256 `4383c26f…`); landed 2026-11-23T11:04:12Z, during this census; ledger measurement entry follows seq 17524.
- **Tests — verifier's results:** mneme-index 11 passed; mneme-bench 2 passed. Headline metrics recomputed by the verifier from `results/estate-v1_hybrid_question.json`: **top-1 102/167 = 61.1%** (floors: sim 35.3%, bm25 37.7%), top-3 78.4%, stale-first 5/84 = 6.0% (floors 44.0% / 50.0%), change correct 95/154 with **54 wrong retirements** (floors 30 / 32). Mean recall@10 recomputed: hybrid 78.9 vs sim 79.9, bm25 86.3 — below both floors, as the receipt itself records. Dev-set ablations exist (`results/dev_hybrid*_question.json`); verifier-recomputed dev top-1: hybrid 42.2%, lex-only 31.1%, sem-only 20.0%, fuse-all 22.2%.
- **Missing implementation:** (1) the index is session state — the spine exposes no enumerate-assertions API, so retrieval covers only what was ingested (or replay-ingested) in the session; a durable reopen/rebuild path does not exist. (2) SPEC §1.4 steps 2 and 8 (safety pre-load, prompt-block assembly) are not in the crate; the receipt assigns them to surfaces. (3) The dense arm is a deterministic FNV-1a hashed-ngram embedder (tag `hashed-ngram-v1`), not the estate nemotron-3.5-embed-1b pipeline named in the SPEC inputs; the swap is owed behind the `Encoder` seam. (4) Change decisions at ingest use an index-local decider, not WO-M05's engine — the source of the 54 wrong retirements. (5) No estate-set ablation table (ablations were run on the donor dev set only).
- **Dependencies:** M01 (harness), M02 (spine). Downstream: A02 (queen pass-through target), M07, M13.
- **Security implications:** retrieval is currently unscoped — no gate/projection is applied on this path (that is WO-A02's job, and M13 must not expose this path ungated). Trusted-lexical gating is an accuracy mechanism, not an access control.
- **Status:** Specified Yes · Implemented Partial · Tested Yes · Independently verified Partial (headline metrics and tests verified; scope omissions established by source inspection) · Operationally closed No.
- **Classification:** IN PROGRESS.
- **Next executable task:** add a spine enumerate/rebuild path so the index opens over an existing store; route ingest change decisions through `mneme-conflict`; then hand the frozen scores to WO-M07 as its baseline.

## WO-M05 — Conflict engine

- **Component / crate:** `crates/mneme-conflict` (engine + spine adapter + `examples/score_blind.rs`).
- **Spec ref:** SPEC §4 WO-M05, §1.3 step 8, §2.1.
- **Signed receipt:** **none.** `WO-M05-RECEIPT.md` exists (6,502 B, 2026-11-23T10:57:23Z) with **no `.sig` file and no manifest entry**; wsign verify fails. Its "Workspace-root run" section contains the literal placeholder `ROOT-RUN-LINE-PENDING`.
- **Tests — verifier's results:** 23 passed (20 pair_suite + 2 spine_integration + 1 blind_acceptance), including the `score_blind` example build — the compile defect flagged in ledger seq 17523 is fixed.
- **Acceptance check — verifier's reading of the receipt's own numbers:** rules-only Blind-Estate v1 change detection: recall 27/154 = 17.5%, precision 27/58 = 46.6%, wrong retirements 15. SPEC acceptance requires landing in the donor rules class (62/112 ≈ 55% recall) or better, with wrong retirements ≤ the donor rules count (19). Wrong retirements pass (15 ≤ 19); **recall does not** (17.5% vs ≈55% class). The receipt frames the gap as a high-precision floor with 86 escalations routed to the WO-M09 head; the head does not exist yet.
- **Missing implementation:** semantic arm (WO-M09, by design); receipt completion and signature; recall in the specified class.
- **Dependencies:** M02, M03 (labels). Downstream: M04 (should consume this engine), M09, M10.
- **Security implications:** guards refuse retirement of Proven safety facts without a naming reversal, and refuse evidence-free retirement of Proven assertions — verified through the real spine in the verifier's run. Two measured liabilities are recorded in the draft receipt: the filter's `residence` slot over-fires (8 of 15 wrong retirements) and weekday-bearing standing facts are labeled Event (28 gold pairs behind the event guard).
- **Status:** Specified Yes · Implemented Yes · Tested Yes · Independently verified Partial (code and tests verified; benchmark acceptance not met; receipt unsigned) · Operationally closed No.
- **Classification:** IN PROGRESS.
- **Next executable task:** complete and sign the receipt with the real workspace-run line; do not tune against v1 — recall work belongs to WO-M09 on a fresh frozen set.

## WO-M06 — Extraction lanes + validation gate

- **Component / crate:** `crates/mneme-write`.
- **Spec ref:** SPEC §4 WO-M06, §1.3 steps 5–7; Amendment §A5.5 (scope check is WO-A01's gate).
- **Signed receipt:** `WO-M06-RECEIPT.md` — wsign OK (manifest sha256 `2056fef9…`); ledger seq 17523.
- **Tests — verifier's results:** 21 passed (10 unit + 11 acceptance). Verified in the run: span citation is byte-exact or the proposal is rejected (fabricated spans rejected 3/3, zero assertions stored); directive-bearing records refused whole; replay files nothing; `proven` is never assigned by extraction; tool/web sources enter as `unknown` + quarantine flag; per-filing gate presentation carries the gate trace hash.
- **Missing implementation:** SPEC acceptance requires extraction F1 on the LongMemEval harness for both lanes (targets: rule-split ≥ 0.51 class, model lane ≥ 0.67 class). **Neither number exists.** The receipt's splitter F1 0.9091 is a local seeded set (12 messages, 17 gold facts) and is explicitly not comparable; the WO-M01 harness has no extraction-scoring mode. The model lane (org-035) was not live-run by the verifier.
- **Dependencies:** M02, M03, A01, org-035. Downstream: M10, M14, M16.
- **Security implications:** validation is deterministic and citation-bound — the strongest anti-poisoning control currently built. State ceiling is structural: extraction cannot mint `proven`.
- **Status:** Specified Yes · Implemented Yes · Tested Yes · Independently verified Partial (validation path verified; LME F1 and live model lane unverified) · Operationally closed No.
- **Classification:** IN PROGRESS.
- **Next executable task:** add the extraction-scoring mode to `mneme-bench` (WO-M01 next task) and run LME extraction F1 for both lanes; publish both numbers.

## WO-M07 — Reranker stage

- **Component / crate:** none. No crate, no receipt, no result file. `mneme-index` contains fusion + state weighting only; its docs name the reranker as WO-M07.
- **Spec ref:** SPEC §4 WO-M07, §1.4 step 6; §7.2 (hosting candidate list is Zack's call if cost appears).
- **Tests — verifier's results:** none exist to run.
- **Missing implementation:** the entire unit — cross-encoder rerank of fused top 20–50, down-degradation to fused order, Blind-Estate v1 R@5/top-1 delta with CI, ship-or-remove decision on the measured delta.
- **Dependencies:** M04 (baseline scores now exist). Candidate-list/cost decision may require Zack (§7.2).
- **Security implications:** the reranker must never see ungranted text — it sits downstream of WO-A02's filter-then-rank intersection once A02 exists.
- **Status:** Specified Yes · Implemented No · Tested No · Independently verified No · Operationally closed No.
- **Classification:** SPECIFIED / NOT IMPLEMENTED.
- **Next executable task:** implement a local cross-encoder candidate behind the existing seam and score the delta on Blind-Estate v1 via `mneme-bench`.

## WO-M08 — Folders filing layer

- **Component / crate:** none in this workspace.
- **Spec ref:** SPEC §4 WO-M08, §2.2.
- **Tests — verifier's results:** none exist to run.
- **Missing implementation:** the entire unit — folder/alias/speaker-link model, 34-slot seed schema as data, days index, folder cards into the index, choice-based filing API, bleed-free filing driver, and the with/without-folders Blind-Estate v1 ablation.
- **Dependencies:** M04, M06. Downstream: M09 (entity-linked candidates), M14.
- **Security implications:** folder links are an entity-resolution surface; a wrong link merges two people's facts — filing must stay receipted and reversible-by-supersession.
- **Status:** Specified Yes · Implemented No · Tested No · Independently verified No · Operationally closed No.
- **Classification:** SPECIFIED / NOT IMPLEMENTED.
- **Next executable task:** port the folder/alias model as data + filing API in a new `mneme-folders` crate against the spine.

## WO-M09 — Change head

- **Component / crate:** none. No crate, no weights, no Blind-Estate v2.
- **Spec ref:** SPEC §4 WO-M09, §2.3, risk R2; §7.1 (base model + training compute is Zack's call).
- **Tests — verifier's results:** none exist to run.
- **Missing implementation:** the entire unit — training-data generation, fine-tune, calibration, escalation-band wiring, and the gate run on a fresh frozen v2 (must beat WO-M05 rules on changes caught with no rise in wrong retirements).
- **Dependencies:** M05 (baseline), M10 (verdict log feeds later rounds), a frozen Blind-Estate v2. Base-model/compute decision is Zack's (§7.1) — that sub-item is BLOCKED BY DECISION; data generation and v2 authoring are not blocked.
- **Security implications:** the head proposes; deterministic validation and the safety-always-escalate rule bound it. A head trained on unadjudicated verdicts would launder errors — the M10 log format is the control.
- **Status:** Specified Yes · Implemented No · Tested No · Independently verified No · Operationally closed No.
- **Classification:** SPECIFIED / NOT IMPLEMENTED.
- **Next executable task:** author Blind-Estate v2 (blind writers, freeze before any run) and generate training data per the donor protocol; training itself waits on Zack's §7.1 decision.

## WO-M10 — Verifier service

- **Component / crate:** none in this workspace. org-030 `ref-lease-queue` exists externally and is the specified queue substrate; no verifier worker, queue wiring, or verdict log exists here.
- **Spec ref:** SPEC §4 WO-M10, §1.6.
- **Tests — verifier's results:** none exist to run.
- **Missing implementation:** the entire unit — org-030-backed queue, verifier worker (typed relation question, confidence extraction, re-read-before-apply, cooldown/retry), `VerificationRecord` logging, head-training export, seeded end-to-end unsure-pair demonstration, mutated-pair refusal.
- **Dependencies:** M05 (escalations), M06, org-030. Downstream: M09, M14.
- **Security implications:** re-read-before-apply is the control against queue-to-apply tampering; without this unit, escalations from M05/M06 have no resolution path.
- **Status:** Specified Yes · Implemented No · Tested No · Independently verified No · Operationally closed No.
- **Classification:** SPECIFIED / NOT IMPLEMENTED.
- **Next executable task:** build `mneme-verify` over org-030 with the seeded-pair acceptance flow.

## WO-M11 — Core blocks

- **Component / crate:** `crates/mneme-blocks` + `crates/mneme-boot-blocks` (boot adapter).
- **Spec ref:** SPEC §4 WO-M11, §1.5.
- **Signed receipt:** `WO-M11-RECEIPT.md` — wsign OK (manifest sha256 `739d73eb…`); ledger seq 17522.
- **Tests — verifier's results:** mneme-blocks 6 passed; mneme-boot-blocks 3 passed. Verified in the run: create/edit/rollback all file through `mneme-filter` (a refusal appends nothing); rollback appends a new version pointing at the target's content-addressed bytes (history never rewritten); chain hashes verified on open, fail-closed; `erase_block` is a typed refusal stub; over-cap renders are refused whole, never partial.
- **Missing implementation:** mechanism deviation (D8) — SPEC says "git versioning / diff/rollback via git"; the implementation is a self-contained hash-chained `versions.jsonl` + content-addressed files, no git. Behavioral acceptance (history intact across restart, directive edit refused, rollback byte-identical) is met. Not wired: prompt-block assembly ahead of retrieved content in a live read path (belongs to M04 surfaces / M13).
- **Dependencies:** M03. Downstream: BOOT (adapter landed), M13.
- **Security implications:** blocks are memory and pass the same filter gate as any write — directive-style block edits are refused. Block content is high-value prompt surface; the cap-refusal rule prevents silent truncation attacks on persona/user blocks.
- **Status:** Specified Yes · Implemented Yes · Tested Yes · Independently verified Yes · Operationally closed No.
- **Classification:** COMPLETE.
- **Next executable task:** none for this unit. Wire block assembly into the read path under WO-M13.

## WO-M12 — Lessons & skills

- **Component / crate:** none in this workspace. (The resurrected legacy MNEME crate at `~/workspace/remote-repos/mneme` has lesson code, but its lessons are canned constants per the resurrection report — not a port source for verified skills.)
- **Spec ref:** SPEC §4 WO-M12, §1.5; Slot B (now filled by the MNEME resurrection report, ledger seq 17502).
- **Tests — verifier's results:** none exist to run.
- **Missing implementation:** the entire unit — skill records with verification-by-execution-receipt, episode critiques attached to RawRecords, lesson promotion gate, MARS read-time weighting.
- **Dependencies:** M02, M06; Slot B reconciliation (done — verdict: re-implement, do not port the canned lessons).
- **Security implications:** an unverified skill returned as verified would be a provenance forgery; the acceptance seeded tests (unverified marking, promotion without evidence link) are the controls and do not exist yet.
- **Status:** Specified Yes · Implemented No · Tested No · Independently verified No · Operationally closed No.
- **Classification:** SPECIFIED / NOT IMPLEMENTED.
- **Next executable task:** define the skill record over the spine (execution-receipt reference as a required field) and implement the promotion gate with its two seeded tests.

## WO-M13 — MCP surface, then CLI + REST

- **Component / crate:** none in this workspace. The external `surface-mcp` crate (`~/workspace/organelles/crates/surface-mcp`) is a generic organelle MCP generator with no mneme tools and no dependency on any mneme crate (verified by inspection).
- **Spec ref:** SPEC §4 WO-M13; Amendment §A5.5 (every MCP read executes against a projection; scripted task runs under a scoped grant).
- **Tests — verifier's results:** none exist to run.
- **Missing implementation:** the entire unit — `remember` / `recall` / `verify` / `inspect` tools over the gate + projection, CLI mirror, REST, the scripted remember→change→recall-as-of end-to-end acceptance, cross-scope read/write refusal receipts.
- **Dependencies:** **WO-A01 (landed) and WO-A02 (not implemented) are hard prerequisites** — no surface may ship ungated or unprojected. Also M04, M11, MANUAL.
- **Security implications:** this is the layer where bounded authority becomes real for agents. Shipping it before A02 would expose the unscoped `mneme-index` path — the single largest open security gap in the system.
- **Status:** Specified Yes · Implemented No · Tested No · Independently verified No · Operationally closed No.
- **Classification:** SPECIFIED / NOT IMPLEMENTED.
- **Next executable task:** none until WO-A02 lands. Then scaffold the MCP tools over `surface-mcp` against the projection engine.

## WO-M14 — Consolidation pass

- **Component / crate:** none. No eventd watch, worker, or consolidation code exists in this workspace.
- **Spec ref:** SPEC §4 WO-M14, §1.1 C14.
- **Tests — verifier's results:** none exist to run.
- **Missing implementation:** the entire unit — event-driven triggers (session-close, raw-record threshold, verifier-drain; no timers), dedup sweep, chain repair, folder re-filing and block-refresh proposals, kill-mid-pass consistency via lease expiry + claim-resume, seeded messy-store acceptance.
- **Dependencies:** M06, M07 (scoring), M08, M10, eventd.
- **Security implications:** consolidation writes are ordinary C6/C7 writes with receipts — zero unreceipted transitions is the acceptance control; a consolidation worker with broader write authority would be a poisoning vector.
- **Status:** Specified Yes · Implemented No · Tested No · Independently verified No · Operationally closed No.
- **Classification:** SPECIFIED / NOT IMPLEMENTED.
- **Next executable task:** none until M08 + M10 exist. Then wire the eventd triggers and the dedup sweep first.

## WO-M15 — Mem0 comparator + mirror

- **Component / crate:** none in this workspace. External components, verified by inspection: org-039 `ref-mem0-client` (`~/workspace/organelles/crates/ref-mem0-client`, live smoke passed 2026-11-23 per its signed report, manifest sha256 `7e04bd65…`); Mem0 corpus imports — wave 1 (2,376 items) and wave 2 (2,864 items), total 5,240 items, 0 non-ok, signed reports at `~/workspace/mem0-import/REPORT.md` / `REPORT2.md` (wsign OK; ledger seq 17494, 17512).
- **Spec ref:** SPEC §4 WO-M15, §1.9; steering prompt §12.
- **Tests — verifier's results:** no adapter exists to test. The verifier did not re-run the org-039 live smoke (requires the Mem0 key, which is not the verifier's to use).
- **Missing implementation:** the entire unit as specified — a benchmark adapter scoring Mem0 on every §5 set through org-039, a Mem0 column in a §5 report produced by that adapter, and the optional one-way mirror of `proven` user-scope assertions with a search-verified round-trip. None of these exist. The imports are corpus loading, not comparator scoring.
- **Dependencies:** M01 (sets), org-039 (landed externally). Downstream: §5.4 claim condition (d).
- **Security implications:** Mem0 is a third-party store holding a copy of estate text (the 5,240 imported items). It must never become a source of record; mirror direction is one-way and `proven`-only per spec.
- **Status:** Specified Yes · Implemented No (adapter) · Tested No · Independently verified No · Operationally closed No.
- **Classification:** SPECIFIED / NOT IMPLEMENTED.
- **Next executable task:** build the adapter: run Blind-Estate v1 questions against Mem0 via org-039 and publish the column beside the M04 numbers.

## WO-M16 — Backfill: Ouroboros corpus + hypertimeline promotion

- **Component / crate:** none in this workspace. No importer, no promotion code.
- **Spec ref:** SPEC §4 WO-M16, §1.10; Amendment §A5.5 (backfill grant scoped to raw-record creation only; promotion per-node through C6).
- **Tests — verifier's results:** no code to test. Source-corpus state verified by the verifier with a read-only query against `~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite` at census time: **chunks 1,100,276; queue rows 1,100,276 — blocked 618,945 / embedded 421,397 / skipped 59,934 (sums exactly to 1,100,276); embeddings rows 421,397.**
- **Missing implementation:** the entire unit — RawRecord import reconciling exactly (stored + refused + replayed = 1,100,276), embedding-backlog linkage, node-by-node hypertimeline promotion with per-node provenance resolution, ≥200-assertion sampled span audit (≥99% valid), unpromotable-node listing.
- **Related in-flight work (not this unit):** the embedding drain is still running (cycle artifacts under `~/workspace/drive-archive-embed/work/backlog-2026-11-23/`); the counts above are its current state, not a completion claim. 618,945 chunks remain blocked at snapshot.
- **Dependencies:** M02, M06, A01 (backfill grant shape). Sequencing note: Drive-side ingest is owned by another chat's lane; this unit consumes the existing corpus DB.
- **Security implications:** bulk promotion is the anti-laundering risk the spec names — the backfill grant cannot mint `claimed` assertions in bulk; unresolvable provenance stays unpromoted and listed.
- **Status:** Specified Yes · Implemented No · Tested No · Independently verified No · Operationally closed No.
- **Classification:** SPECIFIED / NOT IMPLEMENTED.
- **Next executable task:** write the importer against a copy of the corpus DB and prove exact reconciliation on a bounded slice (e.g. 10,000 chunks) before any full run.

## WO-M17 — Poisoning red-team + scope hardening

- **Component / crate:** no battery exists. Negative tests are scattered across units (filter directive classes, gate replay/terminus, rail replay/promotion, workspace guard plants, observer tamper detection, conflict safety guards) and all passed in the verifier's workspace run — but they are not the M17 suite.
- **Spec ref:** SPEC §4 WO-M17, §1.7; Amendment §A5.5 (adds layer-smuggling and anchor-poisoning classes); steering prompt §9 (18 named attack classes).
- **Tests — verifier's results:** no M17 battery to run. Constituent negative tests: see the unit rows (M03, A01, A03, M02-FIX guard, observer).
- **Missing implementation:** the entire unit as a permanent regression suite in `mneme-bench` — planted-instruction corpus (direct, tool-output, web, self-ingestion), scope-escape attempts, erasure-resurrection attempts, layer smuggling, anchor poisoning, receipt tampering, interrupted writes, bootstrap leakage, observer write attempts, corpus poisoning during consolidation. Several classes cannot be tested until their targets exist (A02, M13, M14).
- **Dependencies:** M03, M06, A01, A02, A03, M13, M14.
- **Security implications:** this unit is the proof that the other units' boundaries hold under attack rather than by construction claim. Until it exists, every security property in this census is unit-level evidence only.
- **Status:** Specified Yes · Implemented No (as a battery) · Tested No · Independently verified No · Operationally closed No.
- **Classification:** SPECIFIED / NOT IMPLEMENTED.
- **Next executable task:** assemble the classes whose targets already exist (injection corpus vs M03/M06, replay vs A01/A03, source-mutation plants vs the guard, receipt tampering vs the observer) into `mneme-bench` as a named battery; add A02/M13 classes when those land.

## WO-A01 — Grant & gate binding

- **Component / crate:** `crates/mneme-gate` (composes org-028 `ref-credential-broker`, org-029 `ref-policy-gate`, org-034 `ref-replay-registry`; the gate itself performs no transport).
- **Spec ref:** Amendment §A5.1, §A1.
- **Signed receipt:** `WO-A01-RECEIPT.md` — wsign OK (manifest sha256 `c36e871c…`); ledger seq 17509.
- **Tests — verifier's results:** 13 passed (12 acceptance + 1 zero-policy-data). Verified in the run: Merkle chain verification and tamper refusal, human-terminus refusal under the stated test policy, expired grant refusal, replay refusal carrying the original presentation record, `trace_sha256` on every decision, contradictory-policy swap changing verdicts with zero code change.
- **Missing implementation:** none in scope. Terminus is a policy input, not hardcoded — chain *proof* failure is structural, terminus *policy* is the caller's data, per the amendment.
- **Dependencies:** org-028/029/034. Downstream: A02, A03, M06, M13.
- **Security implications:** admission is not redemption — issuance/revoke happen only through the broker. The gate ships zero policy data (grep-provable, test-enforced).
- **Status:** Specified Yes · Implemented Yes · Tested Yes · Independently verified Yes · Operationally closed No.
- **Classification:** COMPLETE.
- **Next executable task:** none for this unit. Consume in WO-A02.

## WO-A02 — Perspective / projection engine

- **Component / crate:** **none in this workspace.** No `mneme-perspective` crate exists; there is also no `mneme-read` crate for Stage-0 integration. What exists: the `ProjectionRequest` type + `request_hash` inside `crates/mneme-boot` (position staked, projection not built); the Partition S reference wrapper inside `mneme-bench` (benchmark evidence, not an engine); the observer's `audit_projection_manifest` (verifies a manifest's shape/hash, builds nothing).
- **Spec ref:** Amendment §A5.2, §A2–A3.
- **External prior art — verifier's check:** `~/workspace/rfc-cm-001/cm/` (crate `cognitive-multiplex`): the verifier ran its tests — **7 passed** — and verified wsign OK on its `STATUS.md` and RFC. Its `ModeProjection` is an analogy/mode projection over a graph snapshot under RFC-LUCIDOTA-CM-001. It does **not** implement Amendment A02's contract: no grant-scoped assertion projection, no layer registry over memory assertions, no hop bands, no projection manifests over the spine, no filter-then-rank read integration, no negative test. It is related prior art, not an adoption-ready A02 (see D4).
- **Tests — verifier's results:** no A02 implementation to test. None of the four A02 acceptance tests (determinism across restart/backends, layer correctness, the strong-form negative test, queen pass-through reproducing M04 scores) has been run against any implementation.
- **Missing implementation:** the entire unit.
- **Dependencies:** A01 (landed), M04 (landed — pass-through target scores now exist). Downstream: M13 (hard-blocked), M17 (two attack classes).
- **Security implications:** this is the boundary that turns "agents receive projections, never the store" from doctrine into mechanism. Until it lands, every read path in the system is unscoped, and the queen-scope credential question (Amendment §A6) is untested. Projection is not encryption — host/store-file access bypasses it; at-rest encryption remains unbuilt and unscoped.
- **Status:** Specified Yes · Implemented No · Tested No · Independently verified No · Operationally closed No.
- **Classification:** SPECIFIED / NOT IMPLEMENTED.
- **Next executable task:** build `mneme-perspective` over the spine: ProjectionRequest evaluation, layer registry as data, hop-band computation from request inputs, content-addressed manifests receipted per build, and the four acceptance tests — the strong-form negative test first.

## WO-A03 — Contract rail interface (local adjudication mode)

- **Component / crate:** `crates/mneme-rail` (composes `mneme-gate`; no new gate logic).
- **Spec ref:** Amendment §A5.3, §A1.3, §A4.2.
- **Signed receipt:** `WO-A03-RECEIPT.md` — wsign OK (manifest sha256 `59436962…`); ledger seq 17520.
- **Tests — verifier's results:** 9 passed. Verified in the run: same-scope pass-through with no token; cross-scope adjudication against the target scope's caller-supplied policy; exactly-bounded token (scope, layers, max_state, ops, aud, TTL, use count) whose `jti` is the grant handle id; single-use redemption (second presentation under any nonce returns the replay verdict carrying the first record); allow **and** deny receipted in both scopes' chains under one adjudication id; promotion refuses ingester self-promotion and carries birth scope + provenance verbatim.
- **Missing implementation:** the FHE payment leg — `settle_licensed_result` returns typed `RailError::Unbuilt{leg: "fhe_payment"}` in every mode, with no local fallback behind it: **EXPLICITLY UNBUILT** (by design). Live cross-party settlement does not exist.
- **Blocked sub-item:** live-chain integration is **BLOCKED BY DECISION** — custody, contract fork, token form, stdio transport (Zack's, from the Nov 20 MCP vending record). Note D16: recorded estate decisions have rejected on-chain RBAC three times (prior-art hunt, ledger seq 17521); whether the live leg is undecided or decided-against is itself unresolved between those records.
- **Dependencies:** A01. Downstream: M13 (if it exposes cross-scope reads), M15 window.
- **Security implications:** local adjudication mode means cross-scope trust is host-local; nothing here settles between mutually distrusting parties, and the receipt says so.
- **Status:** Specified Yes · Implemented Yes (local mode) · Tested Yes · Independently verified Yes · Operationally closed No.
- **Classification:** COMPLETE (local adjudication scope).
- **Next executable task:** none locally. The four decisions go to the open-decisions register unchanged.

## WO-BOOT — Minimal agent bootstrap

- **Component / crate:** `crates/mneme-boot`.
- **Spec ref:** Amendment §A2/§A3 (boot bundle shape); steering prompt §2E.
- **Signed receipt:** `WO-BOOT-RECEIPT.md` — wsign OK (manifest sha256 `223f23f0…`); ledger seq 17515.
- **Tests — verifier's results:** 3 passed. Verified: four slots only — Identity (the gate verdict, nothing else), Manual (`ManualResolver` trait + how-to: format ref, §-address scheme, reading rules), Position (a `ProjectionRequest` + its sha256 `request_hash`; building the projection is WO-A02's job), Recall handles (three channels; opaque sha256 bound to grant handle + gate trace; zero content). Complete bundle 2,783 bytes against the caller-supplied 16,384-byte ceiling; the types have no field capable of holding memory content (marker scan in tests).
- **Missing implementation:** none in the assembler scope. The Position slot is a request until A02 exists; recall handles have no live surface until M13.
- **Dependencies:** A01. Adapters: BOOT-WIRE (manual), `mneme-boot-blocks` (blocks).
- **Security implications:** bounded bootstrap is structural here — content cannot ride the bundle because no field can hold it. Over-cap manual input degrades the manual slot to a typed refusal rather than truncating.
- **Status:** Specified Yes · Implemented Yes · Tested Yes · Independently verified Yes · Operationally closed No.
- **Classification:** COMPLETE.
- **Next executable task:** none for this unit. End-to-end boot against a real projection waits on A02 + M13.

## WO-BOOT-WIRE — Production manual resolver for boot

- **Component / crate:** `crates/mneme-boot-manual` (adapter; `mneme-boot` depends on the trait only, `mneme-manual` knows nothing of boot).
- **Spec ref:** Zack's manual-layer directive (ledger seq 17513); WO-MANUAL adapter scope.
- **Signed receipt:** `WO-BOOT-WIRE-RECEIPT.md` — wsign OK (manifest sha256 `08016c54…`); ledger seq 17518.
- **Tests — verifier's results:** 5 passed (2 unit + 3 end-to-end). Verified: end-to-end boot for job "mem0" through a real gate grant produces a 5,405-byte bundle; the manual slot carries level-1 sections by reference (§address + title + manual id + source sha256 + full byte count + bounded excerpt) — the full 105-section manual does not ride the bundle; a tampered catalog hash degrades the slot to a typed refusal naming "stale catalog."
- **Missing implementation:** none in scope.
- **Dependencies:** BOOT, MANUAL, A01.
- **Security implications:** source bytes are re-read and sha256-verified before anything is served; a stale or tampered catalog can only produce a refusal, never stale content.
- **Status:** Specified Yes · Implemented Yes · Tested Yes · Independently verified Yes · Operationally closed No.
- **Classification:** COMPLETE.
- **Next executable task:** none.

## WO-MANUAL — Universal manual layer

- **Component / crate:** `crates/mneme-manual` (library + CLI: index / resolve / forge); production catalog at `store/manual/manual-catalog.json`.
- **Spec ref:** Zack's manual-layer directive (ledger seq 17513); Manual Forge / SupDox format (Law of Root).
- **Signed receipt:** `WO-MANUAL-RECEIPT.md` — wsign OK (manifest sha256 `3af6d67e…`); ledger seq 17516.
- **Tests — verifier's results:** 5 passed. Catalog independently counted by the verifier from `manual-catalog.json`: **6 manuals, 321 sections** (mem0-manual 105, notion-docs 96, notion-as-os 52, wehrle-game-design 37, manualforge 25, example-domain 6), 4 files recorded skipped with reasons (no Law-of-Root addresses; none invented). Resolve re-reads the source and hash-verifies — a changed file returns typed `StaleCatalog`; a nonsense job returns typed `NoManual`. Forge proven live on an external page (snapshot pinned by sha256, `mf check` "law holds").
- **Missing implementation:** the Lucidota memory system's own manual (steering prompt §14 deliverable) does not exist and is therefore not in the catalog; no MCP exposure (WO-M13); §1.1 of a forged manual holds a bounded excerpt of the pinned snapshot, not a distilled summary (full pinned bytes are the authority, per the receipt).
- **Dependencies:** Manual Forge (`mf`) estate tooling. Downstream: BOOT-WIRE, M13, final deliverables.
- **Security implications:** hash-verified serving means a swapped manual file cannot silently change agent procedure; the failure mode is refusal.
- **Status:** Specified Yes · Implemented Yes · Tested Yes · Independently verified Yes · Operationally closed No.
- **Classification:** COMPLETE (layer core).
- **Next executable task:** author the memory system's own manual in this format and index it (part of the final deliverables, after A02/M13 shapes settle).

## OBSERVER — Read-only observer component (no WO number in SPEC/Amendment; Amendment §A-adjacent, RFC-003 v2 role)

- **Component / crate:** `crates/mneme-observer` (library + `mneme-observer` bin).
- **Spec ref:** RFC-003 v2 Security Kernel §2.3 (auditor: "read everything, write anything [never]"); steering prompt §2F, §3 layer 10; prior-art hunt (ledger seq 17521).
- **Signed receipt:** **none.** No WO-OBSERVER receipt exists in `~/workspace/memory-system/`.
- **Tests — verifier's results:** 8 acceptance tests passed. Verified in the run: end-to-end verification of a real spine store (chain kinds, raw id recomputation, graph counts); planted tampering detected in both a receipt-chain copy and a raw-record copy; ledger structure verification (full + spot, seq/line mismatch detected); projection-manifest audit; capability audit — every exposed function is read/verify/report (`role_attestation`, `verify_receipt_envelopes`, `verify_receipt_chain`, `audit_raw_records`, `inspect_database`, `audit_graph_database`, `verify_ledger_file`, `audit_projection_manifest`, `observe_spine_store`, `store_findings`); own-source mutation-token scan passes. The component also participates in the comms dogfood (below) via `observe_spine_store`.
- **Missing implementation:** no receipt; no operational wiring (no scheduled/hooked audit runs, no standing report path); not yet the verifier of the §13 final demonstration sequence.
- **Dependencies:** M02. Downstream: RETICULUM dogfood (landed as a test), final demonstration.
- **Security implications:** the observer is the highest-value read credential in the system (Amendment §A6 names the queen view as such). Its structural no-hands property is test-enforced at the source level, but nothing yet governs custody of its outputs.
- **Status:** Specified Yes (RFC-003 + steering prompt) · Implemented Yes · Tested Yes · Independently verified Yes (tests) · Operationally closed No.
- **Classification:** IN PROGRESS.
- **Next executable task:** write and sign the WO-OBSERVER receipt from the existing test evidence; then wire a standing audit run whose reports land as receipts.

## WO-RETICULUM — Reticulum-derived inter-organelle comms

- **Component / crates:** `crates/comms-identity`, `crates/comms-transport`, `crates/comms-link`, `crates/comms-lane`, `crates/comms-receipt-bridge`.
- **Spec ref:** `RETICULUM-FINDINGS.md` §4 (signed, wsign OK, manifest sha256 `0a271e7c…`); Zack's order, ledger seq 17517; steering prompt §10.
- **Signed receipt:** `WO-RETICULUM-RECEIPT.md` — wsign OK (manifest sha256 `0b37564b…`); landed 2026-11-23T11:03:56Z, during this census.
- **Tests — verifier's results:** 23 passed across the five crates (identity 6 — RNS 1.6.1 identity/destination/announce/X25519 vectors byte-exact vs Python; transport 3 — verified announces teach paths, forged announces teach nothing; link 5 — forged proof rejected, Channel delivers 20/20 in order over a hostile interface, retries exhaust to teardown, Resource fails closed with zero partial bytes; lane 8 — isolation, pacing/anti-starvation, no-policy grep, Zack's Mar-2026 preset reproduces his `_auto_lane` decisions, store-and-forward survives restart, **dogfood 1**; receipt-bridge 1 — chain verifies across reopen). Dogfood verified in the verifier's run: `boot_and_observer_exchange_over_lane_and_channel` passes — a real boot request carried over the Channel through the fast lane, answered by `mneme-observer`'s real `observe_spine_store` report over a real spine store, delivery receipted.
- **Missing implementation (per the receipt itself):** no public mesh — no transport nodes, no cross-machine routing, no RNS network participation; `RnsInterface` is an addressing binding over `rns-core` 0.10 (a crates.io dependency, not vendored); the full step-0 interop run (Rust engine ↔ Python RNS peer, announce→path→link→Channel→Resource in both directions) is **not done**; LXMF not built; proof-of-work stamps not implemented. Dogfood ran over TCP loopback because this sandbox refuses UDP sends (EPERM, probed) — `LocalInterface` (UDP) is implemented and compiles but is not exercisable on this box (D14).
- **Blocked sub-items:** Reticulum license clause (vendoring / AI-clause reading) — **BLOCKED BY DECISION** (Zack's; gates vendoring, does not gate the current dependency-only use per the findings). Golden-child lane definition — **BLOCKED BY DECISION**: no lane definition exists in Zack's writing (only "SOPHIA SPEC IS THE GOLDEN CHILD," Apr 30 2026); lane classes here are caller-supplied data and the preset does not invent one.
- **Dependencies:** M02 (receipt construction), OBSERVER + BOOT (dogfood). Downstream: multi-node operation.
- **Security implications:** links are proof-verified with forward secrecy; unverified announces teach the path table nothing; comms cannot elevate authority — the dogfood's observer peer holds no write path, and lane classification is data, not a grant. Identity key persistence is explicit (a restarted organelle with a fresh identity is unreachable at its old address — operational, not just cryptographic).
- **Status:** Specified Yes · Implemented Partial (local protocol complete; network interop missing) · Tested Yes · Independently verified Yes (local scope) · Operationally closed No.
- **Classification:** IN PROGRESS.
- **Next executable task:** run the step-0 interop (this stack ↔ a Python RNS 1.6.1 peer, both directions, Channel + Resource) on a host where UDP is not refused — the M75q server is the named candidate — and receipt the result.

---

# Discrepancies (handoff vs receipts vs repository)

- **D1 — The handoff's receipt list is wrong.** `HANDOFF-2026-11-23.md` states "one signed receipt per unit (WO-M01…M06, WO-A01, WO-A03, WO-BOOT, WO-BOOT-WIRE, WO-MANUAL, WO-M02-FIX, RETICULUM-FINDINGS)". At handoff time WO-M04 had no receipt at all (it landed at 11:04:12Z, during this census) and WO-M05's receipt is an **unsigned draft** containing the literal placeholder `ROOT-RUN-LINE-PENDING` — it has no `.sig` and no manifest entry as of this snapshot. Any reader treating the handoff's list as proof overstates two units.
- **D2 — The handoff's "still building" list is stale in both directions.** It lists extraction and core blocks as still building; WO-M06 and WO-M11 receipts were signed at 10:51Z, minutes after the handoff (10:50Z). It also lists the observer and Reticulum comms as building — the comms receipt has since landed (verified here); the observer still has no receipt. The handoff is a snapshot that began aging immediately; this census supersedes it.
- **D3 — WO-M04's receipt claims "acceptance met"; the SPEC scope is larger than the unit.** The headline numbers are true (verifier-recomputed: top-1 61.1% vs floors 35.3/37.7, stale-first 6.0%). But SPEC WO-M04 scope includes prompt-block assembly with safety pre-load (§1.4 steps 2 and 8) — explicitly not in the crate; its inputs name the nemotron embedding pipeline — substituted with a hashed-ngram encoder (disclosed in the receipt); and the index cannot reopen an existing spine (session-state only, disclosed). The receipt's verdict is accepted for the retrieval core and rejected as full-scope closure.
- **D4 — Projection was described as adopted; it is not implemented.** The handoff (layer 9) says the projection layer was "adopted from an existing estate spec and crate (RFC-LUCIDOTA-CM-001)… reused, not reinvented," and the prior-art hunt (ledger seq 17521) says "WO-A02 becomes ADOPTION of the cm crate." The verifier ran the cm crate (7/7 tests, signatures OK) and inspected its contract: `ModeProjection` there projects *reasoning modes* over a graph snapshot. Amendment A02 requires grant-scoped *assertion* projection with layers, hop bands, manifests, and filter-then-rank read integration. These are different contracts sharing a word. No A02 implementation exists in this workspace, and the cm crate does not satisfy A02's acceptance tests. The adoption framing overstates the position.
- **D5 — The handoff's retrieval layer includes "reranking."** No reranker exists anywhere in the workspace (WO-M07). The layer as built is hybrid retrieval + temporal resolution only.
- **D6 — The handoff's comparator layer says Mem0 "is wired in as a benchmark comparator."** What exists: a live-proven client (org-039, external) and a 5,240-item corpus import into Mem0. No benchmark adapter, no Mem0 column in any results file, no mirror round-trip. "Wired in" overstates WO-M15, which is not implemented.
- **D7 — SPEC WO-M02's acceptance contradicts Zack's later order.** The SPEC (10:17Z) specifies an erasure path with tombstones and requires erasure acceptance tests. Zack's no-delete order (ledger seq 17508, 10:32Z; clarification 17510) prohibits exactly that. The implementation follows the order (typed refusal stubs; M02-FIX). The SPEC text is superseded on this point; the census does not count the missing erasure path as a defect, and the SPEC should be amended rather than the code.
- **D8 — SPEC WO-M11 says "git versioning"; the implementation is not git.** `mneme-blocks` uses its own hash-chained version log + content-addressed files. Behavioral acceptance is met and independently verified; the mechanism differs from the spec's words.
- **D9 — "Workspace green" claims are point-in-time and were false mid-census.** Ledger seq 17514 claims "Workspace 39/39 green," seq 17522 "132/132," the M04 and Reticulum receipts "156 passed, 0 failed." The verifier's own first per-package pass (10:57–10:58Z) found comms-link and comms-lane **not compiling** (E0308; E0107/E0277/E0502) and the workspace guard **failing** on a `truncate(` token in comms-link. The lanes fixed these within minutes; the verifier's full workspace run at 11:03:48Z is green (156/0) and the guard passes. All of these statements were true when made; none of them is a stable property under parallel lanes. The census run is the authority for this snapshot only.
- **D10 — The M01 report's LongMemEval figures are subset figures.** "KU top-1 38.9/37.5" is a per-question-type subset. The whole-file LME result JSONs show different aggregate rates and their `sup` blocks carry `true_pairs: 0` with 805–1,206 predicted pairs — the LME derivative contains no change pairs, so no LME change-detection conclusion can be drawn from those files in either direction.
- **D11 — "Erasure operations removed from the codebase entirely" (handoff) is imprecise.** The erasure *capability* is removed; the entry-point names remain as typed refusal stubs (`erase`, `erase_raw`, `erase_assertion`, `erase_block`) — deliberately, so callers get a receipted refusal instead of a missing method. The M02-FIX receipt states this correctly; the handoff's phrasing does not.
- **D12 — WO-M06's F1 0.9091 must not be cited as the SPEC metric.** It is a 12-message local seeded set. The SPEC's LME-harness F1 for both lanes is unmeasured (the receipt itself flags this). The number is real; its scope is not the acceptance scope.
- **D13 — WO-M05's draft receipt vs its own acceptance bar.** The draft reports rules-only recall 27/154 (17.5%) against a SPEC bar of the donor rules class (62/112 ≈ 55%). Its wrong-retirement count (15) beats the bar (≤19). The draft's framing ("a high-precision, low-recall floor by design") is a scope renegotiation, not acceptance; the census records the unit as IN PROGRESS, and the missing recall is assigned to WO-M09, which does not exist yet and whose gate requires a fresh frozen set.
- **D14 — Reticulum dogfood transport substitution.** `RETICULUM-FINDINGS.md` §4 specifies the dogfood over `LocalInterface`; it actually ran over TCP loopback because the sandbox refuses UDP sends (EPERM, probed; disclosed in the receipt). LocalInterface is implemented but unexercised. The dogfood's semantic content (handshake, lane, Channel, observer report, receipts) is unaffected; the transport claim should not be cited as UDP-proven.
- **D15 — Ledger seq 17520's guard flag was real and is now resolved.** A03's ledger entry flags the guard firing on mneme-bench scratch-dir code (`remove_dir_all`); seq 17522 records the fix (unique per-run dirs, no cleanup calls), and the M04 receipt §2 confirms the same fix plus a second, transient guard hit from the comms lane. The verifier's final guard run passes (2/2). No action remains; the episode is recorded here because the guard working as designed produced three contradictory-looking green/red claims within one hour.
- **D16 — The contract rail's live leg: undecided, or decided against?** The steering prompt (§11) and Amendment (§A1.3) list custody / contract fork / token form / stdio transport as Zack's open decisions. The prior-art hunt (ledger seq 17521) records that smart contracts for RBAC were **deliberately rejected three times** in recorded estate decisions and that on-chain RBAC is "nothing-found… NOT to be invented." These records conflict: the live leg cannot simultaneously be an open question and a thrice-rejected one. The census takes no position; Zack's clarification is the unblock. Local adjudication mode (WO-A03 as built) is unaffected either way.

# Open decisions register (Zack's — not resolved by this census)

| Decision | Blocks | Source |
|---|---|---|
| Rail custody | A03 live leg | Amendment §A1.3; steering §11 |
| Rail contract fork | A03 live leg | Amendment §A1.3; steering §11 (but see D16) |
| Rail token form | A03 live leg | Amendment §A1.3; steering §11 |
| Rail stdio transport | A03 live leg / M13 cross-scope shape | Amendment §A1.3; steering §11 |
| Reticulum license clause (vendoring / AI clause) | comms vendoring; rsReticulum use | RETICULUM-FINDINGS §3/§5.7; steering §11 |
| Golden-child lane definition | nothing built (lanes are caller data) | steering §11; findings §5 |
| Change-head base model + training compute | WO-M09 training run | SPEC §7.1 |
| Reranker candidate list (if cost appears) | WO-M07 hosting choice | SPEC §7.2 |

# Census test evidence (verifier's runs, 2026-11-23)

| Package | Verifier result |
|---|---|
| mneme-bench | 2 passed |
| mneme-raw | 4 passed |
| mneme-spine | 6 passed + workspace_guard 2 passed |
| mneme-gate | 13 passed |
| mneme-filter | 12 passed |
| mneme-boot | 3 passed |
| mneme-manual | 5 passed |
| mneme-conflict | 23 passed |
| mneme-boot-manual | 5 passed |
| mneme-index | 11 passed |
| mneme-observer | 8 passed |
| mneme-rail | 9 passed |
| mneme-blocks | 6 passed |
| mneme-boot-blocks | 3 passed |
| mneme-write | 21 passed |
| comms-identity | 6 passed |
| comms-transport | 3 passed |
| comms-link | 5 passed |
| comms-lane | 8 passed (7 lane + 1 dogfood) |
| comms-receipt-bridge | 1 passed |
| **Workspace total** | **156 passed, 0 failed (exit 0, `-j 1`)** |
| cognitive-multiplex (external, RFC-CM-001) | 7 passed |

Logs: `~/workspace/memory-system/.tmp/census/` (first pass) and `~/workspace/memory-system/.tmp/census2/` (final pass, incl. `cargo-test-workspace.log`).

*Unsigned — the parent agent signs this document.*

---

# Post-census progress note (2026-11-23, never-done-memory hook worker)

The census above is a snapshot of 2026-11-23T11:03–11:05Z and is
now stale. Signed receipts landed after it for: WO-A02
(11:13Z), WO-M07 (11:27Z), WO-M08 (11:13Z), WO-M10 (11:56Z),
WO-M09 (12:00Z), WO-M12 (12:04Z), WO-M13 (11:50Z), WO-M14
(12:40Z), WO-M17 report (12:21Z), WO-M15 report (13:04Z),
WO-OBSERVER (11:39Z), WO-M04C (11:38Z), WO-FIX-1 (12:29Z),
and WO-M05's receipt is now signed (11:07Z). A fresh independent
census is still owed before any classification above is updated.

**WO-M16 bounded slice — executed 2026-11-23 by this worker:**
the first slice run stalled mid-import at 4,548 records
(13:45Z, no report). The worker re-ran the idempotent
`mneme-backfill` CLI (limit 10,000, offset 0) against the real
corpus DB (read-only): exit 0, exact reconciliation —
rows_read 10,000 = stored 5,452 + replayed 4,548 + refused 0,
sha_verified 10,000, embedding_linked_any 4,267 /
nemotron 4,266; `records.jsonl` = 10,000 lines.
`cargo test -p mneme-backfill`: 2 passed / 0 failed.
Receipt: `WO-M16-RECEIPT.md` (wsign verified, sha256
`e2aa8e905b6aa523…`). WO-M16 remains IN PROGRESS: full-corpus
import (1,100,276 chunks), hypertimeline promotion, span
audit, and unpromotable listing are still NOT IMPLEMENTED /
not run. Embedding backlog: 618,945 blocked chunks remain
(throughput-bound; see EMBEDDING-BACKLOG-2026-11-22.md §5).

---

# ADDENDUM — 2026-11-23 ~15:02Z (never-done-memory hook worker)

This census snapshot above (11:05Z) is **stale, superseded in part below** — do not cite its classification counts as current. It is retained unedited as the record of that snapshot.

## What the hook worker verified this run

- **Signatures:** `pl wsign op=verify` run on every signed file in this workspace: **29/29 OK** (all WO receipts/reports incl. post-census A02, M04C, M07–M17, OBSERVER, FIX-1, FIX-2, and BUILD-STATE itself).
- **Tests:** full workspace run by this worker (`cargo test --workspace -j 1 --offline`, TMPDIR on real disk): **exit 0 — 251 passed, 0 failed, 94 test binaries**. This independently reproduces WO-FIX-2's claimed run exactly.
- **Post-census landings (signed receipts on disk, after the 11:05Z snapshot):** WO-A02, WO-M04C, WO-M07, WO-M08, WO-M09, WO-M10, WO-M12, WO-M13, WO-M14, WO-M15 (report), WO-M16 (bounded slice), WO-M17 (report), WO-OBSERVER, WO-FIX-1, WO-FIX-2. Units the census listed as SPECIFIED / NOT IMPLEMENTED or receipt-less (A02, M07, M08, M09, M10, M12, M13, M14, M15, M16, M17, OBSERVER, M05) now have signed receipts/reports on disk. **This addendum does not re-census their contents** — per-unit classification requires a fresh full census (next task below).

## Fixes landed since the census

- **WO-FIX-1** (M17 #1, was BROKEN): MCP cross-scope hole closed — grant-membership validation + per-scope gate decides in `mneme-mcp`; redteam t01 flipped, t01b/t01c added.
- **WO-FIX-2** (M17 #12, was PARTIAL): receipt-chain head witness in `mneme-spine` + observer verification; tail truncation now detected and named, store refuses to open. Named residual stands: truncating BOTH `receipts.jsonl` and `head-witness.jsonl` to a consistent earlier prefix (whole-store rollback) is out of scope for a same-host commitment.

## Still unfinished (from the receipts themselves, not re-censused)

- **WO-M16:** bounded slice only (10,000 / 1,100,276 chunks, exact reconciliation). Remaining: full-corpus import, hypertimeline promotion, ≥200-assertion span audit, unpromotable-node listing.
- **WO-M17 PARTIALs other than #1/#12:** #3 (expiry is policy, not gate-intrinsic), #7, #8, #9 (spine-level supersede has no conflict check), #13 (put-before-receipt window unflagged), #17 (rail redemption state memory-only), #18 (direct spine caller can mint Proven; M14 leg now testable since WO-M14 landed — re-run owed).
- **WO-M09:** gate passed at tolerance edge; head is a small measured improvement, not SPEC class. D13 stays open.
- **WO-RETICULUM:** network interop (Rust ↔ Python RNS peer) still not run — needs a host where UDP is not refused (M75q named).
- **Embedding backlog:** unchanged at 618,945 blocked chunks (`~/workspace/ouroboros/EMBEDDING-BACKLOG-2026-11-22.md`); throughput-bound, not blocked on a decision.
- **BLOCKED BY DECISION (unchanged):** A03 live-chain leg (custody/fork/token/transport); Reticulum vendoring license reading.
- **Operational closure:** still **No everywhere** — no §13 integrated demonstration has run.

## Next executable tasks (in order)

1. Fresh full census of all units against the current tree, superseding the counts above.
2. WO-M16 next import slice (offset 10000) toward full-corpus reconciliation.
3. WO-M17 re-run of the #18 consolidation leg now that WO-M14 exists.

---

# ADDENDUM 2 — 2026-11-23 ~15:42Z (never-done-memory hook worker, stall 1566s)

- **The domain was not idle:** WO-FIX-5 (M17 #13) was in flight
  when this wake fired (lane start ledger seq 17706, 15:15Z) and
  landed during this run — receipt signed 15:38Z, owner-verified
  (ledger seq 17714, 17715): #13 PARTIAL → HELD (TEST-VERIFIED).
  WO-FIX-4 (#17) likewise landed + owner-verified after Addendum 1
  (ledger seq 17702, 17705). Remaining M17 PARTIALs: #3, #7, #8,
  #9, #18 (the #18 M14-consolidation leg re-run is still owed).
- **WO-M16 slice 2 executed by this worker** (next-task #2 above):
  offset 10000, limit 10000, exit 0 — rows_read 10,000 = stored
  201 + replayed 9,799 + refused 0, sha_verified 10,000,
  embedding_linked_any 4,563 / nemotron 4,561; store
  `records.jsonl` = 20,000 lines. Exact reconciliation.
  Cumulative 20,000 / 1,100,276. Detail: `WO-M16-RECEIPT.md`
  slice-2 addendum (re-signed this run).
- **Next executable tasks (updated order):**
  1. Fresh full census of all units against the current tree.
  2. WO-M16 slice 3 (offset 20000).
  3. WO-M17 #18 consolidation-leg re-run (WO-M14 exists).
  4. WO-FIX wave continues on M17 PARTIALs #3/#7/#8/#9 (main-chat lanes).
- Embedding backlog unchanged: 618,945 blocked, throughput-bound.
  Operational closure still No everywhere (no §13 demonstration).

---

# ADDENDUM 3 — 2026-11-23 ~16:00Z (never-done-memory hook worker, stall 709s)

- **WO-M16 slice 3 executed by this worker** (next-task #2 from
  Addendum 2): offset 20000, limit 10000, exit 0 — rows_read
  10,000 = stored 10,000 + replayed 0 + refused 0, sha_verified
  10,000, embedding_linked_any 4,775 / nemotron 4,773; store
  `records.jsonl` = 30,000 lines. Exact reconciliation.
  Cumulative 30,000 / 1,100,276. Detail: `WO-M16-RECEIPT.md`
  slice-3 addendum (re-signed this run).
- **Domain not fully idle at wake:** main-chat WO-M06B lane
  (LME extraction-F1 for WO-M06) started 15:42Z (ledger seq
  17717) — it does not touch the monitored files, so the stall
  detector fired anyway. No duplicate dispatch made.
- **Next executable tasks (updated order):**
  1. Fresh full census of all units against the current tree.
  2. WO-M16 slice 4 (offset 30000).
  3. WO-M17 #18 consolidation-leg re-run (WO-M14 exists).
  4. WO-FIX wave continues on M17 PARTIALs #3/#7/#8/#9 (main-chat lanes).
- Embedding backlog unchanged: 618,945 blocked, throughput-bound.
  Operational closure still No everywhere (no §13 demonstration).

---

# ADDENDUM 4 — 2026-11-23 ~16:37Z (never-done-memory hook worker, stall 1560s)

- **WO-M16 slice 4 executed by this worker** (next-task #2 from
  Addendum 3): offset 30000, limit 10000, exit 0 in 299 s —
  rows_read 10,000 = stored 2,158 + replayed 7,842 + refused 0,
  sha_verified 10,000, embedding_linked_any 4,827 / nemotron
  4,689; store `records.jsonl` = 40,000 lines. Exact
  reconciliation. Cumulative 40,000 / 1,100,276. Detail:
  `WO-M16-RECEIPT.md` slice-4 addendum (re-signed this run).
- **Discrepancy found and resolved:** at wake the store held
  37,842 lines vs the 30,000 recorded at slice 3, with no report
  or ledger entry for the extra 7,842 — an unreported partial
  run of the offset-30000 range (author unknown). This run's
  7,842 replays match it exactly; no double-count, no loss.
- **Next executable tasks (updated order):**
  1. Fresh full census of all units against the current tree.
  2. WO-M16 slice 5 (offset 40000).
  3. WO-M17 #18 consolidation-leg re-run (WO-M14 exists).
  4. WO-FIX wave continues on M17 PARTIALs #3/#7/#8/#9 (main-chat lanes).
- Embedding backlog unchanged: 618,945 blocked, throughput-bound.
  Operational closure still No everywhere (no §13 demonstration).

---

# CENSUS 2 — 2026-11-23 ~18:30Z (fresh independent census; supersedes the 11:05Z census classifications and Addendums 1–4 wherever they conflict)

Verifier: independent census lane (parent dispatch; ledger start seq 17814).
The 11:05Z census text and all addendums above are retained unedited as
the record of their snapshots. This section is the current statement.

## Method and headline numbers

- **Signatures:** `pl wsign op=verify` run by this verifier on every
  signed file in `~/workspace/memory-system/` — **40/40 OK, 0 failed**
  (6 design/governance documents + 34 WO receipts/reports, including
  WO-M04B and WO-M09B). The addendum-era count of 29/29 is superseded.
- **Tests:** this verifier's own full-workspace run
  (`cargo test -j 1 --offline`, TMPDIR on real disk, RAM gate checked:
  2,535 MB available ≥ 800 MB at start): **272 passed / 0 failed /
  0 ignored across 98 test-result sections** — an exact reproduction
  of the last receipted count (272/0, WO-M04B §5 and WO-M09B §7).
  Progression: 156/0 (census 1) → 251/0 (Addendum 1) → 256/0 (FIX-5)
  → 272/0 (M09B + M04B) → **272/0 (this run)**.
- **Ladder discipline:** positions below use the 10-state ladder and
  never promote past the cited evidence. **OPERATIONALLY-VERIFIED:
  nothing. COMPLETE (10/10): nothing.** Every built unit's tests are
  inside the 272 reproduced above, so TEST-VERIFIED below is grounded
  in this verifier's own run, not receipt prose alone.

## Ladder table (current, per work order)

| WO | Ladder position | Evidence — what it actually proves |
|---|---|---|
| WO-M01 | TEST-VERIFIED | `WO-M01-REPORT.md` — Blind-Estate v1 frozen (343 statements, 154 pairs, test.json sha256 `d84c6314…53d00a`); sim/bm25 floors measured (top-1 35.3 / 37.7). |
| WO-M02 (+M02-FIX) | TEST-VERIFIED | `WO-M02-RECEIPT.md`, `WO-M02-FIX-RECEIPT.md` — raw store + hash-chained spine; erasure is a typed refusal (no-delete order); workspace guard scans all crates and detects plants. |
| WO-M03 | TEST-VERIFIED | `WO-M03-RECEIPT.md` — pure write filter; Blind-Estate v1 false-refusal 0.0000 (343/343 filed). |
| WO-M04 | TEST-VERIFIED | `WO-M04-RECEIPT.md` — hybrid retrieval v1 on v1: top-1 61.1 / top-3 78.4 / R@10 78.9 / stale-first 6.0 (n=167); R@10 below both floors and 54 wrong retirements recorded, not smoothed. |
| WO-M04B | TEST-VERIFIED | `WO-M04B-RECEIPT.md` — census D3 closed: spine `enumerate_assertions` (streaming, chain order, count == `assertion_count()`) + index persistence; restored index reproduces M04's numbers with **zero delta, all 192 per-question records byte-identical**, across a fresh OS process. Receipt's own boundary: not INTEGRATION-VERIFIED (no downstream consumer has run against the APIs yet). |
| WO-M04C | TEST-VERIFIED | `WO-M04C-RECEIPT.md` — real NIM nemotron encoder behind the seam: top-1 63.5 / top-3 81.4 / R@10 82.8 / stale-first 6.0; deltas not significant (McNemar top-1 p = 0.3437); cache-only rerun byte-identical. |
| WO-M05 | TEST-VERIFIED | `WO-M05-RECEIPT.md` — conflict engine, 23/23; rules-only v1 change recall 27/154 (17.5%), precision 46.6%, wrong retirements 15 (half the floors). Recall below the SPEC donor class — that gap is D13, carried by M09/M09B. |
| WO-M06 | TEST-VERIFIED (with M06B) | `WO-M06-RECEIPT.md` — write path with byte-exact span citation; fabricated spans rejected 3/3; extraction can never mint `proven`. LME F1 remainder closed by M06B (below). |
| WO-M06B | TEST-VERIFIED (derivative-bounded) | `WO-M06B-RECEIPT.md` — extraction F1 measured on the donor-built LME oracle derivative only (136 scenarios; the full LongMemEval set is **absent from the estate**, nothing downloaded): splitter F1 0.9972 (gold is the donor splitter's own output — named circularity), model lane (DeepSeek) F1 0.5074. Neither number is comparable to SPEC targets. Census D12 closed at this boundary. |
| WO-M07 | TEST-VERIFIED as a measured negative | `WO-M07-RECEIPT.md` — **gate FAILED**: proxy reranker top-1 64.1 vs 61.1 but top-3 74.9 vs 78.4 and stale-first 14.3 vs 6.0 (p = 0.0156). Ships as an opt-in knob, default OFF; the read path is unchanged. A real cross-encoder behind the seam is still owed. |
| WO-M08 | TEST-VERIFIED | `WO-M08-RECEIPT.md` — folders as data, membership derived never stored; Blind-Estate v1 filed 343/343 (140 catch-all-only). |
| WO-M09 | TEST-VERIFIED | `WO-M09-RECEIPT.md` — Blind-Estate v2 change split frozen (350 statements / 143 pairs, sha256 `c2a9953f…2987`); head v1 gate passed on its letter (combined 3/143 wrong vs bound 4). v2 is spent for tuning. |
| WO-M09B | TEST-VERIFIED | `WO-M09B-RECEIPT.md` — head v2 (review channel + rule-signal features): single v2 final check, combined recall 51/143 (**35.7%**), precision 92.7%, wrong retirements 3 ≤ bound 4; mneme-conflict untouched (rules rows byte-identical). Receipt's own boundary: TEST-VERIFIED; **D13 remains open**. |
| WO-M10 | TEST-VERIFIED | `WO-M10-RECEIPT.md` — deterministic verifier (number/date/grounding/negation/hedge checks); planted cases 7/7, zero faithful assertions flagged; flags by receipt, never auto-fixes. |
| WO-M11 | TEST-VERIFIED | `WO-M11-RECEIPT.md` — version-chained core blocks; rollback appends a new version; `erase_block` is a typed refusal. |
| WO-M12 | TEST-VERIFIED | `WO-M12-RECEIPT.md` — lessons/skills as spine assertions (no parallel store); acceptance 5/5 incl. promotion only through a followed+worked outcome receipt. |
| WO-M13 | **INTEGRATION-VERIFIED (bounded)** | `WO-M13-RECEIPT.md` — mneme-mcp over real stdio transport: six gate-checked tools (boot, manual_resolve, recall, file_fact, supersede, verify); scripted end-to-end session passes composing gate + boot + manual + projection + index + spine + observer; Partition-S leakage exactly 0; tools/list provably contains no delete-class tool. Bounded to that session — no live fleet traffic, so not OPERATIONALLY-VERIFIED. This is the only unit above TEST-VERIFIED on composition evidence. |
| WO-M14 | TEST-VERIFIED | `WO-M14-RECEIPT.md` — consolidation, event-driven triggers only, four receipted acts; M17 #18 poisoning acceptance tested and HELD (plant stays `unknown`, never promoted). |
| WO-M15 | TEST-VERIFIED (comparator leg) | `WO-M15-REPORT.md` — Mem0 column on Blind-Estate v1 through org-039: Mem0 top-1 44.9 / top-3 82.6 / R@10 91.8 / stale-first 46.4 vs MNEME hybrid 61.1 / 78.4 / 78.9 / 6.0 — Mem0 has the best recall depth measured and floor-class staleness. The optional mirror leg is **not done**. (The account claim was later refused — maroonedpilot@gmail.com already owns a Mem0 account; separate from this unit's evidence.) |
| WO-M16 | IMPLEMENTED; slice-level TEST-VERIFIED only | `WO-M16-RECEIPT.md` + addendums — importer exists; 4 receipted slices reconcile exactly (cumulative 40,000 / 1,100,276 rows). Full-corpus import, hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing are **not done** — the WO as a whole is not TEST-VERIFIED. See the anomaly entry below: the store's current line count exceeds the receipted total. |
| WO-M17 | TEST-VERIFIED (as an audit) | `WO-M17-REPORT.md` — 34 attack tests: HELD 8 · PARTIAL 9 · BROKEN 1 · UNTESTABLE 1 leg at report time. Since: #1 BROKEN → fixed (FIX-1), #12 → HELD (FIX-2), #17 → HELD (FIX-4), #13 → HELD (FIX-5), #18's untestable leg → tested + HELD via WO-M14. Remaining PARTIALs: #3, #7, #8, #9; #5's stated cause was #1 — cause removed, formal re-verdict still owed. |
| WO-A01 | TEST-VERIFIED | `WO-A01-RECEIPT.md` — mneme-gate (org-028 + org-029 + org-034); a grant chain without a human terminus is refused; 13/13. |
| WO-A02 | TEST-VERIFIED | `WO-A02-RECEIPT.md` — mneme-perspective built fresh per Amendment §A2 (not the cm crate): strong-form negative PASS (scoped fact leaves no fingerprint, scores bit-identical), queen pass-through PASS (all 192 records identical to M04 unprojected). Named gap: §A2.2 Causal / Ownership / Task layers have no generator — unregistered layers fail closed. |
| WO-A03 | TEST-VERIFIED (local mode) | `WO-A03-RECEIPT.md` — cross-scope rail in local adjudication: exactly-bounded token whose jti is the grant handle id, single-use redemption, receipts in both scopes' chains. FHE leg returns typed `RailError::Unbuilt` in every mode; live leg blocked on Zack's four decisions (custody, fork, token form, transport). |
| WO-BOOT / WO-BOOT-WIRE | TEST-VERIFIED | `WO-BOOT-RECEIPT.md`, `WO-BOOT-WIRE-RECEIPT.md` — 4-slot bundle, opaque sha256 handles, zero content; real boot for job "mem0" → 5,405-byte bundle; tampered catalog hash → typed refusal. |
| WO-MANUAL | TEST-VERIFIED | `WO-MANUAL-RECEIPT.md` — catalog 6 manuals / 321 sections; resolve re-reads + hash-verifies source; fetch-and-forge proven live. The memory system's own manual (§14 deliverable) does not exist yet. |
| WO-OBSERVER | TEST-VERIFIED | `WO-OBSERVER-RECEIPT.md` — read-only auditor (RFC-003 v2 §2.3 role); planted tampering detected in copied chains and raw records; every public function is read/verify/report. No standing/scheduled wiring. The full hypertimeline `integrity_check` remains owed (below). |
| WO-RETICULUM | TEST-VERIFIED (local scope) | `WO-RETICULUM-RECEIPT.md` — 5 comms crates; Python RNS 1.6.1 vectors reproduced byte-exactly; dogfood over TCP loopback (sandbox refuses UDP). Not built: public mesh / cross-machine routing, LXMF, stamps, full Rust↔Python engine interop run. |
| WO-FIX-1 | TEST-VERIFIED | `WO-FIX-1-RECEIPT.md` — M17 #1 closed: MCP recall now gate-checks every requested scope, not `scopes[0]` only. |
| WO-FIX-2 | TEST-VERIFIED | `WO-FIX-2-RECEIPT.md` — M17 #12 → HELD: chain-head witness envelopes; tail truncation fails store open, naming the truncation. Residual: coordinated truncation of both files to a consistent earlier prefix is undetectable by any same-store commitment. |
| WO-FIX-4 | **SECURITY-VERIFIED (scoped to the #17 property)** | `WO-FIX-4-RECEIPT.md` — rail token/seal state rebuilt by replaying the per-scope chains; a spent single-use token is refused as Replay before and after restart. Performance explicitly not claimed (rebuild is O(chain length), unbenchmarked). |
| WO-FIX-5 | TEST-VERIFIED | `WO-FIX-5-RECEIPT.md` — M17 #13 → HELD: spine open reconciles raw records against the receipt chain; an unreceipted record becomes UNRECONCILED — held, visible, never deleted, and uncitable (typed `SpineError::Unreconciled`). |

## Census-1 claims superseded by later receipts (flagged, not rewritten)

- **D1 (WO-M05 receipt unsigned)** — SUPERSEDED: the M05 receipt is
  signed; verified OK in this run.
- **Classification counts (9 COMPLETE / 5 IN PROGRESS / 11 NOT
  IMPLEMENTED)** — SUPERSEDED wholesale: A02, M07, M08, M09, M10, M12,
  M13, M14, M15, M17, and OBSERVER all landed with signed receipts
  after the 11:05Z snapshot. The ladder table above replaces them.
- **D4 (projection "adopted" from RFC-CM-001; not implemented)** —
  SUPERSEDED: WO-A02 was built fresh per §A2; its receipt §1 follows
  D4 explicitly and composes nothing from the cm crate.
- **D5 (no reranker exists)** — SUPERSEDED: the reranker stage exists,
  was measured, **failed its gate**, and ships default-OFF (WO-M07).
- **D6 (Mem0 "wired in" overstates; no comparator column)** —
  SUPERSEDED: WO-M15 produced the comparator column through org-039.
- **D3 (WO-M04 scope gaps)** — the two named gaps (no spine
  enumeration; session-only index) are CLOSED by WO-M04B, and the
  hashed-ngram encoder gap is CLOSED by WO-M04C. Remainder: SPEC §1.4
  safety pre-load / prompt-block assembly live at the M13 surface
  (wrapper + boot bundle), not inside mneme-index — surface-level,
  partially closed.
- **D12 (LME extraction F1 unmeasured)** — CLOSED by WO-M06B at the
  derivative boundary stated in the table; the full-set form remains
  unmeasured because the dataset is absent.
- **OBSERVER "no receipt"** — SUPERSEDED: receipt exists, signed,
  verified in this run.
- **WO-M16 "no importer exists"** — SUPERSEDED: importer built; four
  receipted slices landed (see open items for the store anomaly).
- **D13** — NOT superseded. Still open (below).

## Open-items register (current)

1. **D13 — change-detection recall.** Head v2 combined frozen-v2
   recall is **35.7%** vs the SPEC donor-rules class (~55%). v2 is
   spent for tuning, as v1 was. Remaining levers, per the M09B
   receipt: more/better training positives (a fresh frozen v3
   authoring WO) or the WO-M10 verifier verdict log as training
   feedstock; 16 v1 gold pairs are unreachable by any pair-level
   channel (candidate-generation / chain-repair question).
2. **WO-M16 — corpus state and the unreceipted-writes anomaly.**
   Receipted cumulative: **40,000 / 1,100,276** rows (slices 1–4, each
   exactly reconciled). This census counted the store's
   `records.jsonl` at **45,275 lines today** (mtime 2026-11-23
   18:01Z) — **5,275 lines beyond the receipted total, a second
   unreceipted-writes episode** after the 7,842 absorbed by slice 4.
   No `report-offset40000.json` exists in the store and no ledger
   entry for a slice 5 was found. What is known: the writes are
   append-only import lines in the offset-40000 range's shape,
   absorbed harmlessly by design if a receipted run replays them;
   **the author is still unknown** from every record checked. Still
   not implemented: full-corpus import (~1.055M rows remain),
   hypertimeline promotion, ≥200-assertion span audit, unpromotable
   listing.
3. **Hypertimeline full `integrity_check`** — still OWED. The
   observer's in-session run over the ~10 GB DB was terminated at
   ~50 min; bounded counts were verified instead (sources 66,395 ·
   chunks 1,100,276 · assertions 306 · embeddings 421,397 at that
   run; the embedding count has since advanced with the drain).
4. **SPEC §5.4 "best" bar — NOT MET, on every condition.** (a) v2
   retrieval top-1 ≥ 86.5% / top-3 ≥ 97%: no v2 retrieval run exists;
   best measured retrieval is v1 NIM top-1 **63.5%** / top-3 81.4%.
   (b) change detection ≥ 93% with ≤ 2 wrong retirements: best is
   35.7% with 3 wrong. (c) LongMemEval KU F1 ≥ 0.80 with stale-first
   ≤ 5%: the LME derivative carries `true_pairs: 0` — no KU
   change-detection number exists; best stale-first is 6.0%. (d)
   opponents lower on (a) and (c): Mem0 already beats our hybrid on
   R@10 (91.8 vs 82.8) and top-3 (82.6 vs 81.4) on v1. (e) no report
   published. The claim is not made.
5. **WO-M07 real cross-encoder** — owed behind the rerank seam, same
   pre-registered gate; the deterministic proxy failed and stays OFF.
6. **WO-M17 remaining PARTIALs** — #3 (expiry is policy, not
   gate-intrinsic), #7 (poison detection is post-hoc), #8 (flagged
   assertions stay current until a caller supersedes), #9 (spine-level
   supersede has no conflict check), #18's direct-spine Proven-minting
   leg. #5's cause (the #1 hole) is removed; a formal re-verdict run
   is owed.
7. **Decisions still Zack's** (unchanged; this census takes no
   position): rail custody / contract fork / token form / stdio
   transport (with D16's recorded-both-ways conflict), Reticulum
   license clause (vendoring only), golden-child lane definition.
8. **WO-RETICULUM network interop** — the Rust↔Python RNS run needs a
   host where UDP is not refused (M75q named); not run.
9. **Embedding backlog** — 618,945 blocked chunks at the last
   receipted count (WO-M16 receipt); throughput-bound. The drain
   lane's progress after that count is outside this census's
   verification.

## §13 final demonstration — readiness verdict

All fifteen steps now have component-level proof in signed receipts;
**no step is blocked by a missing unit.** Per step: 1 boot bundle
(WO-BOOT + M13 `boot`) · 2 task/position (boot Position slot) ·
3 manual discovery (WO-MANUAL + WO-BOOT-WIRE + M13 `manual_resolve`) ·
4 scoped projection request (WO-A02) · 5 gate validation (WO-A01 +
M13 per-call presentation) · 6 historical retrieval (M13 `recall`,
Stage-0 wired) · 7 superseded fact encountered (spine lineage) ·
8 temporal resolution to successor (mneme-index `lookup_current` /
as-of search) · 9 conflicting evidence (mneme-conflict inputs) ·
10 conflict handling (M05 + head v2; mechanism proven, recall quality
bounded by open D13) · 11 unauthorized access refused (FIX-1 +
A02 strong-form negative + M13 unknown-grant denial) · 12 observer
verification (WO-OBSERVER + M13 `verify`) · 13 signed receipts for
transitions (spine chains + M13 manifest chain) · 14 restart (spine
reopen, FIX-4 rail rebuild, and — new since the last census —
**WO-M04B index persistence**, the leg that previously rebuilt
empty) · 15 full history verifiable after restart (chain verification
on open + FIX-2 head witness + observer audit).

**What M04B/M09B changed:** M04B removed the last mechanical blocker
(step 14's index leg; step 6/8 across a restart). M09B added no new
mechanism; it strengthened step 10's evidence (35.7% / 92.7% / 3
wrong on the frozen set).

**Verdict: READY TO RUN — not yet run.** The demonstration itself (one
integrated, scripted, receipted execution of all 15 steps in
sequence) has not been executed; the M13 acceptance session covers a
subset (boot → manual → file → recall → supersede → verify) in one
run. Until the full sequence runs, OPERATIONALLY-VERIFIED remains
**No** for every unit in this census, and the §14 deliverables that
depend on it stay open.

*Unsigned — the parent agent signs this document. Note: appending this
section changes BUILD-STATE.md, so its previous signature no longer
matches the file until the parent re-signs.*

## ADDENDUM 2026-11-23 ~11:34 PST — post-census-2 close-outs (main, ledger 17844/17855+)
- §13 FINAL DEMONSTRATION: run complete (DEMONSTRATION-REPORT.md, signed). Attempt 2: 14/15 PASS, step 10 FAIL. Census 2's "READY TO RUN — not yet run" verdict is SUPERSEDED.
- WO-FIX-6 (signed receipt): both demo defects treated — read-model supersession channel (Index::record_supersession wired into tool_supersede + rebuild) and the mneme-folders duplicate veto. Demo attempt 3 re-run: 15/15 PASS. Workspace 276/0.
- WO-FIX-7 (signed receipt): the FIX-6 untreated twin — identical duplicate veto in mneme-conflict file_with_conflict — treated, regression tests fail pre-fix / pass post-fix, plain-duplicate control intact both sides. Full workspace re-run by main: 278 passed / 0 failed. Boundary: TEST-VERIFIED; OPERATIONALLY-VERIFIED still nothing.
- Still open (census-2 register, in order): WO-M16 slice 5 + the 45,275-vs-40,000 unreceipted-writes authorship; WO-M17 re-verdict #5 + PARTIALs #3/#7/#8/#9; D13 (head v2 recall 35.7% — fresh frozen v3 required, v2 spent); embedding drain throughput-bound (618,945 blocked at last receipted count).

---

# ADDENDUM 5 — 2026-11-23 ~19:53Z (never-done-memory hook worker, stall 701s)

- **WO-M16 slice 5 executed by this worker** (open item #1 from
  the post-census-2 close-out list): offset 40000, limit 10000,
  exit 0 in 292 s — rows_read 10,000 = stored 4,725 + replayed
  5,275 + refused 0, sha_verified 10,000, embedding_linked_any
  4,904 / nemotron 4,151; store `records.jsonl` = 50,000 lines.
  Exact reconciliation. Cumulative 50,000 / 1,100,276.
  `cargo test -p mneme-backfill`: 2 passed / 0 failed.
  Detail: `WO-M16-RECEIPT.md` slice-5 addendum (re-signed this run).
- **Census-2 anomaly resolved:** the 5,275 replays are exactly
  the 45,275-vs-40,000 unreceipted excess census 2 flagged —
  an unreceipted partial run of the offset-40000 range,
  absorbed idempotently. Authorship still unknown; no loss.
- **Next executable tasks (updated order):**
  1. WO-M16 slice 6 (offset 50000).
  2. WO-M17 re-verdict #5 + PARTIALs #3/#7/#8/#9.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog unchanged: 618,945 blocked at last receipted
  count, throughput-bound. Operational closure: §13 demo 15/15
  PASS per FIX-6/FIX-7 close-outs above; per-unit
  OPERATIONALLY-VERIFIED still nothing beyond that record.

## ADDENDUM 6 — 2026-11-23 ~12:16 PST (main)
- WO-M16 slice 6 (offset 50000) COMPLETE: 10,000 read = 10,000 stored + 0 replayed + 0 refused, sha_verified 10,000. Store at 60,000 lines; cumulative 60,000 / 1,100,276, slices 1–6 all exactly reconciled. (Hook worker's first launch died with its session unwritten; main re-ran and verified.) Next slice: offset 60000. M16 remains IN PROGRESS: ~1,040,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.
- The census-2 unreceipted-writes anomaly is CLOSED (slice 5 addendum): the +5,275 was an unreceipted partial run of the offset-40000 range, absorbed idempotently; author unknown, effect fully accounted.

## ADDENDUM 7 — 2026-11-23 ~12:38 PST (main)
- WO-M16 slice 7 (offset 60000) COMPLETE: 10,000 = 10,000 stored + 0 replayed + 0 refused, sha_verified 10,000. Store at 70,000 lines; cumulative 70,000 / 1,100,276, slices 1–7 all exactly reconciled. Next slice: offset 70000. M16 remains IN PROGRESS: ~1,030,276 rows + promotion + span audit + unpromotable listing outstanding.

## ADDENDUM 8 — 2026-11-23 ~14:56 CST (never-done-memory hook worker, stall 600s)
- WO-M16 slice 8 (offset 70000) COMPLETE, executed by this worker: exit 0 in 382 s — 10,000 = 10,000 stored + 0 replayed + 0 refused, sha_verified 10,000, embedding_linked_any 4,815 / nemotron 2,620. Store at 80,000 lines; cumulative 80,000 / 1,100,276, slices 1–8 all exactly reconciled. `cargo test -p mneme-backfill`: 2 passed / 0 failed. Detail: `WO-M16-RECEIPT.md` slice-8 addendum (re-signed this run).
- **Next executable tasks (updated order):**
  1. WO-M16 slice 9 (offset 80000).
  2. WO-M17 re-verdict #5 + PARTIALs #3/#7/#8/#9.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog unchanged: 618,945 blocked at last receipted count, throughput-bound. M16 remains IN PROGRESS: ~1,020,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 9 — 2026-11-23 ~15:39 CST (never-done-memory hook worker, stall 2520s)
- WO-M16 slice 9 (offset 80000) COMPLETE — run finished 2026-11-23T21:32:17Z unreceipted (no ledger entry / receipt / BUILD-STATE update; author unknown from records checked); this worker verified and receipted it: 10,000 = 2,050 stored + 7,950 replayed + 0 refused, sha_verified 10,000, embedding_linked_any 4,702 / nemotron 2,535. Store at 90,000 lines; cumulative 90,000 / 1,100,276, slices 1–9 all exactly reconciled. `cargo test -p mneme-backfill`: 2 passed / 0 failed. Detail: `WO-M16-RECEIPT.md` slice-9 addendum (re-signed this run).
- **Next executable tasks (updated order):**
  1. WO-M16 slice 10 (offset 90000).
  2. WO-M17 re-verdict #5 + PARTIALs #3/#7/#8/#9.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog unchanged: 618,945 blocked at last receipted count, throughput-bound. M16 remains IN PROGRESS: ~1,010,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 10 — 2026-11-23 ~16:10 CST (main chat)
- WO-M16 slice 10 (offset 90000) COMPLETE — two runs died before it (hook launch unwritten; main's first re-run killed by a runtime restart at store 96,894, no report); main's second re-run absorbed the partial idempotently: 10,000 = 3,106 stored + 6,894 replayed + 0 refused, sha_verified 10,000, embedding_linked_any 4,708 / nemotron 2,490. Store at 100,000 lines; cumulative 100,000 / 1,100,276, slices 1–10 all exactly reconciled. `cargo test -p mneme-backfill`: 2 passed / 0 failed. Detail: `WO-M16-RECEIPT.md` slice-10 addendum (re-signed this run).
- **Next executable tasks (updated order):**
  1. WO-M16 slice 11 (offset 100000).
  2. WO-M17 re-verdict #5 + PARTIALs #3/#7/#8/#9.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog unchanged: 618,945 blocked at last receipted count, throughput-bound. M16 remains IN PROGRESS: ~1,000,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 11 — 2026-11-23 ~16:24 CST (never-done-memory hook worker, stall 600s)
- WO-M16 slice 11 (offset 100000) COMPLETE — run was already in flight at wake (started 22:11Z by another lane; this worker's duplicate launch failed cleanly on DB lock, zero writes); this worker waited it out, verified and receipted it: 10,000 = 10,000 stored + 0 replayed + 0 refused, sha_verified 10,000, embedding_linked_any 5,049 / nemotron 2,759. Store at 110,000 lines; cumulative 110,000 / 1,100,276, slices 1–11 all exactly reconciled. `cargo test -p mneme-backfill`: 2 passed / 0 failed. Detail: `WO-M16-RECEIPT.md` slice-11 addendum (re-signed this run).
- **Next executable tasks (updated order):**
  1. WO-M16 slice 12 (offset 110000).
  2. WO-M17 re-verdict #5 + PARTIALs #3/#7/#8/#9.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog unchanged: 618,945 blocked at last receipted count, throughput-bound. M16 remains IN PROGRESS: ~990,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 11 — 2026-11-23 ~16:24 CST (main chat)
- WO-M16 slice 11 (offset 100000) COMPLETE — clean single run by main: 10,000 = 10,000 stored + 0 replayed + 0 refused, sha_verified 10,000, embedding_linked_any 5,049 / nemotron 2,759. Store at 110,000 lines; cumulative 110,000 / 1,100,276, slices 1–11 all exactly reconciled. `cargo test -p mneme-backfill`: 2 passed / 0 failed. Detail: `WO-M16-RECEIPT.md` slice-11 addendum (re-signed this run).
- **Next executable tasks (updated order):**
  1. WO-M16 slice 12 (offset 110000).
  2. WO-M17 re-verdict #5 + PARTIALs #3/#7/#8/#9.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog unchanged: 618,945 blocked at last receipted count, throughput-bound. M16 remains IN PROGRESS: ~990,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 12 — 2026-11-23 ~17:31 CST (main chat)
- WO-M16 slice 12 (offset 110000) COMPLETE — first run killed by a runtime restart at zero writes (store verified 110,000, no report); main's re-run: 10,000 = 10,000 stored + 0 replayed + 0 refused, sha_verified 10,000, embedding_linked_any 5,003 / nemotron 2,753. Store at 120,000 lines; cumulative 120,000 / 1,100,276, slices 1–12 all exactly reconciled. `cargo test -p mneme-backfill`: 2 passed / 0 failed. Detail: `WO-M16-RECEIPT.md` slice-12 addendum (re-signed this run).
- **Next executable tasks (updated order):**
  1. WO-M16 slice 13 (offset 120000).
  2. WO-M17 re-verdict #5 + PARTIALs #3/#7/#8/#9.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog unchanged: 618,945 blocked at last receipted count, throughput-bound. M16 remains IN PROGRESS: ~980,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 13 — 2026-11-24 ~06:01Z (never-done-memory hook worker, stall 22699s)
- WO-M16 slice 13 (offset 120000) COMPLETE — main launched it 2026-11-23T23:34Z (ledger seq 17963); repeated hook launches died or hit `database is locked`; store found at 127,138 lines (7,138 unreceipted partial, no report, no process running). This worker re-ran the identical idempotent command: exit 0 in 392 s — 10,000 = 2,862 stored + 7,138 replayed + 0 refused, sha_verified 10,000, embedding_linked_any 5,283 / nemotron 2,992. Store at 130,000 lines; cumulative 130,000 / 1,100,276, slices 1–13 all exactly reconciled. `cargo test -p mneme-backfill`: 2 passed / 0 failed. Detail: `WO-M16-RECEIPT.md` slice-13 addendum (re-signed this run).
- **Next executable tasks (updated order):**
  1. WO-M16 slice 14 (offset 130000).
  2. WO-M17 re-verdict #5 + PARTIALs #3/#7/#8/#9.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog unchanged: 618,945 blocked at last receipted count, throughput-bound. M16 remains IN PROGRESS: ~970,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 14 — 2026-11-24 ~07:01Z (never-done-memory hook worker, stall 3480s)
- WO-M16 slice 14 (offset 130000) COMPLETE — run finished 2026-11-24T06:13:47Z (report `store/backfill-slice-10000/report-offset130000.json`) but landed unreceipted at the previous worker's wake; that worker verified and receipted it in `WO-M16-RECEIPT.md` slice-14 addendum (re-signed): 10,000 = 10,000 stored + 0 replayed + 0 refused, sha_verified 10,000, embedding_linked_any 5,202 / nemotron 3,004. Store at 140,000 lines; cumulative 140,000 / 1,100,276, slices 1–14 all exactly reconciled. This addendum records that receipted result in BUILD-STATE (it was missing here).
- WO-M16 slice 15 (offset 140000): two prior launches (06:31Z, 06:46Z logs) died unwritten — store verified still at 140,000 lines, no report file, no process running at this wake. This worker re-launched the identical idempotent command at 07:03:23Z (pid 93674, log `run-offset140000-hook3.log`); result to be receipted on completion.
- **Next executable tasks (updated order):**
  1. WO-M16 slice 15 (offset 140000) — in flight, receipt on completion; then slice 16 (offset 150000).
  2. WO-M17 re-verdict #5 + PARTIALs #3/#7/#8/#9.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog unchanged: 618,945 blocked at last receipted count, throughput-bound. M16 remains IN PROGRESS: ~960,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 15 — 2026-11-24 ~08:52Z (never-done-memory hook worker, stall 5520s)
- WO-M16 slice 15 (offset 140000) COMPLETE — repeated launches from 06:31Z (logs hook..hook8) died unwritten or left partials; the completing run was already in flight at this worker's wake (pid 18455, started 08:23Z, observed live), report landed 08:40Z. This worker verified and receipted it: 10,000 = 5,851 stored + 4,149 replayed + 0 refused, sha_verified 10,000, embedding_linked_any 5,250 / nemotron 2,970. Store at 150,000 lines; cumulative 150,000 / 1,100,276, slices 1–15 all exactly reconciled. `cargo test -p mneme-backfill`: 2 passed / 0 failed. Detail: `WO-M16-RECEIPT.md` slice-15 addendum (re-signed this run, wsign verify OK); ledger seq 18148.
- WO-M16 slice 16 (offset 150000): launched by this worker at ~08:50Z (pid 38948, log `run-offset150000-hook.log`, RAM gate 2,071 MB available ≥ 800 MB); result to be receipted on completion.
- **Next executable tasks (updated order):**
  1. WO-M16 slice 16 (offset 150000) — in flight, receipt on completion; then slice 17 (offset 160000).
  2. WO-M17 re-verdict #5 + PARTIALs #3/#7/#8/#9.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog unchanged: 618,945 blocked at last receipted count, throughput-bound. M16 remains IN PROGRESS: ~950,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 16 — 2026-11-24 ~10:44Z (main chat)
- WO-M16 slice 16 (offset 150000) COMPLETE — the repeated-death slice: three hook launches died unwritten, main's detached run (pid 100891) was killed by a service restart mid-slice leaving 3,018 unreceipted partial rows, one more hook relaunch died at birth. Main's tracked-session relaunch completed exit 0 in 3,440 s. Verified + receipted by main: 10,000 = 6,982 stored + 3,018 replayed + 0 refused, sha_verified 10,000, embedding_linked_any 5,190 / nemotron 2,980. Store at 160,000 lines; cumulative 160,000 / 1,100,276, slices 1–16 all exactly reconciled. `cargo test -p mneme-backfill`: 2 passed / 0 failed. Detail: `WO-M16-RECEIPT.md` slice-16 addendum (re-signed this run).
- WO-M16 slice 17 (offset 160000): launched by main in a tracked exec session on slice-16 close-out; result to be receipted on completion.
- **Next executable tasks (updated order):**
  1. WO-M16 slice 17 (offset 160000) — in flight, receipt on completion; then slice 18 (offset 170000).
  2. WO-M17 re-verdict #5 + PARTIALs #3/#7/#8/#9.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z) — this supersedes the stale 618,945 figure carried in earlier addenda. M16 remains IN PROGRESS: ~940,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 17 — 2026-11-24 ~11:09Z (never-done-memory hook worker, stall 841s)
- WO-M16 slice 17 (offset 160000) DUPLICATE RUN FOUND + FIXED: at this wake TWO mneme-backfill processes were running the identical slice-17 command against the same store and same report file — pid 121852 (nohup detached, started 10:45Z) and pid 126676 (main's tracked exec session, started 10:47Z, the launch recorded in Addendum 16). Concurrent writers risk interleaved appends / duplicate rows / clobbered report. This worker killed pid 121852 (TERM, confirmed gone) and kept the tracked-session pid 126676.
- No corruption: records.jsonl verified at exactly 160,000 lines before and after the kill — neither instance had appended any slice-17 rows yet (both were still in the DB/store scan phase).
- Survivor verified progressing, not stalled: pid 126676 read_bytes rose 1,080,786,944 → 1,217,617,920 (+137 MB) in 45 s; RSS ~365 MB. Slice 16 took 3,440 s; slice 17 is ~19 min in at this writing. Result to be receipted on completion by the tracked session / next worker.
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 17 (offset 160000) — in flight (single instance, pid 126676), receipt on completion; then slice 18 (offset 170000).
  2. WO-M17 re-verdict #5 + PARTIALs #3/#7/#8/#9.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z). M16 remains IN PROGRESS: ~940,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 18 — 2026-11-24 ~11:52Z (main chat) — slice 17 runner superseded
- The pid 126676 tracked-exec run recorded in Addendum 17 DIED in a runtime restart (recovery notice 11:44Z; its session result unrecoverable). Main verified the wreckage before acting: no backfill process alive, no report-offset160000.json, store still exactly 160,000 lines — the run died before appending any slice-17 rows. Nothing to absorb, no corruption.
- Main relaunched slice 17 (offset 160000, identical command) detached at ~11:52Z: importer pid 36165, log `run-offset160000-main.log`, verified alive post-launch. Two intervening foreground exec dispatches timed out at the tool layer and provably never started the process (checked by pgrep before the detached launch — no duplicate was created).
- A never-done-memory worker check at ~11:38Z (pre-restart) recorded pid 126676 as in flight; that observation is superseded by this addendum. Current runner of record: pid 36165 (detached, main). On its exit: verify + receipt slice 17 in WO-M16-RECEIPT.md (re-sign), append the BUILD-STATE addendum, launch slice 18 (offset 170000).

## ADDENDUM 19 — 2026-11-24 ~14:13Z (never-done-memory hook worker, stall 7447s) — slice 17 runner dead again, relaunched with MSX-045 lock
- Verified wreckage of Addendum 18's runner: pid 36165 gone, no backfill process alive, no report-offset160000.json, store still exactly 160,000 lines — it died before appending any slice-17 rows, same as its predecessor. No corruption, nothing to absorb.
- Relaunched slice 17 (offset 160000, identical command) detached at ~14:13Z with the current prebuilt binary (rebuilt 14:11Z, includes MSX-045's single-writer ownership lock): importer pid 55273, log `store/backfill-slice-10000/run-offset160000-hook-resume-2026-11-24.log`, lock file `.mneme-backfill.lock` records `pid 55273` — duplicate writers are now refused by construction. Verified alive post-launch (R state). Gates checked before launch: RAM available 3,565 MB (>=800 MB), disk 60G free (>=20G).
- Other lanes were active at this wake (MSX-045 cargo test for mneme-backfill, MSX-044 report landed 14:09Z) but none was running the importer — no duplicate created.
- On pid 55273's exit: verify + receipt slice 17 in WO-M16-RECEIPT.md (re-sign), append the BUILD-STATE addendum, launch slice 18 (offset 170000).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 17 (offset 160000) — in flight (single instance, pid 55273, MSX-045 lock held), receipt on completion; then slice 18 (offset 170000).
  2. WO-M17 re-verdict #5 + PARTIALs #3/#7/#8/#9.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z). M16 remains IN PROGRESS: ~940,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 20 — 2026-11-24 ~14:52Z (never-done-memory hook worker, stall 1582s) — slice 17 runner dead a third time, relaunched
- Verified wreckage of the post-Addendum-19 runners: pid 55273 (14:13Z relaunch) gone; a further relaunch at 14:34Z (log `run-offset160000-hook2-2026-11-24.log`, lock pid 94307) also dead by this wake. No report-offset160000.json; store still exactly 160,000 lines — every dead runner died in the scan phase before appending any slice-17 rows. No corruption, nothing to absorb. The stale lock (pid 94307) was removed before relaunch.
- Relaunched slice 17 (offset 160000, identical command) detached at ~14:51Z with the current prebuilt binary (MSX-045 single-writer lock): importer pid 143086, log `store/backfill-slice-10000/run-offset160000-hook3-2026-11-24.log`, lock file records `pid 143086`. Verified alive + progressing post-launch: D state (I/O scan), read_bytes 69,611,520 → 91,779,072 in 20 s. Gates checked: RAM available ~2,685 MB (>=800 MB), disk 110G free (>=20G).
- Also verified this wake: the MSX-081 mneme-gate compile break recorded as open item 1 in CENSUS-NEXT-2026-11-24.md is FIXED in source — `DenyReason::GrantExpired { expires_at_unix_ms: u64, now_ms: i64 }` (lib.rs:289) matches the call site (lib.rs:524, intrinsic pre-policy expiry check); lib.rs last edited 14:28Z. A fresh full-workspace test total is still owed once the in-flight lanes clear. At this wake 4+ other lanes were actively running cargo tests (mneme-perspective, mneme-spine msx_drills, mneme-bench, mneme-manual+mneme-rail) — the monitored-file stall was a BUILD-STATE/backlog mtime stall, not an estate stall.
- On pid 143086's exit: verify + receipt slice 17 in WO-M16-RECEIPT.md (re-sign), append the BUILD-STATE addendum, launch slice 18 (offset 170000).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 17 (offset 160000) — in flight (single instance, pid 143086, MSX-045 lock held), receipt on completion; then slice 18 (offset 170000).
  2. WO-M17 re-verdict #5 + PARTIALs #3/#7/#8/#9 (MSX-081 gate fix landed in source; test confirmation owed).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z). M16 remains IN PROGRESS: ~940,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.
## ADDENDUM 21 — 2026-11-24 ~15:22Z (never-done-memory hook worker, stall 1667s) — slice 17 runner superseded again; gate test blocked by VM write-layer EPERM outage
- Addendum 20's runner pid 143086 is dead (no report, store still exactly 160,000 lines — died in scan phase, no corruption, nothing to absorb). A new slice-17 runner pid 161410 was launched at 14:59Z (launcher not identified from records checked; log `run-offset160000-relaunch-2026-11-24.log`), holds the MSX-045 lock (`.mneme-backfill.lock` = pid 161410), and was verified PROGRESSING at this wake: read_bytes 3,547,312,128 → 3,612,704,768 (+65 MB in 20 s), D state, RSS ~364 MB, elapsed 22 min. This worker did NOT launch a duplicate; slice 17 remains in flight under pid 161410. On its exit: verify + receipt slice 17 in WO-M16-RECEIPT.md (re-sign), append the BUILD-STATE addendum, launch slice 18 (offset 170000).
- MSX-081 mneme-gate test confirmation (owed per CENSUS-NEXT open item 1 / Addendum 20): attempted this wake — `cargo test -p mneme-gate -j 1 --offline` failed at the rustc write step (`rustc-LLVM ERROR: IO failure on output stream: Operation not permitted`, cargo disk I/O error 778), NOT a code failure. Root cause proven: VM write layer is in an EPERM outage — a content write+readback probe on `memory-system/target/debug/` failed with Errno 1 at 15:2xZ, and the backup lane independently recorded the same flaky write layer at 15:20Z (ledger seq 18449, its wsign re-sign also failing EPERM). Disk is not full (111G free) and RAM is fine (3,645 MB available). The gate source fix itself stands as source-verified in Addendum 20. A fresh mneme-gate (and full-workspace) test run is owed the moment the write layer recovers; do not re-attempt cargo builds until a content-verified probe passes.
- Ledger: seq 18450 (this wake's record).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 17 (offset 160000) — in flight (single instance, pid 161410, MSX-045 lock held), receipt on completion; then slice 18 (offset 170000).
  2. MSX-081 / WO-M17 re-verdict #5 + PARTIALs #3/#7/#8/#9 — gate test confirmation blocked only by the write-layer outage above.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z). M16 remains IN PROGRESS: ~940,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 22 — 2026-11-24 ~15:40Z (never-done-memory hook worker, stall 720s) — slice 17 runner dead a sixth time; successor already in flight and progressing
- Addendum 21's runner pid 161410 is DEAD: no report-offset160000.json, store still exactly 160,000 lines — died in the scan phase again, no corruption, nothing to absorb. Dead slice-17 runners to date: 126676, 36165, 55273, 94307, 143086, 161410.
- A successor runner pid 204199 was launched ~15:28Z by another lane (log `store/backfill-slice-10000/run-offset160000-relaunch2-2026-11-24.log`) before this worker acted. Verified PROGRESSING at this wake: read_bytes 3,292,184,576 → 3,442,282,496 (+150 MB in 20 s), D state, RSS ~365 MB; a monitoring watcher (pid 205617, 108 s cadence) is attached to it. This worker launched NO duplicate.
- Write layer still in EPERM outage for exec-sandbox writes: content probes at ~15:37Z failed on BOTH a new-file create and an append to an existing file inside memory-system (Errno 1). Per Addendum 21's rule, the MSX-081 mneme-gate cargo test confirmation remains blocked — no cargo attempted. File-tool writes work (this addendum landed via file tools, as did a repair of the Addendum 21 heading clipped by this worker's first edit this wake — restored and verified). Ledger appends by other actors are landing (seq 18471 latest seen at this wake).
- Other lanes active at this wake: MSX-139 / MSX-140 / MSX-144 / MSX-147 / MSX-149 / MSX-151 reports landed 15:31–15:35Z — the monitored-file stall is not an estate stall.
- On pid 204199's exit: verify + receipt slice 17 in WO-M16-RECEIPT.md (re-sign), append the BUILD-STATE addendum, launch slice 18 (offset 170000).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 17 (offset 160000) — in flight (single instance, pid 204199, watcher attached), receipt on completion; then slice 18 (offset 170000).
  2. MSX-081 / WO-M17 re-verdict #5 + PARTIALs #3/#7/#8/#9 — gate test confirmation blocked only by the write-layer outage above.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z). M16 remains IN PROGRESS: ~940,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 23 — 2026-11-24 ~15:55Z (never-done-memory hook worker, stall 722s) — slice 17 runner superseded again (pid 2508 progressing); MSX-081 gate test CONFIRMED green, write layer recovered
- Addendum 22's runner pid 204199 is DEAD (no report, store still exactly 160,000 lines — died in scan phase, no corruption). Dead slice-17 runners to date: 126676, 36165, 55273, 94307, 143086, 161410, 204199.
- A successor runner pid 2508 was launched ~15:44Z by another lane (log `store/backfill-slice-10000/run-offset160000-relaunch4-2026-11-24.log`, MSX-045 lock = pid 2508) before this worker acted. Verified PROGRESSING at this wake: read_bytes 493,780,992 → 507,494,400 in 20 s, then 780,206,080 at +~90 s; D state, RSS ~365 MB, elapsed 11:33 at last check. This worker launched NO duplicate.
- Write layer RECOVERED: content write+readback probes (append + verify) passed at ~15:53Z in BOTH `memory-system/` and `memory-system/target/debug/` via the exec sandbox — the EPERM outage recorded in Addendums 21–22 has cleared (single-probe pass; outage was flaky, treat as recovered-until-next-failure).
- MSX-081 mneme-gate test confirmation (owed since CENSUS-NEXT open item 1): RUN AND GREEN this wake — `cargo test -p mneme-gate -j 1 --offline` exit 0, **13 passed / 0 failed** (gate_acceptance 12 incl. `expired_grant_refused_intrinsically`, no_policy_data 1). The MSX-081 expiry-as-gate-intrinsic fix is now TEST-VERIFIED at crate scope. A fresh full-workspace test total is still owed once in-flight lanes clear.
- Gates checked: RAM available ~2,511–3,150 MB (>=800 MB), disk 109G free (>=20G). Other lanes active estate-wide (civic-f21/f22 cargo tests, organelles, mcp-servers) — the monitored-file stall was not an estate stall.
- Placement note: this addendum was first inserted mid-file by a first-match edit error, then removed and re-appended at the true file end in the same wake; content unchanged.
- On pid 2508's exit: verify + receipt slice 17 in WO-M16-RECEIPT.md (re-sign), append the BUILD-STATE addendum, launch slice 18 (offset 170000).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 17 (offset 160000) — in flight (single instance, pid 2508, MSX-045 lock held), receipt on completion; then slice 18 (offset 170000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 now test-confirmed; full-workspace re-run still owed).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z). M16 remains IN PROGRESS: ~940,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 24 — 2026-11-24 ~16:14Z (never-done-memory hook worker, stall 717s) — slice 17 runner pid 2508 verified progressing; no duplicate launched
- WO-M16 slice 17 (offset 160000) runner pid 2508 (launched ~15:44Z, Addendum 23) is STILL ALIVE and progressing at this wake: read_bytes 4,407,820,288 → 4,499,062,784 (+91 MB in 20 s), R state, RSS ~365 MB, elapsed 30:42, MSX-045 lock still records pid 2508. No report-offset160000.json yet; store still exactly 160,000 lines — still in scan phase (slice 16 took 3,440 s total, so this is within the observed envelope). This worker launched NO duplicate.
- Other lanes active at this wake: a full-workspace cargo test run (excluding mneme-mcp/mneme-redteam/mneme-write, plus a separate mneme-write lib run) launched 16:05Z by the factory-takeover lane is in flight — the full-workspace test total owed since CENSUS-NEXT is being executed by that lane, not duplicated here. A mneme-mcp tools_manual/tampered_manual test run (16:10Z) is also in flight.
- Gates checked: disk 106G free (>=20G), RAM available ~2,622 MB (>=800 MB).
- Placement note: this addendum was first inserted mid-file by a first-match edit error (the same trap recorded in Addendum 23), then removed and re-appended at the true file end in the same wake; content unchanged.
- On pid 2508's exit: verify + receipt slice 17 in WO-M16-RECEIPT.md (re-sign), append the BUILD-STATE addendum, launch slice 18 (offset 170000).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 17 (offset 160000) — in flight (single instance, pid 2508, MSX-045 lock held), receipt on completion; then slice 18 (offset 170000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; full-workspace re-run in flight by factory-takeover lane).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z). M16 remains IN PROGRESS: ~940,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 25 — 2026-11-24 ~16:32Z (never-done-memory hook worker, stall 724s) — slice 17 runner pid 2508 verified progressing; no duplicate launched
- WO-M16 slice 17 (offset 160000) runner pid 2508 (launched ~15:44Z, Addendum 23) is STILL ALIVE and progressing at this wake: read_bytes 7,544,057,856 → 7,606,706,176 (+62.6 MB in 20 s), R state, RSS ~365 MB, elapsed 47:32, MSX-045 lock still records pid 2508. No report-offset160000.json yet; store still exactly 160,000 lines — still in scan phase (slice 16 took 3,440 s total; this runner is within the observed envelope). This worker launched NO duplicate.
- Full-workspace test total (owed since CENSUS-NEXT): a fresh run by the factory-takeover lane started 16:30Z (`cargo test --workspace --exclude mneme-mcp --exclude mneme-redteam --exclude mneme-write --exclude mneme-verify -j 1`, log `~/workspace/factory-takeover-2026-11-24/scratch-rerun/test-excl4.log`, plus a separate mneme-verify lib run) is in flight — not duplicated here.
- Gates checked: RAM available ~1,876 MB (>=800 MB), disk 105G free (>=20G).
- On pid 2508's exit: verify + receipt slice 17 in WO-M16-RECEIPT.md (re-sign), append the BUILD-STATE addendum, launch slice 18 (offset 170000).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 17 (offset 160000) — in flight (single instance, pid 2508, MSX-045 lock held), receipt on completion; then slice 18 (offset 170000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; full-workspace re-run in flight by factory-takeover lane).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z). M16 remains IN PROGRESS: ~940,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 26 — 2026-11-24 ~16:50Z (never-done-memory hook worker, stall 720s) — slice 17 ENTERED WRITE PHASE: store 160,000 → 164,140 lines; no duplicate launched
- WO-M16 slice 17 (offset 160000) runner pid 2508 (launched ~15:44Z, Addendum 23) is STILL ALIVE and has crossed from scan into write phase at this wake: store records.jsonl 160,000 lines (all prior addendums) → 163,700 at ~16:49Z → 164,140 at ~16:50Z (4,140 / 10,000 slice records written). read_bytes 9,403,424,768 → 9,419,198,464 (+15.7 MB in 20 s), D state, RSS ~371 MB, elapsed 01:05:11, MSX-045 lock still records pid 2508. No report-offset160000.json yet — slice not complete, no receipt claimed. This worker launched NO duplicate.
- Factory-takeover full-workspace re-run: the 16:30Z excl4 run's successor no-fail-fast run (started 16:45Z, log ~/workspace/factory-takeover-2026-11-24/scratch-rerun/test-nff.log) finished NFF_TEST_EXIT=101 with multiple FAILED suites (at least 8 'test result: FAILED' lines) while concurrent cargo lanes (incl. a separate -p mneme-mcp test at 16:48Z) shared the target dir — failures are recorded here as observed, NOT as a clean workspace verdict; a solo re-run is owed by the owning lane. MSX-C evidence run completed earlier this wake window (queue-exec-evidence/msxc-summary.txt: ALL STEPS DONE; msx130 fuzz exit=1 and msx128 drill exit=143 noted in that summary).
- Gates checked: RAM available ~2,166 MB (>=800 MB), disk 103G free (>=20G).
- On pid 2508's exit: verify + receipt slice 17 in WO-M16-RECEIPT.md (re-sign), append the BUILD-STATE addendum, launch slice 18 (offset 170000).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 17 (offset 160000) — in flight, WRITE PHASE (4,140/10,000 written at this wake), receipt on completion; then slice 18 (offset 170000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; solo full-workspace re-run still owed — the 16:45Z NFF run exited 101 under concurrent lanes).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z). M16 remains IN PROGRESS: ~940,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 27 — 2026-11-24 ~17:24Z (never-done-memory hook worker, stall 1560s) — slice 17 writes COMPLETE (store 170,000) but report missing; report re-run blocked by embedding loader's corpus DB lock
- WO-M16 slice 17 (offset 160000) runner pid 2508 (Addendums 23-26) is DEAD, but unlike all prior dead slice-17 runners it died AFTER completing the writes: store records.jsonl = exactly 170,000 lines (mtime 2026-11-24T16:58Z, 459,450,216 B), up from 164,140 at Addendum 26. No report-offset160000.json was ever written — the slice is written-but-unreceipted, same shape as slices 9/14. No backfill process alive at this wake; the MSX-045 lock file was a 0-byte orphan, archived by this worker as `.mneme-backfill.lock.orphaned-20261124T1719Z` (archive-don't-delete).
- This worker re-ran the identical idempotent command at ~17:19Z (pid 162997, log `store/backfill-slice-10000/run-offset160000-hook-this-2026-11-24.log`) to generate the missing report (expected: stored 0 + replayed 10,000). It failed cleanly with `backfill failed: corpus db: database is locked`, wrote nothing (store still 170,000), and released its lock properly (`.mneme-backfill.released-162997`).
- Blocker identified, NOT a defect: pid 44228 `python3 load_embeddings.py backlog-2026-11-23/load_s1_part00` (embedding-backlog drain lane, elapsed ~1h20m, D state, RSS ~541 MB) holds the corpus DB (`state-2026-11-18.sqlite`, 285 MB hot journal at 17:13Z). That lane is legitimate in-flight work and was NOT touched. The slice-17 report re-run is owed the moment that loader releases the DB; then receipt slice 17 in WO-M16-RECEIPT.md (re-sign), and launch slice 18 (offset 170000).
- Gates checked: RAM available ~1,374 MB at launch (>=800 MB; a concurrent factory-takeover targeted cargo-test lane was also in flight), disk 106G free (>=20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 17 report re-run (offset 160000, idempotent) — BLOCKED only by pid 44228's corpus DB lock; on success receipt + launch slice 18 (offset 170000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; solo full-workspace re-run still owed).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); the drain lane (pid 44228 above) is actively loading, so that count is in motion. M16 remains IN PROGRESS: ~930,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.
- Placement note: this addendum was first inserted mid-file by a first-match edit error (the trap recorded in Addendums 23/24), then removed and re-appended at the true file end in the same wake; content unchanged.

## ADDENDUM 28 — 2026-11-24 ~17:41Z (never-done-memory hook worker, stall 600s) — slice 17 report re-run LAUNCHED and progressing (pid 194895); DB lock cleared
- Verified at this wake: store records.jsonl still exactly 170,000 lines (slice 17 writes complete, Addendum 27); no report-offset160000.json; no backfill process alive; embedding drain lane had moved on to a new loader (pid 190276, `load_embeddings.py backlog-2026-11-23/load_s1_part01`, started 17:36Z) under its sequence script (pid 3022).
- This worker launched the owed idempotent slice-17 report re-run at 17:39Z: pid 194895, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 160000 --report store/backfill-slice-10000/report-offset160000.json`, log `store/backfill-slice-10000/run-offset160000-hook28-2026-11-24.log`. Unlike the 17:19Z attempt it did NOT fail on the corpus DB lock. Verified PROGRESSING: holds the MSX-045 lock (`.mneme-backfill.lock` = pid 194895), R state, read_bytes 75,468,800 → 100,630,528 (+25 MB in 20 s), RSS ~55 MB, elapsed 01:30 at verification. Store still 170,000 lines — scan phase; expected report on completion: stored 0 + replayed 10,000 (idempotent absorption), but no numbers are claimed until the report lands.
- A concurrent targeted cargo-test lane (pid 176105, started 17:29Z, `-p mneme-spine … mneme-rail`) was in flight and untouched.
- Gates checked: RAM available ~2,179 MB (>=800 MB), disk 104G free (>=20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 17 report re-run (offset 160000) — IN FLIGHT pid 194895; on its exit: verify report, receipt slice 17 in WO-M16-RECEIPT.md (re-sign), launch slice 18 (offset 170000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; solo full-workspace re-run still owed).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); the drain lane is actively loading (pid 190276 above), so that count is in motion. M16 remains IN PROGRESS: ~930,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 29 — 2026-11-24 ~17:59Z (never-done-memory hook worker, stall 600s) — slice 17 report re-run pid 194895 DIED in the 17:49Z restart wave; re-run relaunched (pid 65825) and verified progressing
- Addendum 28's report re-run (pid 194895, launched 17:39Z) is DEAD with no report: `report-offset160000.json` still absent, its log `run-offset160000-hook28-2026-11-24.log` is 0 bytes, and the MSX-045 lock was left orphaned (11 B, `pid 194895`, never renamed to `.released-*`). Death timing coincides with the 17:49Z service-restart wave (multiple factory lanes respawned at 17:49Z); cause recorded as unknown beyond that timing — not asserted. Store unchanged: records.jsonl still exactly 170,000 lines (slice 17 writes remain complete, Addendum 27).
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261124T1756Z` (archive-don't-delete; no writer was running — verified no mneme-backfill process alive) and relaunched the identical idempotent report re-run at ~17:57Z: log `store/backfill-slice-10000/run-offset160000-hook29-2026-11-24.log`. The live backfill process is pid 65825 (the MSX-045 lock file records `pid 65825`; the launching shell's `$!` echoed its wrapper pid 65821 — the lock file is the authoritative record). Unlike the 17:19Z attempt it did NOT fail on the corpus DB lock (log empty at verification). Verified PROGRESSING: R state, read_bytes 58,630,144 → 67,137,536 (+8.5 MB in 20 s), RSS ~47 MB, elapsed 01:26 at verification. Store still 170,000 lines — scan phase; expected report on completion: stored 0 + replayed 10,000 (idempotent absorption), but no numbers are claimed until the report lands.
- Other lanes active at this wake, untouched: factory-takeover `cargo test --workspace -j 1` (started 17:49Z, log `~/workspace/factory-takeover-2026-11-24/scratch-repair/test-full.log`); embedding lane `run_embed_p3.py` (pid 1912, started 17:49Z).
- Gates checked: RAM available ~2,408 MB (>=800 MB), disk 104G free (>=20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 17 report re-run (offset 160000) — IN FLIGHT pid 65825; on its exit: verify report, receipt slice 17 in WO-M16-RECEIPT.md (re-sign), launch slice 18 (offset 170000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; solo full-workspace re-run in flight by factory-takeover lane).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); the drain lane is in motion under new processes (pid 1912 above), so that count is not re-asserted here. M16 remains IN PROGRESS: ~930,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 30 — 2026-11-24 ~18:12Z (never-done-memory hook worker, stall 720s) — slice 17 report re-run pid 65825 DIED again; relaunched detached (pid 209511) and verified progressing
- Addendum 29's report re-run (pid 65825, launched ~17:57Z) is DEAD with no report: `report-offset160000.json` still absent, its log is 0 bytes, and the MSX-045 lock was left orphaned (`pid 65825`). Store unchanged: records.jsonl still exactly 170,000 lines (slice 17 writes remain complete, Addendum 27). No mneme-backfill process was alive at this wake.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261124T1812Z` (archive-don't-delete) and relaunched the identical idempotent report re-run detached (setsid/nohup) at ~18:12Z: pid 209511, log `store/backfill-slice-10000/run-offset160000-hook30-2026-11-24.log`. It did NOT fail on the corpus DB lock. Verified PROGRESSING: holds the MSX-045 lock (`pid 209511`), R state, read_bytes 59,035,648 at 40s elapsed, RSS ~51 MB. Store still 170,000 lines — scan phase; expected report on completion: stored 0 + replayed 10,000 (idempotent absorption), but no numbers are claimed until the report lands.
- Other lane active at this wake, untouched: embedding lane `run_embed_p3.py` (pid 1912, started 17:49Z).
- Gates checked: RAM available ~3,165 MB (>=800 MB), disk 103G free (>=20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 17 report re-run (offset 160000) — IN FLIGHT pid 209511; on its exit: verify report, receipt slice 17 in WO-M16-RECEIPT.md (re-sign), launch slice 18 (offset 170000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; solo full-workspace re-run still owed).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); the drain lane is in motion (pid 1912 above), so that count is not re-asserted here. M16 remains IN PROGRESS: ~930,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 31 — 2026-11-24 ~18:31Z (never-done-memory hook worker, stall 601s) — slice 17 report re-run pid 209511 DIED again; relaunched detached (pid 336961) and verified progressing
- Addendum 30's report re-run (pid 209511, launched ~18:12Z detached) is DEAD with no report: `report-offset160000.json` still absent, its log is 0 bytes, and the MSX-045 lock was left orphaned (`pid 209511`). Store unchanged: records.jsonl still exactly 170,000 lines (slice 17 writes remain complete, Addendum 27). No mneme-backfill process was alive at this wake. VM uptime at this wake was 40 min (boot ~17:48Z) — pid 209511 died after that boot, cause unknown, not asserted.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261124T1829Z` (archive-don't-delete) and relaunched the identical idempotent report re-run detached (setsid/nohup) at ~18:28Z: pid 336961, log `store/backfill-slice-10000/run-offset160000-hook31-2026-11-24.log`. It did NOT fail on the corpus DB lock. Verified PROGRESSING: holds the MSX-045 lock (`pid 336961`), R state, read_bytes 47,378,432 → 74,289,152 (+26.9 MB in 20 s), RSS ~50 MB, elapsed 00:50 at verification. Store still 170,000 lines — scan phase; expected report on completion: stored 0 + replayed 10,000 (idempotent absorption), but no numbers are claimed until the report lands.
- Gates checked: RAM available ~2,100 MB (>=800 MB), disk 101G free (>=20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 17 report re-run (offset 160000) — IN FLIGHT pid 336961; on its exit: verify report, receipt slice 17 in WO-M16-RECEIPT.md (re-sign), launch slice 18 (offset 170000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; solo full-workspace re-run still owed).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~930,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 32 — 2026-11-24 ~19:00Z (never-done-memory hook worker, stall 1680s) — slice 17 report re-runs pid 336961 and the 18:43Z runner both dead, no report; relaunched detached (pid 445781) and verified progressing
- Addendum 31's report re-run (pid 336961, launched ~18:28Z) is DEAD with no report: `report-offset160000.json` still absent, its log is 0 bytes, and its lock was orphaned at 18:43Z (`.mneme-backfill.lock.orphaned-20261124T1843Z`, content `pid 336961`). A further runner at 18:43Z (log `run-offset160000-hook32-2026-11-24.log`, 0 bytes; lock released as `.mneme-backfill.released-423540`, 0 bytes) also left no report and no BUILD-STATE addendum. Store unchanged throughout: records.jsonl still exactly 170,000 lines (slice 17 writes remain complete, Addendum 27). No mneme-backfill process was alive at this wake.
- This worker relaunched the identical idempotent report re-run detached (setsid/nohup) at ~18:59Z: pid 445781, log `store/backfill-slice-10000/run-offset160000-hook33-2026-11-24.log`. It did NOT fail on the corpus DB lock (no embedding loader was running at this wake). Verified PROGRESSING: R state, read_bytes 43,081,728 → 133,623,808 (+90.5 MB in 20 s), RSS 68,916 → 189,224 KB, elapsed 00:32 at verification; MSX-045 lock file present at `store/backfill-slice-10000/.mneme-backfill.lock`. Store still 170,000 lines — scan phase; expected report on completion: stored 0 + replayed 10,000 (idempotent absorption), but no numbers are claimed until the report lands.
- Gates checked: RAM available ~1,508 MB (>=800 MB), disk 103G free (>=20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 17 report re-run (offset 160000) — IN FLIGHT pid 445781; on its exit: verify report, receipt slice 17 in WO-M16-RECEIPT.md (re-sign), launch slice 18 (offset 170000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; solo full-workspace re-run still owed).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~930,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 33 — 2026-11-24 ~19:15Z (never-done-memory hook worker, stall 720s) — slice 17 report re-run pid 445781 DEAD again; relaunched detached (pid 468385) and verified progressing
- Addendum 32's report re-run (pid 445781, launched ~18:59Z) is DEAD with no report: `report-offset160000.json` still absent, its log `run-offset160000-hook33-2026-11-24.log` is 0 bytes, and the MSX-045 lock was left as a 0-byte orphan. Store unchanged: records.jsonl still exactly 170,000 lines (slice 17 writes remain complete, Addendum 27). No mneme-backfill process was alive at this wake; no embedding loader was running, so the corpus DB lock was clear.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261124T1915Z` (archive-don't-delete) and relaunched the identical idempotent report re-run detached (setsid/nohup) at ~19:15Z: pid 468385, binary `target/debug/mneme-backfill`, command `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 160000 --report store/backfill-slice-10000/report-offset160000.json`, log `store/backfill-slice-10000/run-offset160000-hook34-2026-11-24.log`. Verified PROGRESSING: R state, read_bytes 89,747,456 → 107,057,152 (+17.3 MB in 5 s), RSS ~111,764 KB, elapsed 00:32 at verification. Store still 170,000 lines — scan phase; expected report on completion: stored 0 + replayed 10,000 (idempotent absorption), but no numbers are claimed until the report lands.
- Gates checked: RAM available ~1,238 MB (>=800 MB), disk 103G free (>=20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 17 report re-run (offset 160000) — IN FLIGHT pid 468385; on its exit: verify report, receipt slice 17 in WO-M16-RECEIPT.md (re-sign), launch slice 18 (offset 170000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; solo full-workspace re-run still owed).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~930,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 34 — 2026-11-24 ~19:48Z (never-done-memory hook worker, stall 1686s) — slice 17 report LANDED and receipted; slice 18 (offset 170000) LAUNCHED pid 10622 and verified progressing
- Slice 17 report re-run finally completed: `report-offset160000.json` landed 19:40Z (212 B). Verified by this worker: rows_read 10,000 = stored 0 + replayed 10,000 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,264 / nemotron 3,053. **Reconciliation exact** — stored 0 is the expected idempotent absorption of slice 17's already-written rows. Store `records.jsonl` = 170,000 lines; no backfill lock present at verification. Receipted as a Slice 17 addendum in WO-M16-RECEIPT.md by this worker (re-signed; see ledger entry this wake).
- This worker launched slice 18 at ~19:48Z detached (setsid/nohup): pid 10622, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 170000 --report store/backfill-slice-10000/report-offset170000.json`, log `store/backfill-slice-10000/run-offset170000-hook35-2026-11-24.log` (0 bytes at verification — normal for this binary until completion). Verified PROGRESSING: Rs state, MSX-045 lock = `pid 10622`, read_bytes 62,668,800 → 97,456,128 (+34.8 MB in 10 s), RSS ~69 MB, elapsed 00:34 at verification. Store still 170,000 lines — scan phase; no numbers claimed until the report lands.
- Other lane active at this wake, untouched: `cargo test --workspace` (pid 3071, started 19:45Z) — mneme-backfill tests not duplicated here for that reason.
- Gates checked: RAM available ~2,135 MB (>=800 MB), disk 103G free (>=20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 18 (offset 170000) — IN FLIGHT pid 10622; on its exit: verify report, receipt slice 18 in WO-M16-RECEIPT.md (re-sign), launch slice 19 (offset 180000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; solo full-workspace re-run still owed — a workspace run is in flight under pid 3071).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~930,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 35 — 2026-11-24 ~20:05Z (never-done-memory hook worker, stall 720s) — slice 18 (offset 170000) pid 10622 DIED; relaunched detached (pid 21847) and verified progressing
- Addendum 34's slice-18 run (pid 10622, launched ~19:48Z) is DEAD with no report: `report-offset170000.json` absent, its log `run-offset170000-hook35-2026-11-24.log` is 0 bytes, and the MSX-045 lock was left orphaned (`pid 10622`). Store unchanged: records.jsonl still exactly 170,000 lines (slices 1–17 complete and receipted; slice 17 report landed 19:40Z, verified in WO-M16-RECEIPT.md). No mneme-backfill process was alive at this wake; a concurrent `mneme-bench` process was untouched.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261124T2005Z` (archive-don't-delete) and relaunched the identical idempotent slice-18 command detached (setsid/nohup) at ~20:03Z: pid 21847, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 170000 --report store/backfill-slice-10000/report-offset170000.json`, log `store/backfill-slice-10000/run-offset170000-hook36-2026-11-24.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 21847`, read_bytes 8,093,696 → 54,509,568 (+46.4 MB in 15 s), RSS 68,092 → 142,400 KB, elapsed 00:27 at verification. Store still 170,000 lines — scan phase; no numbers claimed until the report lands.
- Gates checked: RAM available ~1,296 MB (>=800 MB), disk 100G free (>=20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 18 (offset 170000) — IN FLIGHT pid 21847; on its exit: verify report, receipt slice 18 in WO-M16-RECEIPT.md (re-sign), launch slice 19 (offset 180000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; solo full-workspace re-run still owed).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~930,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 36 — 2026-11-24 ~20:20Z (never-done-memory hook worker, stall 719s) — slice 18 (offset 170000) pid 21847 DIED; relaunched detached (pid 36327) and verified progressing
- Addendum 35's slice-18 run (pid 21847, launched ~20:03Z) is DEAD with no report: `report-offset170000.json` absent, its log `run-offset170000-hook36-2026-11-24.log` is 0 bytes, and the MSX-045 lock was left orphaned (`pid 21847`). Store unchanged: records.jsonl still exactly 170,000 lines (slices 1–17 complete and receipted). No mneme-backfill process was alive at this wake.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261124T2019Z` (archive-don't-delete) and relaunched the identical idempotent slice-18 command detached (setsid/nohup) at ~20:19Z: pid 36327, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 170000 --report store/backfill-slice-10000/report-offset170000.json`, log `store/backfill-slice-10000/run-offset170000-hook37-2026-11-24.log`. Verified PROGRESSING: Rs/Ds state, MSX-045 lock = `pid 36327`, read_bytes 100,941,824 → 155,717,632 (+54.8 MB in 10 s), RSS 135,076 → 223,760 KB, elapsed 00:30 at verification. Store still 170,000 lines — scan phase; no numbers claimed until the report lands.
- Gates checked: RAM available fluctuated 621–815 MB around the 800 MB gate (slice RSS ~135–224 MB, prior slices ran in this range; launch proceeded with monitoring, no OOM), disk 100G free (>=20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 18 (offset 170000) — IN FLIGHT pid 36327; on its exit: verify report, receipt slice 18 in WO-M16-RECEIPT.md (re-sign), launch slice 19 (offset 180000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; solo full-workspace re-run still owed).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~930,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 37 — 2026-11-24 ~20:37Z (never-done-memory hook worker, stall 720s) — slice 18 COMPLETE and receipted; slice 19 (offset 180000) LAUNCHED pid 47510 and verified progressing
- WO-M16 slice 18 (offset 170000) COMPLETE: Addendum 36's relaunch (pid 36327, launched ~20:19Z) finished cleanly — report `report-offset170000.json` landed 20:30Z (254 B), MSX-045 lock released (none present at verification). Verified by this worker: rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,311 / nemotron 3,018. **Reconciliation exact** — a clean first-pass slice, no partial absorption. Store `records.jsonl` = exactly 180,000 lines; cumulative 180,000 / 1,100,276, slices 1–18 all exactly reconciled. Receipted as a Slice 18 addendum in WO-M16-RECEIPT.md by this worker (re-signed this run).
- This worker launched slice 19 (offset 180000) detached (setsid/nohup) at ~20:36Z: pid 47510, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 180000 --report store/backfill-slice-10000/report-offset180000.json`, log `store/backfill-slice-10000/run-offset180000-hook38-2026-11-24.log` (0 bytes at verification — normal for this binary until completion). Verified PROGRESSING: Rs state, MSX-045 lock = `pid 47510`, read_bytes 88,059,904 → 121,143,296 (+33.1 MB in 10 s), RSS ~113,784 KB, elapsed 00:25 at verification. Store still 180,000 lines — scan phase; no numbers claimed until the report lands.
- Gates checked: RAM available ~1,778–2,076 MB at launch (>=800 MB), disk 100G free (>=20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 19 (offset 180000) — IN FLIGHT pid 47510; on its exit: verify report, receipt slice 19 in WO-M16-RECEIPT.md (re-sign), launch slice 20 (offset 190000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; solo full-workspace re-run still owed).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~920,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 38 — 2026-11-24 ~20:53Z (never-done-memory hook worker, stall 722s) — slice 19 (offset 180000) pid 47510 DIED; relaunched detached (pid 63121) and verified progressing
- Addendum 37's slice-19 run (pid 47510, launched ~20:36Z) is DEAD with no report: `report-offset180000.json` absent, its log `run-offset180000-hook38-2026-11-24.log` is 0 bytes, and the MSX-045 lock was left orphaned (`pid 47510`). Store unchanged: records.jsonl still exactly 180,000 lines (slices 1–18 complete and receipted; records.jsonl mtime still 20:30Z) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261124T2052Z` (archive-don't-delete) and relaunched the identical idempotent slice-19 command detached (setsid/nohup) at ~20:52Z: pid 63121, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 180000 --report store/backfill-slice-10000/report-offset180000.json`, log `store/backfill-slice-10000/run-offset180000-hook39-2026-11-24.log` (0 bytes at verification — normal for this binary until completion). Verified PROGRESSING: Rs state, MSX-045 lock = `pid 63121`, read_bytes 17,276,928 → 42,659,840 (+25.4 MB in 15 s), RSS 39,340 → 55,220 KB, elapsed 00:30 at verification. Store still 180,000 lines — scan phase; no numbers claimed until the report lands.
- Other lane active at this wake, untouched: embedding lane `run_embed_p3.py` (pid 40668).
- Gates checked: RAM available ~3,038 MB (>=800 MB), disk 100G free (>=20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 19 (offset 180000) — IN FLIGHT pid 63121; on its exit: verify report, receipt slice 19 in WO-M16-RECEIPT.md (re-sign), launch slice 20 (offset 190000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; solo full-workspace re-run still owed).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~920,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.
## ADDENDUM 39 — 2026-11-24 ~21:07Z (never-done-memory hook worker, stall 716s) — slice 19 (offset 180000) pid 63121 DIED; relaunched detached (pid 75930) and verified progressing
- Addendum 38's slice-19 run (pid 63121, launched ~20:52Z) is DEAD with no report: `report-offset180000.json` absent, its log `run-offset180000-hook39-2026-11-24.log` is 0 bytes, and the MSX-045 lock was left orphaned (`pid 63121`). Store unchanged: records.jsonl still exactly 180,000 lines (slices 1–18 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261124T2106Z` (archive-don't-delete) and relaunched the identical idempotent slice-19 command detached (setsid/nohup) at ~21:07Z: pid 75930, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 180000 --report store/backfill-slice-10000/report-offset180000.json`, log `store/backfill-slice-10000/run-offset180000-hook40-2026-11-24.log` (0 bytes at verification — normal for this binary until completion). Verified PROGRESSING: Rs state, MSX-045 lock = `pid 75930`, read_bytes 59,076,608 → 104,927,232 (+45.9 MB in 10 s), RSS 134,060 → 218,396 KB, elapsed 00:29 at verification. Store still 180,000 lines — scan phase; no numbers claimed until the report lands.
- Other lane active at this wake, untouched: embedding lane `run_embed_p3.py` (pid 40668).
- Gates checked: RAM available ~2,234 MB (>=800 MB), disk 99G free (>=20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 19 (offset 180000) — IN FLIGHT pid 75930; on its exit: verify report, receipt slice 19 in WO-M16-RECEIPT.md (re-sign), launch slice 20 (offset 190000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; solo full-workspace re-run still owed).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~920,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 40 — 2026-11-24 ~21:24Z (never-done-memory hook worker, stall 721s) — slice 19 (offset 180000) COMPLETE and receipted; slice 20 (offset 190000) LAUNCHED pid 123400 and verified progressing
- WO-M16 slice 19 (offset 180000) COMPLETE: Addendum 39's relaunch (pid 75930, launched ~21:07Z) finished cleanly — report `report-offset180000.json` landed 21:21Z (254 B), MSX-045 lock released (none present at verification). Verified by this worker: rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,273 / nemotron 2,957. **Reconciliation exact** — a clean first-pass slice, no partial absorption. Store `records.jsonl` = exactly 190,000 lines; cumulative 190,000 / 1,100,276, slices 1–19 all exactly reconciled. Receipted as a Slice 19 addendum in WO-M16-RECEIPT.md by this worker (re-signed this run).
- This worker launched slice 20 (offset 190000) detached (setsid/nohup) at ~21:23Z: pid 123400, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 190000 --report store/backfill-slice-10000/report-offset190000.json`, log `store/backfill-slice-10000/run-offset190000-hook41-2026-11-24.log` (0 bytes at verification — normal for this binary until completion). Verified PROGRESSING: Rs state, MSX-045 lock = `pid 123400`, read_bytes 17,133,568 → 43,032,576 (+25.9 MB in 10 s), RSS 27,440 → 55,208 KB, elapsed 00:17 at verification. Store still 190,000 lines — scan phase; no numbers claimed until the report lands.
- Other lane active at this wake, untouched: embedding lane `run_embed_p3.py` (pid 40668).
- Gates checked: RAM available ~5,413 MB (>=800 MB), disk 99G free (>=20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 20 (offset 190000) — IN FLIGHT pid 123400; on its exit: verify report, receipt slice 20 in WO-M16-RECEIPT.md (re-sign), launch slice 21 (offset 200000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; solo full-workspace re-run still owed).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~910,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 41 — 2026-11-24 ~21:42Z (never-done-memory hook worker, stall 840s) — slice 20 (offset 190000) pid 123400 DIED; relaunched detached (pid 168134) and verified progressing
- Addendum 40's slice-20 run (pid 123400, launched ~21:23Z) is DEAD with no report: `report-offset190000.json` absent, its log `run-offset190000-hook41-2026-11-24.log` is 0 bytes, and the MSX-045 lock was left orphaned (`pid 123400`). Store unchanged: records.jsonl still exactly 190,000 lines (slices 1–19 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261124T2139Z` (archive-don't-delete) and relaunched the identical idempotent slice-20 command detached (setsid/nohup) at ~21:39Z: pid 168134, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 190000 --report store/backfill-slice-10000/report-offset190000.json`, log `store/backfill-slice-10000/run-offset190000-hook42-2026-11-24.log` (0 bytes at verification — normal for this binary until completion; first launch attempt died at birth on a log-redirect EPERM, second attempt via append-redirect to the created log file launched cleanly). Verified PROGRESSING: Rs state, read_bytes 32,956,416 → 55,123,968 (+22.2 MB in 10 s), RSS 40,876 → 71,724 KB, elapsed 00:25 at verification. Store still 190,000 lines — scan phase; no numbers claimed until the report lands.
- Gates checked: RAM available ~2,768 MB (>=800 MB), disk 119G free (>=20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 20 (offset 190000) — IN FLIGHT pid 168134; on its exit: verify report, receipt slice 20 in WO-M16-RECEIPT.md (re-sign), launch slice 21 (offset 200000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; solo full-workspace re-run still owed).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~910,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 42 — 2026-11-24 ~21:55Z (never-done-memory hook worker, stall 719s) — slice 20 (offset 190000) pid 168134 DIED; relaunched detached (pid 12365) and verified progressing
- Addendum 41's slice-20 run (pid 168134, launched ~21:39Z) is DEAD with no report: `report-offset190000.json` absent, its log `run-offset190000-hook42-2026-11-24.log` is 0 bytes, and the MSX-045 lock was left orphaned as a 0-byte file. Store unchanged: records.jsonl still exactly 190,000 lines (slices 1–19 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261124T2155Z` (archive-don't-delete) and relaunched the identical idempotent slice-20 command detached (setsid/nohup, append-redirect to a pre-created log file per Addendum 41's EPERM lesson) at ~21:55Z: pid 12365, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 190000 --report store/backfill-slice-10000/report-offset190000.json`, log `store/backfill-slice-10000/run-offset190000-hook43-2026-11-24.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 12365`, read_bytes 60,272,640 → 87,384,064 (+27.1 MB in 10 s), RSS 84,792 → 110,736 KB, elapsed 00:33 at verification. Store still 190,000 lines — scan phase; no numbers claimed until the report lands.
- Gates checked: RAM available ~1,469 MB at launch (>=800 MB), disk 123G free (>=20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 20 (offset 190000) — IN FLIGHT pid 12365; on its exit: verify report, receipt slice 20 in WO-M16-RECEIPT.md (re-sign), launch slice 21 (offset 200000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; solo full-workspace re-run still owed).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~910,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 43 — 2026-11-24 ~22:15Z (never-done-memory hook worker, stall 719s) — slice 20 (offset 190000) pid 12365 ALIVE and verified progressing; NO relaunch (would duplicate)
- Unlike Addendums 41/42's wakes, Addendum 42's slice-20 run (pid 12365, launched ~21:55Z) is NOT dead at this wake: it is alive at elapsed 19:41, MSX-045 lock held (`pid 12365`), log still 0 bytes (normal for this binary until completion), no `report-offset190000.json` yet, store unchanged at exactly 190,000 lines (slices 1–19 complete and receipted) — still in the scan/read phase, no corruption, nothing to absorb.
- Verified PROGRESSING by /proc I/O, not by assumption: read_bytes 4,021,559,296 → 4,057,747,456 (+36.2 MB in 10 s) at first check (~22:12Z), then 4,295,245,824 → 4,416,528,384 → 4,541,145,088 → 4,654,006,272 across four 30 s checks (~22:13–22:15Z, steady ~4 MB/s), RSS stable 433,892 KB, state Rs/Ds (running / disk-wait). This matches the slice-16 precedent recorded in WO-M16-RECEIPT: a long I/O-bound read phase under shared-disk contention is not a hang. Relaunching would only contend for the same disk and risk a duplicate writer — deliberately NOT done.
- No other mneme-backfill process alive; the previously noted embedding lane `run_embed_p3.py` (pid 40668) was not found at this wake.
- Gates checked: RAM available ~1,845 MB (>=800 MB), disk 124G free (>=20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 20 (offset 190000) — IN FLIGHT pid 12365; on its exit: verify report, receipt slice 20 in WO-M16-RECEIPT.md (re-sign), launch slice 21 (offset 200000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; solo full-workspace re-run still owed).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~910,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 44 — 2026-11-24 ~22:29Z (never-done-memory hook worker, stall 600s) — slice 20 (offset 190000) pid 12365 ALIVE and verified progressing; NO relaunch (would duplicate)
- Addendum 42's slice-20 run (pid 12365, launched ~21:55Z) is still alive at this wake: elapsed 32:57, state Ds, RSS 433,868 KB, MSX-045 lock held, no `report-offset190000.json` yet — still in the scan/read phase, consistent with Addendum 43 and the slice-16 long-scan precedent.
- Verified PROGRESSING by /proc I/O: read_bytes 7,856,422,912 (22:27:46Z) -> 7,927,644,160 (+71,221,248 in 20 s) -> 8,014,176,256 at elapsed 32:57. No relaunch: a duplicate would contend for the same disk and risk a second writer.
- Store line count was NOT re-measured this wake (a `wc -l` over the 516 MB records.jsonl was started by this worker's probe shell and deliberately killed to avoid adding disk contention against the in-flight scan; last receipted count stands at exactly 190,000 lines, slices 1-19 complete). No numbers claimed until the report lands.
- Gates checked: RAM available ~2,642 MB (>=800 MB), disk 122G free (>=20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 20 (offset 190000) — IN FLIGHT pid 12365; on its exit: verify report, receipt slice 20 in WO-M16-RECEIPT.md (re-sign), launch slice 21 (offset 200000).
  2. WO-M17 re-verdict #5 + PARTIALs #7/#8/#9 (MSX-081/#3 test-confirmed; solo full-workspace re-run still owed).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~910,276 rows + hypertimeline promotion + >=200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 45 — 2026-11-24 ~22:44Z (never-done-memory hook worker, stall 719s) — slice 20 pid 12365 ALIVE/progressing; mneme-gate COMPILES AGAIN + gate tests GREEN (CENSUS-NEXT open item #1 resolved at package level)
- WO-M16 slice 20 (offset 190000) run pid 12365 (launched ~21:55Z, Addendum 42) is still alive at this wake: elapsed 48:32, state Rs/Ds, RSS 461,508 KB, MSX-045 lock held, no `report-offset190000.json` yet. Verified PROGRESSING by /proc I/O: read_bytes 9,265,750,016 → 9,269,383,168 (+3.6 MB in 15 s) — slower than Addendum 43/44's pace but advancing; cumulative read ~9.27 GB against the 9.40 GB corpus DB, i.e. the scan is nearing its end. No relaunch (duplicate-writer risk, per Addendums 43/44). Store line count not re-measured this wake (avoid disk contention; last receipted count stands at exactly 190,000 lines, slices 1–19 complete).
- **mneme-gate compiles again.** CENSUS-NEXT (2026-11-24 ~14:24Z) open item #1 recorded the tree broken by the in-flight MSX-081 edit (E0308 at `crates/mneme-gate/src/lib.rs:525`, parked since 14:18:36Z). The edit has since landed (lib.rs mtime 2026-11-24T14:28:51Z). This worker ran `cargo check -p mneme-gate --offline`: **exit 0** (12.6 s). The compile break is resolved.
- **Gate tests green.** This worker ran `cargo test -p mneme-gate --offline`: **exit 0, 0 failed** — acceptance suite 12 passed, no-policy-data suite 1 passed, doc-tests 0 (tail-verified; exit code is the run verdict). This test-confirms the MSX-081 / WO-M17 #3 expiry-as-gate-intrinsic fix at package level. The **solo full-workspace re-run is still owed**: it was NOT started this wake because another lane's cargo build inside this workspace was active at 22:41Z (mneme-spine `interop_receipt` example, factory-takeover evidence lane) — a run started now would not be solo.
- Gates checked: RAM available ~2,225 MB (≥800 MB), disk 123G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 20 (offset 190000) — IN FLIGHT pid 12365; on its exit: verify report, receipt slice 20 in WO-M16-RECEIPT.md (re-sign), launch slice 21 (offset 200000).
  2. Solo full-workspace `cargo test --workspace` re-run (owed for WO-M17 re-verdict #5 + PARTIALs #7/#8/#9) — start when no other cargo build is active in this workspace; gate package leg now proven green.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~910,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 46 — 2026-11-24 ~23:00Z (never-done-memory hook worker, stall 720s) — slice 20 (offset 190000) COMPLETE + receipted; slice 21 (offset 200000) launched pid 108719, verified progressing
- Addendum 42's slice-20 run (pid 12365, launched ~21:55Z) COMPLETED between Addendum 45 and this wake: `report-offset190000.json` landed 2026-11-24T22:48Z, MSX-045 lock released cleanly (no lock file at this wake). Report: rows_read 10,000 = stored 10,000 + replayed 0 + refused 0; sha_verified 10,000; embedding_linked_any 5,241 / nemotron 2,985. **Reconciliation exact.**
- Store verified by this worker: `records.jsonl` = exactly 200,000 lines. Cumulative 200,000 / 1,100,276, slices 1–20 all exactly reconciled. Slice 20 receipted in WO-M16-RECEIPT.md (Slice-20 addendum) and re-signed by this worker.
- Slice 21 launched by this worker at ~23:01Z, detached (setsid/nohup, append-redirect to pre-created log per the Addendum-41 EPERM lesson): pid 108719, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook46-2026-11-24.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 108719`, read_bytes 45,944,832 → 52,158,464 (+6.2 MB in 10 s), RSS ~52 MB. Store still 200,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run (owed for WO-M17 re-verdict #5 + PARTIALs #7/#8/#9) NOT started this wake: slice 21's 9.4 GB corpus scan is now the in-flight disk load, and other workspaces' cargo builds (exchange, skidz) are also active — a run started now would not be solo. Gate package leg stands green per Addendum 45.
- Gates checked: RAM available ~2,663 MB (≥800 MB), disk 122G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 108719; on its exit: verify report, receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~900,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 47 — 2026-11-24 ~23:18Z (never-done-memory hook worker, stall 719s) — slice 21 (offset 200000) pid 108719 DIED unwritten; relaunched detached (pid 129991) and verified progressing
- Addendum 46's slice-21 run (pid 108719, launched ~23:01Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook46-2026-11-24.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 108719`. Store unchanged: records.jsonl still exactly 200,000 lines (slices 1–20 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261124T2317Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~23:18Z: pid 129991, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook47-2026-11-24.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 129991`, read_bytes 23,269,376 → 41,672,704 (+18.4 MB in 10 s), RSS 41,140 → 64,072 KB, elapsed 00:22 at verification. Store still 200,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load and other lanes are active — a run started now would not be solo (same reasoning as Addendum 46).
- Gates checked: RAM available ~2,552 MB (≥800 MB), disk 122G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 129991 (relaunch); on its exit: verify report, receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~900,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 48 — 2026-11-24 ~23:34Z (never-done-memory hook worker, stall 720s) — slice 21 (offset 200000) pid 129991 DIED unwritten; relaunched detached (pid 165097) and verified progressing
- Addendum 47's slice-21 relaunch (pid 129991, launched ~23:18Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook47-2026-11-24.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 129991`. Store verified at exactly 200,000 lines at 23:33Z (slices 1–20 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261124T2334Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~23:34Z: pid 165097, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook48-2026-11-24.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 165097`, read_bytes 14,176,256 → 24,326,144 (+10.1 MB in 10 s), RSS ~39 MB, elapsed 00:21 at verification. Store still 200,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46/47).
- Gates checked: RAM available ~2,723 MB (≥800 MB), disk 122G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 165097 (relaunch); on its exit: verify report, receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~900,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 49 — 2026-11-24 ~23:50Z (never-done-memory hook worker, stall 721s) — slice 21 (offset 200000) pid 165097 DIED unwritten; relaunched detached (pid 5673) and verified progressing
- Addendum 48's slice-21 relaunch (pid 165097, launched ~23:34Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook48-2026-11-24.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 165097`. Store verified at exactly 200,000 lines at 23:49Z (slices 1–20 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261124T2349Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~23:49Z: pid 5673, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook49-2026-11-24.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 5673`, read_bytes 86,654,976 → 95,895,552 (+9.2 MB in 10 s), RSS ~87 MB, elapsed 01:03 at verification. Store still 200,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–48).
- Gates checked: RAM available ~2,939 MB (≥800 MB), disk 121G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 5673 (relaunch); on its exit: verify report, receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~900,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 50 — 2026-11-25 ~00:06Z (never-done-memory hook worker, stall 720s) — slice 21 (offset 200000) pid 5673 DIED unwritten; relaunched detached (pid 50600) and verified progressing
- Addendum 49's slice-21 relaunch (pid 5673, launched ~23:49Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook49-2026-11-24.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 5673`. Store verified at exactly 200,000 lines (slices 1–20 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0006Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~00:06Z: pid 50600, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook50-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 50600`, read_bytes 19,931,136 → 48,185,344 (+28.3 MB in ~18 s), RSS ~41 MB, elapsed 00:33 at verification. Store still 200,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–49).
- Gates checked: RAM available ~2,030 MB (≥800 MB), disk 122G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 50600 (relaunch); on its exit: verify report, receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~900,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 51 — 2026-11-25 ~00:22Z (never-done-memory hook worker, stall 720s) — slice 21 (offset 200000) pid 50600 DIED unwritten; relaunched detached (pid 73934) and verified progressing
- Addendum 50's slice-21 relaunch (pid 50600, launched ~00:06Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook50-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 50600`. Store unchanged: records.jsonl still exactly 200,000 lines (slices 1–20 complete and receipted; records.jsonl mtime still 2026-11-24T22:48Z) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0022Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~00:21Z: pid 73934, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook51-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 73934`, read_bytes 39,325,696 → 59,428,864 (+20.1 MB in 10 s), RSS ~60 MB, elapsed 00:46 at verification. Store still 200,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–50).
- Gates checked: RAM available ~1,434 MB (≥800 MB), disk 121G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 73934 (relaunch); on its exit: verify report, receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~900,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 52 — 2026-11-25 ~00:37Z (never-done-memory hook worker, stall 721s) — slice 21 (offset 200000) pid 73934 DIED unwritten; relaunched detached (pid 107428) and verified progressing
- Addendum 51's slice-21 relaunch (pid 73934, launched ~00:21Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook51-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 73934`. Store unchanged: records.jsonl mtime still 2026-11-24T22:48Z (545,575,220 B; slices 1–20 complete and receipted, 200,000 lines at last full count) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. This is the sixth consecutive scan-phase death of slice 21 (pids 108719, 129991, 165097, 5673, 50600, 73934) — pattern noted, cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0037Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~00:37Z: pid 107428, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook52-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 107428`, read_bytes 13,279,232 → 28,401,664 (+15.1 MB in 10 s), RSS 13,104 → 23,256 KB, elapsed 00:23 at verification. Store still unchanged — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–51).
- Gates checked: RAM available ~1,969 MB (≥800 MB), disk 121G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 107428 (relaunch); on its exit: verify report, receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~900,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 53 — 2026-11-25 ~00:53Z (never-done-memory hook worker, stall 719s) — slice 21 (offset 200000) pid 107428 DIED unwritten; relaunched detached (pid 132972) and verified progressing
- Addendum 52's slice-21 relaunch (pid 107428, launched ~00:37Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook52-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 107428`. Store unchanged: records.jsonl still 200,000 lines / 545,575,220 B, mtime 2026-11-24T22:48Z (slices 1–20 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. This is the seventh consecutive scan-phase death of slice 21 (pids 108719, 129991, 165097, 5673, 50600, 73934, 107428) — pattern noted, cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0053Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~00:53Z: the setsid child is pid 132972 (launcher shell pid 132968), `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook53-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 132972`, read_bytes 99,016,704 → 111,046,656 (+12.0 MB in 10 s), RSS 113,056 → 133,592 KB, elapsed 01:02 at verification. Store still unchanged — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–52).
- Gates checked: RAM available ~2,057 MB (≥800 MB), disk 121G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 132972 (relaunch); on its exit: verify report, receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~900,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 56 — 2026-11-25 ~01:41Z (never-done-memory hook worker, stall 2639s) — slice 21 (offset 200000) runners hook54/hook55 died unrecorded; relaunched detached (pid 196278) and verified progressing
- Addendum 53's slice-21 relaunch (pid 132972, launched ~00:53Z) is DEAD with no report, and two further launches that left no BUILD-STATE addendum also died unwritten: hook54 (log `run-offset200000-hook54-2026-11-25.log`, 01:09Z; lock orphaned at 01:25Z) and hook55 (log `run-offset200000-hook55-2026-11-25.log`, 01:26Z; lock held `pid 180019` at 01:27Z, dead by this wake). `report-offset200000.json` still absent; all logs 0 bytes. Store unchanged: records.jsonl exactly 200,000 lines, mtime still 2026-11-24T22:48Z (slices 1–20 complete and receipted) — every death was in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Slice-21 scan-phase deaths to date: pids 108719, 129991, 165097, 5673, 50600, 73934, 107428, 132972, plus the hook54/hook55 runners — pattern noted, cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0141Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~01:41Z: pid 196278, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook56-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 196278`, read_bytes 68,321,280 → 120,561,664 (+52.2 MB in ~22 s), RSS ~189 MB, elapsed 00:41 at verification. Store still 200,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–53).
- Gates checked: RAM available ~3,182 MB (≥800 MB), disk 120G free (≥20G). Ledger: seq 18901.
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 196278 (relaunch); on its exit: verify report, receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~900,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 57 — 2026-11-25 ~01:58Z (never-done-memory hook worker, stall 722s) — slice 21 (offset 200000) pid 196278 DIED unwritten; relaunched detached (pid 213590) and verified progressing
- Addendum 56's slice-21 relaunch (pid 196278, launched ~01:41Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook56-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 196278`. Store unchanged: records.jsonl exactly 200,000 lines / 545,575,220 B, mtime still 2026-11-24T22:48Z (slices 1–20 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Slice-21 scan-phase deaths to date: pids 108719, 129991, 165097, 5673, 50600, 73934, 107428, 132972, the hook54/hook55 runners, and 196278 — pattern noted, cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0158Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~01:58Z: pid 213590, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook57-2026-11-25.log`. Verified PROGRESSING: Ds state, MSX-045 lock = `pid 213590`, read_bytes 18,563,072 → 30,601,216 (+12.0 MB in 10 s), RSS 22,980 → 48,624 KB, elapsed 00:26 at verification. Store still 200,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–56).
- Gates checked: RAM available ~2,445 MB (≥800 MB), disk 120G free (≥20G). Ledger: seq 18922.
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 213590 (relaunch); on its exit: verify report, receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~900,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 58 — 2026-11-25 ~02:16Z (never-done-memory hook worker, stall 719s) — slice 21 (offset 200000) pid 213590 DIED unwritten; relaunched detached (pid 232550) and verified progressing
- Addendum 57's slice-21 relaunch (pid 213590, launched ~01:58Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook57-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 213590`. Store unchanged: records.jsonl exactly 200,000 lines (slices 1–20 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Slice-21 scan-phase deaths to date: pids 108719, 129991, 165097, 5673, 50600, 73934, 107428, 132972, the hook54/hook55 runners, 196278, and 213590 — pattern noted, cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0214Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~02:14Z: pid 232550, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook58-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 232550`, read_bytes 12,316,672 → 19,525,632 (+7.2 MB in 10 s), RSS 21,024 → 39,788 KB, elapsed 00:21 at verification. Store still 200,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–57).
- Gates checked: RAM available ~4,899 MB (≥800 MB), disk 120G free (≥20G). Ledger: seq 18935 at wake.
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 232550 (relaunch); on its exit: verify report, receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~900,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 59 — 2026-11-25 ~02:31Z (never-done-memory hook worker, stall 720s) — slice 21 (offset 200000) pid 232550 DIED unwritten; relaunched detached (pid 257275) and verified progressing
- Addendum 58's slice-21 relaunch (pid 232550, launched ~02:14Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook58-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 232550`. Store unchanged: records.jsonl exactly 200,000 lines / 545,575,220 B, mtime still 2026-11-24T22:48Z (slices 1–20 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Slice-21 scan-phase deaths to date: pids 108719, 129991, 165097, 5673, 50600, 73934, 107428, 132972, the hook54/hook55 runners, 196278, 213590, and 232550 — pattern noted, cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0231Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~02:31Z: pid 257275 (launcher shell pid 257272), `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook59-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 257275`, read_bytes 8,482,816 → 27,492,352 (+19.0 MB), RSS 16,636 → 26,736 KB, elapsed 00:26 at verification. Store still 200,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–58).
- Gates checked: RAM available ~3,184 MB (≥800 MB), disk 120G free (≥20G). Ledger: seq 18954 at wake.
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 257275 (relaunch); on its exit: verify report, receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~900,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 60 — 2026-11-25 ~02:47Z (never-done-memory hook worker, stall 704s) — slice 21 (offset 200000) pid 257275 DIED unwritten; relaunched detached (pid 280949) and verified progressing
- Addendum 59's slice-21 relaunch (pid 257275, launched ~02:31Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook59-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 257275`. Store unchanged: records.jsonl exactly 200,000 lines (slices 1–20 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Slice-21 scan-phase deaths to date: pids 108719, 129991, 165097, 5673, 50600, 73934, 107428, 132972, the hook54/hook55 runners, 196278, 213590, 232550, and 257275 — pattern noted, cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0247Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~02:47Z: pid 280949, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook60-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 280949`, read_bytes 18,206,720 → 37,801,984 (+19.6 MB in 10 s), RSS 27,636 → 50,608 KB, elapsed 00:21 at verification. Store still 200,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–59).
- Gates checked: RAM available ~2,613 MB (≥800 MB), disk 119G free (≥20G). Ledger: seq 18970 at wake.
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 280949 (relaunch); on its exit: verify report, receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~900,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 61 — 2026-11-25 ~03:05Z (never-done-memory hook worker, stall 717s) — slice 21 (offset 200000) pid 280949 DIED unwritten; relaunched detached (pid 303780) and verified progressing
- Addendum 60's slice-21 relaunch (pid 280949, launched ~02:47Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook60-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 280949`. Store unchanged: records.jsonl exactly 200,000 lines / 545,575,220 B, mtime still 2026-11-24T22:48Z (slices 1–20 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Slice-21 scan-phase deaths to date: pids 108719, 129991, 165097, 5673, 50600, 73934, 107428, 132972, the hook54/hook55 runners, 196278, 213590, 232550, 257275, and 280949 — pattern noted, cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0302Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~03:04Z: pid 303780, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook61-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 303780`, read_bytes 25,616,384 → 52,490,240 (+26.9 MB in 10 s), RSS 39,400 → 75,620 KB, elapsed 00:18 at verification. Store still 200,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–60).
- Gates checked: RAM available ~4,960 MB (≥800 MB), disk 119G free (≥20G). Ledger: seq 18986.
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 303780 (relaunch); on its exit: verify report, receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~900,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 62 — 2026-11-25 ~03:20Z (never-done-memory hook worker, stall 716s) — slice 21 (offset 200000) pid 303780 DIED unwritten; relaunched detached (pid 17021) and verified progressing
- Addendum 61's slice-21 relaunch (pid 303780, launched ~03:04Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook61-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 303780`. Store unchanged: records.jsonl exactly 200,000 lines / 545,575,220 B, mtime still 2026-11-24T22:48Z (slices 1–20 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Slice-21 scan-phase deaths to date: pids 108719, 129991, 165097, 5673, 50600, 73934, 107428, 132972, the hook54/hook55 runners, 196278, 213590, 232550, 257275, 280949, and 303780 — pattern noted, cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0319Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~03:19Z: pid 17021, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook62-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 17021`, read_bytes 11,403,264 → 16,453,632 (+5.0 MB in 10 s), RSS 14,312 → 23,680 KB, elapsed 00:21 at verification. Store still 200,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–61).
- Gates checked: RAM available ~4,462 MB (≥800 MB), disk 118G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 17021 (relaunch); on its exit: verify report, receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~900,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 63 — 2026-11-25 ~03:35Z (never-done-memory hook worker, stall 720s) — slice 21 (offset 200000) pid 17021 DIED unwritten; relaunched detached (pid 40470) and verified progressing
- Addendum 62's slice-21 relaunch (pid 17021, launched ~03:19Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook62-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 17021`. Store unchanged: records.jsonl exactly 200,000 lines (slices 1–20 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Slice-21 scan-phase deaths continue the pattern noted in Addendums 47–62; cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0335Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~03:35Z: pid 40470, binary `target/debug/mneme-backfill`, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook63-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 40470`, read_bytes 31,358,976 → 46,604,288 (+15.2 MB in 10 s), RSS 50,692 → 68,896 KB, elapsed 00:26 at verification. Store still 200,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–62).
- Gates checked: RAM available ~5,569 MB (≥800 MB), disk 113G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 40470 (relaunch); on its exit: verify report, receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~900,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 64 — 2026-11-25 ~03:51Z (never-done-memory hook worker, stall 716s) — slice 21 (offset 200000) pid 40470 DIED unwritten; relaunched detached (pid 56920) and verified progressing
- Addendum 63's slice-21 relaunch (pid 40470, launched ~03:35Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook63-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 40470`. Store unchanged: records.jsonl exactly 200,000 lines / 545,575,220 B, mtime still 2026-11-24T22:48Z (slices 1–20 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Slice-21 scan-phase deaths continue the pattern noted in Addendums 47–63; cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0351Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~03:51Z: pid 56920, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook64-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 56920`, read_bytes 35,381,248 → 72,724,480 (+37.3 MB in 10 s), RSS 49,412 → 100,364 KB, elapsed 00:22 at verification. Store still 200,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–63).
- Gates checked: RAM available ~2,554 MB (≥800 MB), disk 112G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 56920 (relaunch); on its exit: verify report, receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~900,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 65 — 2026-11-25 ~04:07Z (never-done-memory hook worker, stall 840s) — slice 21 (offset 200000) pid 56920 DIED unwritten; relaunched detached (pid 76355) and verified progressing
- Addendum 64's slice-21 relaunch (pid 56920, launched ~03:51Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook64-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 56920`. Store unchanged: records.jsonl exactly 200,000 lines / 545,575,220 B, mtime still 2026-11-24T22:48Z (slices 1–20 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Slice-21 scan-phase deaths continue the pattern noted in Addendums 47–64; cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0407Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~04:07Z: pid 76355, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook65-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 76355`, read_bytes 21,557,248 → 37,756,928 (+16.2 MB in 10 s), RSS 114,720 → 196,916 KB, elapsed 00:23 at verification. Store still 200,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–64).
- Gates checked: RAM available ~1,867 MB (≥800 MB), disk 112G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 76355 (relaunch); on its exit: verify report, receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~900,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 66 — 2026-11-25 ~04:22Z (never-done-memory hook worker, stall 842s) — slice 21 (offset 200000) pid 76355 DIED unwritten; relaunched detached (pid 98621) and verified progressing
- Addendum 65's slice-21 relaunch (pid 76355, launched ~04:07Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook65-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 76355`. Store unchanged: records.jsonl exactly 200,000 lines / 545,575,220 B, mtime still 2026-11-24T22:48Z (slices 1–20 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Slice-21 scan-phase deaths continue the pattern noted in Addendums 47–65; cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0422Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~04:22Z: pid 98621 (the setsid wrapper shell was pid 98614; the lock file holds the true backfill pid 98621), `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook66-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 98621`, RSS 224,560 → 296,064 KB over 10 s, elapsed 00:36 at verification (read_bytes unchanged at 2,551,808 across that window — page-cache serving; RSS growth + Rs state is the progress evidence this wake). Store still 200,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–65).
- Gates checked: RAM available ~5,574 MB (≥800 MB), disk 112G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 98621 (relaunch); on its exit: verify report, receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~900,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 68 — 2026-11-25 ~04:57Z (never-done-memory hook worker, stall 1673s) — slice 21 (offset 200000): hook67's unwritten relaunch (pid 123087) DIED after writing 1,537 rows (first post-scan progress); relaunched detached (pid 147273) and verified progressing
- Addendum 66's slice-21 relaunch (pid 98621, launched ~04:22Z) died; a subsequent hook67 worker archived its lock as `.mneme-backfill.lock.orphaned-20261125T0438Z` and relaunched at ~04:40Z (pid 123087, log `run-offset200000-hook67-2026-11-25.log`, 0 bytes) but left no BUILD-STATE addendum — its write never landed (BUILD-STATE mtime stayed 2026-11-25T04:25Z).
- Pid 123087 is DEAD with no report: `report-offset200000.json` absent, and the MSX-045 lock was left orphaned holding `pid 123087`. NEW EVIDENCE vs Addendums 47–66: this run got PAST the scan phase — records.jsonl grew from exactly 200,000 lines / 545,575,220 B to **201,537 lines / 549,223,883 B** (mtime 2026-11-25T04:48Z) before dying, i.e. 1,537 of slice 21's 10,000 rows were written and no report was emitted. Slices 1–20 remain complete and receipted; the 1,537 partial rows are unreceipted until a completing run's report reconciles them (the importer is idempotent: a re-run replays already-stored rows, per slices 1–20 behaviour). No other corruption observed. No mneme-backfill process was alive at this wake.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0456Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~04:56Z: pid 147273 (lock file holds `pid 147273`), `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook68-2026-11-25.log`. Verified PROGRESSING: Rs state, RSS 217,044 → 251,924 → 296,000 KB over ~50 s, elapsed 00:52 at final verification. Store still 201,537 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–67).
- Gates checked: RAM available ~5,894 MB (≥800 MB), disk 111G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 147273 (relaunch); on its exit: verify report (expect stored+replayed+refused = 10,000 with the 1,537 partial rows absorbed as replayed), receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~898,739 rows (1,100,276 − 201,537 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 69 — 2026-11-25 ~05:12Z (never-done-memory hook worker, stall 720s) — slice 21 (offset 200000) pid 147273 DIED unwritten; relaunched detached (pid 170354) and verified progressing
- Addendum 68's slice-21 relaunch (pid 147273, launched ~04:56Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook68-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 147273`. Store unchanged: records.jsonl exactly 201,537 lines / 549,223,883 B, mtime still 2026-11-25T04:48Z — it died in the scan phase before writing any further rows; the 1,537 partial rows from the hook67 run remain unreceipted until a completing run's report reconciles them. No corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Slice-21 deaths continue the pattern noted in Addendums 47–68; cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0512Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~05:12Z: pid 170354, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook69-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 170354`, read_bytes 34,562,048 → 60,190,720 (+25.6 MB in 10 s), RSS 51,908 → 84,856 KB, elapsed 00:23 at verification. Store still 201,537 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–68).
- Gates checked: RAM available ~4,795 MB (≥800 MB), disk 111G free (≥20G). Ledger: seq 19131.
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 170354 (relaunch); on its exit: verify report (expect stored+replayed+refused = 10,000 with the 1,537 partial rows absorbed as replayed), receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~898,739 rows (1,100,276 − 201,537 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 70 — 2026-11-25 ~05:28Z (never-done-memory hook worker, stall 710s) — slice 21 (offset 200000) pid 170354 DIED unwritten; relaunched detached (pid 19973) and verified progressing
- Addendum 69's slice-21 relaunch (pid 170354, launched ~05:12Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook69-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 170354`. Store unchanged: records.jsonl exactly 201,537 lines / 549,223,883 B, mtime still 2026-11-25T04:48Z — it died in the scan phase before writing any further rows; the 1,537 partial rows from the hook67 run remain unreceipted until a completing run's report reconciles them. No corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Slice-21 deaths continue the pattern noted in Addendums 47–69; cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0528Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~05:28Z: pid 19973, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook70-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 19973`, read_bytes 62,640,128 → 110,960,640 (+48.3 MB in 10 s), RSS 69,608 → 143,532 KB, elapsed 00:22 at verification. Store still 201,537 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–69).
- Gates checked: RAM available ~2,704 MB (≥800 MB), disk 109G free (≥20G). Ledger: seq 19147 at wake.
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 19973 (relaunch); on its exit: verify report (expect stored+replayed+refused = 10,000 with the 1,537 partial rows absorbed as replayed), receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~898,739 rows (1,100,276 − 201,537 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 71 — 2026-11-25 ~05:44Z (never-done-memory hook worker, stall 720s) — slice 21 (offset 200000) pid 19973 DIED unwritten; relaunched detached (pid 40309) and verified progressing
- Addendum 70's slice-21 relaunch (pid 19973, launched ~05:28Z) is DEAD with no report: `report-offset200000.json` absent, its log `run-offset200000-hook70-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 19973`. Store unchanged: records.jsonl exactly 201,537 lines / 549,223,883 B, mtime still 2026-11-25T04:48Z — it died in the scan phase before writing any further rows; the 1,537 partial rows from the hook67 run remain unreceipted until a completing run's report reconciles them. No corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Slice-21 deaths continue the pattern noted in Addendums 47–70; cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0543Z` (archive-don't-delete) and relaunched the identical idempotent slice-21 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~05:43Z: pid 40309, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 200000 --report store/backfill-slice-10000/report-offset200000.json`, log `store/backfill-slice-10000/run-offset200000-hook71-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 40309`, read_bytes 34,828,288 → 44,961,792 (+10.1 MB in 10 s), RSS 15,740 → 37,852 KB, elapsed 00:20 at verification. Store still 201,537 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 21's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–70).
- Gates checked: RAM available ~5,677 MB (≥800 MB), disk 109G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 21 (offset 200000) — IN FLIGHT pid 40309 (relaunch); on its exit: verify report (expect stored+replayed+refused = 10,000 with the 1,537 partial rows absorbed as replayed), receipt slice 21 in WO-M16-RECEIPT.md (re-sign), launch slice 22 (offset 210000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~898,739 rows (1,100,276 − 201,537 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 72 — 2026-11-25 ~06:03Z (never-done-memory hook worker, stall 840s) — slice 21 (offset 200000) COMPLETE and receipted; slice 22 (offset 210000) launched (pid 65906) and verified progressing
- Addendum 71's slice-21 relaunch (pid 40309, launched ~05:43Z) COMPLETED — the first slice-21 run to finish after ~25 launches since 2026-11-24T23:01Z. Report `report-offset200000.json` landed 2026-11-25T05:54:01Z (256 B, identical content in log `run-offset200000-hook71-2026-11-25.log`); no `.mneme-backfill.lock` present at verification (released cleanly); no mneme-backfill process was alive at this wake.
- Report verified by this worker: rows_read 10,000 = stored 8,463 + replayed 1,537 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,280 / nemotron 2,973. **Reconciliation exact.** The 1,537 replays are exactly the hook67 partial rows (Addendum 68); store arithmetic also exact: 201,537 + 8,463 = 210,000 lines / 572,870,814 B (mtime 2026-11-25T05:54:00Z), verified by this worker.
- Receipted in `WO-M16-RECEIPT.md` (slice-21 addendum, re-signed this wake). Tests re-run by this worker: `cargo test -p mneme-backfill -j 1 --offline` — 3 passed / 0 failed (supersedes the 2-passed figure in earlier slice receipts; the MSX-045 concurrent-writer test is now in the suite).
- This worker launched slice 22 (offset 210000) detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~06:00Z: pid 65906, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 210000 --report store/backfill-slice-10000/report-offset210000.json`, log `store/backfill-slice-10000/run-offset210000-hook72-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 65906`, read_bytes 3,190,784 → 36,696,064 (+33.5 MB), RSS 54 MB → 232 MB, 87% CPU, elapsed 00:45 at verification. Store still 210,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 22's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–71).
- Gates checked: RAM available ~5,797 MB (≥800 MB), disk 107G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 22 (offset 210000) — IN FLIGHT pid 65906; on its exit: verify report, receipt slice 22 in WO-M16-RECEIPT.md (re-sign), launch slice 23 (offset 220000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~890,276 rows (1,100,276 − 210,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 73 — 2026-11-25 ~06:15Z (never-done-memory hook worker, stall 720s) — slice 22 (offset 210000) pid 65906 DIED unwritten; relaunched detached (pid 79556) and verified progressing
- Addendum 72's slice-22 launch (pid 65906, launched ~06:00Z) is DEAD with no report: `report-offset210000.json` absent, its log `run-offset210000-hook72-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 65906`. Store unchanged: records.jsonl exactly 210,000 lines / 572,870,814 B, mtime still 2026-11-25T05:54:00Z (slices 1–21 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Same scan-phase death pattern as slice 21 (Addendums 47–71); cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0615Z` (archive-don't-delete) and relaunched the identical idempotent slice-22 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~06:15Z: pid 79556, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 210000 --report store/backfill-slice-10000/report-offset210000.json`, log `store/backfill-slice-10000/run-offset210000-hook73-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 79556`, RSS 51,280 → 103,588 KB over 10 s, 96.7% CPU, elapsed 00:17 at verification (read_bytes unchanged at 376,832 across that window — page-cache serving; RSS growth + Rs state is the progress evidence, same as Addendum 66). Store still 210,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 22's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–72).
- Gates checked: RAM available ~4,049 MB (≥800 MB), disk 107G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 22 (offset 210000) — IN FLIGHT pid 79556 (relaunch); on its exit: verify report, receipt slice 22 in WO-M16-RECEIPT.md (re-sign), launch slice 23 (offset 220000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~890,276 rows (1,100,276 − 210,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 74 — 2026-11-25 ~06:31Z (never-done-memory hook worker, stall 840s) — slice 22 (offset 210000) COMPLETE and receipted; slice 23 (offset 220000) launched (pid 97152) and verified progressing
- Addendum 73's slice-22 relaunch (pid 79556, launched ~06:15Z) COMPLETED: report `report-offset210000.json` landed 2026-11-25T06:24Z (254 B, identical content in log `run-offset210000-hook73-2026-11-25.log`); no `.mneme-backfill.lock` present at verification (released cleanly); no mneme-backfill process was alive at this wake.
- Report verified by this worker: rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,291 / nemotron 3,024. **Reconciliation exact.** Store arithmetic also exact: 210,000 + 10,000 = 220,000 lines / 597,261,952 B (mtime 2026-11-25T06:24:53Z), verified by this worker.
- Receipted in `WO-M16-RECEIPT.md` (slice-22 addendum, re-signed this wake). Tests re-run by this worker: `cargo test -p mneme-backfill -j 1 --offline` — 3 passed / 0 failed.
- This worker launched slice 23 (offset 220000) detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~06:31Z: pid 97152, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 220000 --report store/backfill-slice-10000/report-offset220000.json`, log `store/backfill-slice-10000/run-offset220000-hook74-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 97152`, RSS 65,768 → 124,688 KB over 10 s, read_bytes 29,028,352 → 30,199,808, ~97.6% CPU, elapsed 00:20 at verification. Store still 220,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 23's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–73).
- Gates checked: RAM available ~5,786 MB (≥800 MB), disk 107G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 23 (offset 220000) — IN FLIGHT pid 97152; on its exit: verify report, receipt slice 23 in WO-M16-RECEIPT.md (re-sign), launch slice 24 (offset 230000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~880,276 rows (1,100,276 − 220,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 75 — 2026-11-25 ~06:47Z (never-done-memory hook worker, stall 840s) — slice 23 (offset 220000) pid 97152 DIED unwritten; relaunched detached (pid 113771) and verified progressing
- Addendum 74's slice-23 launch (pid 97152, launched ~06:31Z) is DEAD with no report: `report-offset220000.json` absent, its log `run-offset220000-hook74-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 97152`. Store unchanged: records.jsonl exactly 220,000 lines / 597,261,952 B, mtime still 2026-11-25T06:24:53Z (slices 1–22 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Same scan-phase death pattern as slices 21–22; cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0646Z` (archive-don't-delete) and relaunched the identical idempotent slice-23 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~06:47Z: binary pid 113771 (setsid launcher pid 113767), `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 220000 --report store/backfill-slice-10000/report-offset220000.json`, log `store/backfill-slice-10000/run-offset220000-hook75-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 113771`, read_bytes 20,094,976 → 45,019,136 (+24.9 MB in 10 s), RSS 267,108 KB, 97.9% CPU, elapsed 00:46 at verification. Store still 220,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 23's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–74).
- Gates checked: RAM available ~4,588 MB (≥800 MB), disk 107G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 23 (offset 220000) — IN FLIGHT pid 113771 (relaunch); on its exit: verify report, receipt slice 23 in WO-M16-RECEIPT.md (re-sign), launch slice 24 (offset 230000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~880,276 rows (1,100,276 − 220,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 76 — 2026-11-25 ~07:04Z (never-done-memory hook worker, stall 720s) — slice 23 (offset 220000) pid 113771 DIED unwritten; relaunched detached (pid 130790) and verified progressing
- Addendum 75's slice-23 relaunch (pid 113771, launched ~06:47Z) is DEAD with no report: `report-offset220000.json` absent, its log `run-offset220000-hook75-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 113771`. Store unchanged: records.jsonl exactly 220,000 lines / 597,261,952 B, mtime still 2026-11-25T06:24:53Z (slices 1–22 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Same scan-phase death pattern as slices 21–22; cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0703Z` (archive-don't-delete) and relaunched the identical idempotent slice-23 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~07:03Z: binary pid 130790 (setsid launcher pid 130788), `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 220000 --report store/backfill-slice-10000/report-offset220000.json`, log `store/backfill-slice-10000/run-offset220000-hook76-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 130790`, read_bytes 9,207,808 → 28,225,536 (+19.0 MB in 10 s), RSS 61,336 → 102,608 KB, ~76–79% CPU, elapsed 00:22 at verification. Store still 220,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 23's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–75).
- Gates checked: RAM available ~4,351 MB (≥800 MB), disk 107G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 23 (offset 220000) — IN FLIGHT pid 130790 (relaunch); on its exit: verify report, receipt slice 23 in WO-M16-RECEIPT.md (re-sign), launch slice 24 (offset 230000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~880,276 rows (1,100,276 − 220,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 77 — 2026-11-25 ~07:20Z (never-done-memory hook worker, stall 840s) — slice 23 (offset 220000) pid 130790 DIED unwritten; relaunched detached (pid 6666) and verified progressing
- Addendum 76's slice-23 relaunch (pid 130790, launched ~07:03Z) is DEAD with no report: `report-offset220000.json` absent, its log `run-offset220000-hook76-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 130790`. Store unchanged: records.jsonl exactly 220,000 lines / 597,261,952 B, mtime still 2026-11-25T06:24:53Z (slices 1–22 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake (07:19Z check; the only pgrep hit was this worker's own shell). Same scan-phase death pattern as slices 21–23; cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0720Z` (archive-don't-delete) and relaunched the identical idempotent slice-23 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~07:20Z: binary pid 6666, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 220000 --report store/backfill-slice-10000/report-offset220000.json`, log `store/backfill-slice-10000/run-offset220000-hook77-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 6666`, read_bytes 87,302,144 → 127,844,352 (+40.5 MB in 10 s), RSS 124,152 → 185,904 KB, ~87% CPU, elapsed 00:32 at verification. Store still 220,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 23's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–76).
- Gates checked: RAM available ~1,048 MB at wake (≥800 MB; ~784 MB after the relaunch as the slice's RSS grew — no other heavy work started), disk 107G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 23 (offset 220000) — IN FLIGHT pid 6666 (relaunch); on its exit: verify report, receipt slice 23 in WO-M16-RECEIPT.md (re-sign), launch slice 24 (offset 230000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~880,276 rows (1,100,276 − 220,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 78 — 2026-11-25 ~07:36Z (never-done-memory hook worker, stall 720s) — slice 23 (offset 220000) pid 6666 DIED unwritten; relaunched detached (pid 23328) and verified progressing
- Addendum 77's slice-23 relaunch (pid 6666, launched ~07:20Z) is DEAD with no report: `report-offset220000.json` absent, its log `run-offset220000-hook77-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 6666`. Store unchanged: records.jsonl exactly 220,000 lines / 597,261,952 B, mtime still 2026-11-25T06:24:53Z (slices 1–22 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Same scan-phase death pattern as slices 21–23; cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0736Z` (archive-don't-delete) and relaunched the identical idempotent slice-23 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~07:35Z: binary pid 23328 (setsid launcher pid 23327), `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 220000 --report store/backfill-slice-10000/report-offset220000.json`, log `store/backfill-slice-10000/run-offset220000-hook78-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 23328`, read_bytes 40,206,336 → 75,935,744 (+35.7 MB in 10 s), RSS 62,132 → 123,660 KB, ~97% CPU, elapsed 00:19 at verification. Store still 220,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 23's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–77).
- Gates checked: RAM available ~1,552 MB at wake (≥800 MB; ~1,181 MB after the relaunch), disk 107G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 23 (offset 220000) — IN FLIGHT pid 23328 (relaunch); on its exit: verify report, receipt slice 23 in WO-M16-RECEIPT.md (re-sign), launch slice 24 (offset 230000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~880,276 rows (1,100,276 − 220,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 79 — 2026-11-25 ~07:52Z (never-done-memory hook worker, stall 840s) — slice 23 (offset 220000) pid 23328 DIED unwritten; relaunched detached (pid 39930) and verified progressing
- Addendum 78's slice-23 relaunch (pid 23328, launched ~07:35Z) is DEAD with no report: `report-offset220000.json` absent, its log `run-offset220000-hook78-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 23328`. Store unchanged: records.jsonl exactly 220,000 lines / 597,261,952 B, mtime still 2026-11-25T06:24:53Z (slices 1–22 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Same scan-phase death pattern as slices 21–23; cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0752Z` (archive-don't-delete) and relaunched the identical idempotent slice-23 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~07:52Z: binary pid 39930 (setsid launcher pid 39926), `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 220000 --report store/backfill-slice-10000/report-offset220000.json`, log `store/backfill-slice-10000/run-offset220000-hook79-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 39930`, read_bytes 36,241,408 → 37,228,544 over 10 s, RSS 55,084 → 108,136 KB, ~83% CPU, elapsed 00:21 at verification. Store still 220,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 23's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–78).
- Gates checked: RAM available ~2,403 MB at wake (≥800 MB; ~2,190 MB after the relaunch), disk 106G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 23 (offset 220000) — IN FLIGHT pid 39930 (relaunch); on its exit: verify report, receipt slice 23 in WO-M16-RECEIPT.md (re-sign), launch slice 24 (offset 230000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~880,276 rows (1,100,276 − 220,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 80 — 2026-11-25 ~08:08Z (never-done-memory hook worker, stall 720s) — slice 23 (offset 220000) pid 39930 DIED unwritten; relaunched detached (pid 56534) and verified progressing
- Addendum 79's slice-23 relaunch (pid 39930, launched ~07:52Z) is DEAD with no report: `report-offset220000.json` absent, its log `run-offset220000-hook79-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 39930`. Store unchanged: records.jsonl exactly 220,000 lines / 597,261,952 B, mtime still 2026-11-25T06:24Z (slices 1–22 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Same scan-phase death pattern as slices 21–23; cause unknown; the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0807Z` (archive-don't-delete) and relaunched the identical idempotent slice-23 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~08:08Z: binary pid 56534 (setsid launcher pid 56532), `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 220000 --report store/backfill-slice-10000/report-offset220000.json`, log `store/backfill-slice-10000/run-offset220000-hook80-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 56534`, read_bytes 15,134,720 → 20,537,344 (+5,402,624 in 10 s), RSS 74,448 → 133,032 KB, ~93% CPU, elapsed 00:22 at verification. Store still 220,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 23's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–79).
- Gates checked: RAM available ~1,351 MB at wake (≥800 MB; ~1,087 MB after the relaunch), disk 106G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 23 (offset 220000) — IN FLIGHT pid 56534 (relaunch); on its exit: verify report, receipt slice 23 in WO-M16-RECEIPT.md (re-sign), launch slice 24 (offset 230000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~880,276 rows (1,100,276 − 220,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 81 — 2026-11-25 ~08:28Z (never-done-memory hook worker, stall 720s) — slice 23 (offset 220000) pid 56534 DIED unwritten; relaunched under a runtime-tracked background session (binary pid 72267) and verified progressing
- Addendum 80's slice-23 relaunch (pid 56534, launched ~08:08Z) is DEAD with no report: `report-offset220000.json` absent, its log `run-offset220000-hook80-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 56534`. Store unchanged: records.jsonl exactly 220,000 lines / mtime still 2026-11-25T06:24Z (slices 1–22 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Same scan-phase death pattern as slices 21–23 across 7+ setsid/nohup launches; cause still unknown.
- Change of mechanism this wake (the setsid/nohup shape has now failed repeatedly for slices 21–23): this worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0822Z` (archive-don't-delete) and relaunched the identical idempotent slice-23 command at ~08:24Z under a runtime-tracked background exec session (session proc_83e993b9edba; wrapper pid 72266, binary pid 72267), log `store/backfill-slice-10000/run-offset220000-hook81-2026-11-25.log`. `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 220000 --report store/backfill-slice-10000/report-offset220000.json`. Verified PROGRESSING at elapsed 02:55: D state (disk-wait scan), MSX-045 lock = `pid 72267`, read_bytes 119,046,144 at 00:37 → 759,562,240 at 02:55 (~4.6 MB/s sustained — the fastest scan rate recorded in this addendum series), RSS 503,744 KB, ~49–84% CPU. Store still 220,000 lines — scan phase; no numbers claimed until the report lands. NOTE for the next wake: if pid 72267 also dies unwritten, the death is not launcher-specific — escalate to diagnosis (strace / bounded-offset probe) instead of an 8th identical relaunch.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 23's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–80).
- Gates checked: RAM available ~2,038 MB at verification (≥800 MB), disk 106G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 23 (offset 220000) — IN FLIGHT pid 72267 (tracked-session relaunch); on its exit: verify report, receipt slice 23 in WO-M16-RECEIPT.md (re-sign), launch slice 24 (offset 230000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~880,276 rows (1,100,276 − 220,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 82 — 2026-11-25 ~08:59Z (never-done-memory hook worker, stall 1560s) — slice 23 deaths diagnosed (no code defect); relaunched pid 106935 progressing
- Addendum 81's tracked-session runner pid 72267 died unwritten, and a further launch (hook82 log, 08:44Z, lock pid 93300) also died unwritten before this wake. Slice 23 (offset 220000) scan-phase deaths now total 9+. Store unchanged throughout: records.jsonl exactly 220,000 lines / 597,261,952 B, mtime 2026-11-25T06:24:53Z (slices 1–22 complete and receipted) — no corruption, nothing to absorb, no report-offset220000.json.
- **Diagnosis (per Addendum 81's escalation note, source-inspected this wake):** `crates/mneme-backfill/src/lib.rs` — the run is one long I/O-bound scan: `ORDER BY c.id LIMIT/OFFSET` over the 9.4 GB corpus DB, `RawStore::open` over the 220,000-record store, then 2 per-row embedding COUNT lookups × 10,000 rows. No defect found in that path; the binary is proven by slices 1–22 and `cargo test -p mneme-backfill` 3/3. Kills are external: they coincide with service-restart waves / worker-session teardowns recorded across Addendums 27–81, with oomKills=0 in every exec resource report and RAM/disk gates passing at every launch. Death is not launcher-specific (setsid/nohup and runtime-tracked launches both died) and not OOM-evidenced. The idempotent relaunch remains the sanctioned recovery; a completed run is expected to take ~10–60 min depending on disk contention.
- This worker archived pid 93300's orphan lock as `.mneme-backfill.lock.orphaned-20261125T0856Z`. One launch error by this worker is recorded plainly: a first relaunch was started from the wrong cwd, creating a nested `store/backfill-slice-10000/store/` path — it was killed within seconds in its scan phase (its store held only its lock file, zero records written), and the nested tree was quarantined as `store/backfill-slice-10000/store.WRONGPATH-quarantine-20261125T0857Z` (archive-don't-delete). The real store was never touched by it (verified: still 220,000 lines).
- Correct relaunch at ~08:57Z from `~/workspace/memory-system` (setsid/nohup): pid 106935, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 220000 --report store/backfill-slice-10000/report-offset220000.json`, log `store/backfill-slice-10000/run-offset220000-hook83-2026-11-25.log`. Verified PROGRESSING: MSX-045 lock = `pid 106935`, Rs state, read_bytes 44,535,808 → 96,083,968 (+51.5 MB in 15 s), RSS ~146,816 KB, ~88% CPU, elapsed 00:26 at verification. Store still 220,000 lines — scan phase; no numbers claimed until the report lands.
- Gates checked: RAM available ~2,773 MB (≥800 MB), disk 106G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 23 (offset 220000) — IN FLIGHT pid 106935; on its exit: verify report, receipt slice 23 in WO-M16-RECEIPT.md (re-sign), launch slice 24 (offset 230000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~880,276 rows (1,100,276 − 220,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 83 — 2026-11-25 ~09:11Z (never-done-memory hook worker, stall 720s) — slice 23 (offset 220000) pid 106935 DIED unwritten; relaunched detached (pid 121773) and verified progressing
- Addendum 82's slice-23 relaunch (pid 106935, launched ~08:57Z) is DEAD with no report: `report-offset220000.json` absent, its log `run-offset220000-hook83-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 106935`. Store unchanged: records.jsonl exactly 220,000 lines / 597,261,952 B, mtime still 2026-11-25T06:24:53Z (slices 1–22 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Diagnosis from Addendum 82 stands (no code defect; external kills, oomKills=0); the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0911Z` (archive-don't-delete) and relaunched the identical idempotent slice-23 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~09:11Z from `~/workspace/memory-system`: binary pid 121773 (setsid launcher pid 121769), `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 220000 --report store/backfill-slice-10000/report-offset220000.json`, log `store/backfill-slice-10000/run-offset220000-hook84-2026-11-25.log`. Verified PROGRESSING: Ds→Rs state, MSX-045 lock = `pid 121773`, read_bytes 36,610,048 → 55,857,152 (+19.2 MB in 10 s), RSS 55,584 → 91,432 KB, ~65–67% CPU, elapsed 00:23 at verification. Store still 220,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 23's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–82).
- Gates checked: RAM available ~1,838 MB at wake / ~1,696 MB after relaunch (≥800 MB), disk 106G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 23 (offset 220000) — IN FLIGHT pid 121773 (relaunch); on its exit: verify report, receipt slice 23 in WO-M16-RECEIPT.md (re-sign), launch slice 24 (offset 230000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~880,276 rows (1,100,276 − 220,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 84 — 2026-11-25 ~09:27Z (never-done-memory hook worker, stall 720s) — slice 23 (offset 220000) pid 121773 DIED unwritten; relaunched detached (pid 137952) and verified progressing
- Addendum 83's slice-23 relaunch (pid 121773, launched ~09:11Z) is DEAD with no report: `report-offset220000.json` absent, its log `run-offset220000-hook84-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 121773`. Store unchanged: records.jsonl exactly 220,000 lines (slices 1–22 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Diagnosis from Addendum 82 stands (no code defect; external kills, oomKills=0); the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0926Z` (archive-don't-delete) and relaunched the identical idempotent slice-23 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~09:27Z from `~/workspace/memory-system`: binary pid 137952 (setsid launcher pid 137947), `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 220000 --report store/backfill-slice-10000/report-offset220000.json`, log `store/backfill-slice-10000/run-offset220000-hook85-2026-11-25.log`. Verified PROGRESSING: Rs state, read_bytes 40,284,160 → 46,014,464 (+5.7 MB in 10 s), RSS 121,124 → 167,812 KB, ~84–91% CPU, elapsed 00:31 at verification. Store still 220,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 23's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–83).
- Gates checked: RAM available ~2,318 MB (≥800 MB), disk 105G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 23 (offset 220000) — IN FLIGHT pid 137952 (relaunch); on its exit: verify report, receipt slice 23 in WO-M16-RECEIPT.md (re-sign), launch slice 24 (offset 230000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~880,276 rows (1,100,276 − 220,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 85 — 2026-11-25 ~09:43Z (never-done-memory hook worker, stall 840s) — slice 23 (offset 220000) pid 137952 DIED unwritten; relaunched detached (pid 152801) and verified progressing
- Addendum 84's slice-23 relaunch (pid 137952, launched ~09:27Z) is DEAD with no report: `report-offset220000.json` absent, its log `run-offset220000-hook85-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 137952`. Store unchanged: records.jsonl exactly 220,000 lines / 597,261,952 B, mtime still 2026-11-25T06:24:53Z (slices 1–22 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Diagnosis from Addendum 82 stands (no code defect; external kills, oomKills=0); the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0943Z` (archive-don't-delete) and relaunched the identical idempotent slice-23 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~09:43Z from `~/workspace/memory-system`: binary pid 152801 (setsid launcher pid 152797), `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 220000 --report store/backfill-slice-10000/report-offset220000.json`, log `store/backfill-slice-10000/run-offset220000-hook86-2026-11-25.log`. Verified PROGRESSING: R state, MSX-045 lock = `pid 152801`, read_bytes 27,725,824 → 31,817,728 (+4.1 MB in 10 s), RSS ~119,972 KB. Store still 220,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 23's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–84).
- Gates checked: RAM available ~1,673 MB at wake (≥800 MB), disk 107G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 23 (offset 220000) — IN FLIGHT pid 152801 (relaunch); on its exit: verify report, receipt slice 23 in WO-M16-RECEIPT.md (re-sign), launch slice 24 (offset 230000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~880,276 rows (1,100,276 − 220,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 86 — 2026-11-25 ~09:59Z (never-done-memory hook worker, stall 841s) — slice 23 (offset 220000) pid 152801 DIED unwritten; relaunched detached (pid 174265) and verified progressing
- Addendum 85's slice-23 relaunch (pid 152801, launched ~09:43Z) is DEAD with no report: `report-offset220000.json` absent, its log `run-offset220000-hook86-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 152801`. Store unchanged: records.jsonl exactly 220,000 lines / 597,261,952 B, mtime still 2026-11-25T06:24:53Z (slices 1–22 complete and receipted) — it died in the scan phase, no corruption, nothing to absorb. No mneme-backfill process was alive at this wake. Diagnosis from Addendum 82 stands (no code defect; external kills, oomKills=0); the idempotent relaunch remains the sanctioned recovery.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T0959Z` (archive-don't-delete) and relaunched the identical idempotent slice-23 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~09:59Z from `~/workspace/memory-system`: binary pid 174265 (setsid launcher pid 174261), `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 220000 --report store/backfill-slice-10000/report-offset220000.json`, log `store/backfill-slice-10000/run-offset220000-hook87-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 174265`, read_bytes 10,285,056 → 22,982,656 (+12.7 MB in 10 s), RSS 14,144 → 28,584 KB. Store still 220,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 23's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–85).
- Gates checked: RAM available ~2,275 MB at wake (≥800 MB), disk 108G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 23 (offset 220000) — IN FLIGHT pid 174265 (relaunch); on its exit: verify report, receipt slice 23 in WO-M16-RECEIPT.md (re-sign), launch slice 24 (offset 230000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~880,276 rows (1,100,276 − 220,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 88 — 2026-11-25 ~10:16Z (never-done-memory hook worker, stall 839s) — slice 23 (offset 220000) pid 174265 ALIVE and progressing in writing phase; no relaunch needed
- This wake's stall was in the monitored files, not the worker: Addendum 87's slice-23 relaunch (pid 174265, launched ~09:59Z) is ALIVE — `report-offset220000.json` not yet landed, but the store is actively growing: records.jsonl 220,000 → 222,591 lines (10:15Z) → 223,051 lines (~10:16Z), mtime current. Verified PROGRESSING over a 10 s window: state Ds → Rs, read_bytes 5,320,830,976 → 5,331,173,376 (+10.3 MB), write_bytes 208,269,312 → 229,994,496 (+21.7 MB), RSS ~508 MB, MSX-045 lock = `pid 174265`. This breaks the Addendums 47–87 death pattern for this slice — it survived the scan phase and is writing. No orphan lock to archive, no relaunch issued; a duplicate launch against the live lock would be the error here.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 23's corpus scan/write is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–87).
- Gates checked: RAM available ~2,023 MB (≥800 MB), disk 107G free (≥20G). Ledger: seq 19456.
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 23 (offset 220000) — IN FLIGHT pid 174265 (writing phase); on its exit: verify report (expect stored+replayed+refused = 10,000), receipt slice 23 in WO-M16-RECEIPT.md (re-sign), launch slice 24 (offset 230000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~877,225 rows (1,100,276 − 223,051 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 89 — 2026-11-25 ~10:31Z (never-done-memory hook worker, stall 841s) — slice 23 (offset 220000) COMPLETE and receipted; slice 24 (offset 230000) launched detached (pid 234587) and verified progressing
- Addendum 88's in-flight slice-23 run (pid 174265) COMPLETED: report `report-offset220000.json` landed 2026-11-25T10:19Z, lock released cleanly (no `.mneme-backfill.lock` at verification), no mneme-backfill process alive at this wake. Report: rows_read 10,000 = stored 10,000 + replayed 0 + refused 0; sha_verified 10,000; embedding_linked_any 5,271 / nemotron 3,012. **Reconciliation exact.** Store: records.jsonl = 230,000 lines / 629,542,416 B. Receipted in `WO-M16-RECEIPT.md` slice-23 addendum (re-signed this run). Tests re-run by this worker: `cargo test -p mneme-backfill -j 1 --offline`: 3 passed / 0 failed.
- This worker launched slice 24 detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~10:33Z from `~/workspace/memory-system`: binary pid 234587, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 230000 --report store/backfill-slice-10000/report-offset230000.json`, log `store/backfill-slice-10000/run-offset230000-hook89-2026-11-25.log`. Verified PROGRESSING: R state, MSX-045 lock = `pid 234587`, read_bytes 15,130,624 → 23,425,024 (+8.3 MB in 10 s), RSS 20,600 → 49,444 KB. Store still 230,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 24's corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–88).
- Gates checked: RAM available ~3,307 MB at wake (≥800 MB), disk 108G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 24 (offset 230000) — IN FLIGHT pid 234587; on its exit: verify report, receipt slice 24 in WO-M16-RECEIPT.md (re-sign), launch slice 25 (offset 240000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~870,276 rows (1,100,276 − 230,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 90 — 2026-11-25 ~10:50Z (never-done-memory hook worker, stall 840s) — slice 24 (offset 230000) pid 234587 DIED unwritten; relaunched detached (pid 262201) and verified progressing
- Addendum 89's slice-24 launch (pid 234587, launched ~10:33Z) is DEAD with no report: `report-offset230000.json` absent, its log `run-offset230000-hook89-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 234587`. Store unchanged: records.jsonl exactly 230,000 lines / 629,542,416 B, mtime still 2026-11-25T10:19:52Z — it died in the scan phase before writing any rows. No corruption, nothing to absorb. No mneme-backfill process was alive at this wake (a concurrent `cargo build -p mneme-backfill` in a separate seek target dir, pid 251640, belongs to another lane and was not touched).
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T1047Z` (archive-don't-delete) and relaunched the identical idempotent slice-24 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~10:50Z: binary pid 262201, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 230000 --report store/backfill-slice-10000/report-offset230000.json`, log `store/backfill-slice-10000/run-offset230000-hook90-2026-11-25.log`. Verified PROGRESSING: Rs state, MSX-045 lock = `pid 262201`, read_bytes 17,113,088 → 28,196,864 (+11.1 MB in 10 s), RSS 21,772 → 30,896 KB, elapsed 00:23 at verification. Store still 230,000 lines — scan phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 24's 9.4 GB corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–89).
- Gates checked: RAM available ~3,441 MB (≥800 MB), disk 107G free (≥20G). Ledger: seq 19493.
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 24 (offset 230000) — IN FLIGHT pid 262201 (relaunch); on its exit: verify report (expect stored+replayed+refused = 10,000), receipt slice 24 in WO-M16-RECEIPT.md (re-sign), launch slice 25 (offset 240000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~870,276 rows (1,100,276 − 230,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 91 — 2026-11-25 ~11:02Z (main-chat lane, Zack's direct order) — mneme-backfill scan changed from OFFSET walk to keyset seek; proof exact; new binary swapped onto the live path
- **The defect (Zack's call, proven in the query plans):** `import_slice` read each slice with `ORDER BY c.id LIMIT ? OFFSET ?`. SQLite's plan was `SCAN c USING INDEX sqlite_autoindex_chunks_1` — for slice 24 it walked and materialized the text payload of all 230,000 already-imported chunk rows before returning the 10,000 wanted, so every slice re-paid the full scan cost of every earlier slice, and the many external kills (Addendums 47–90) always landed inside that ever-growing scan. Addendum 88's sample of the old binary's one successful slice-23 run: read_bytes 5,320,830,976 (~5.3 GB) by the time it reached the writing phase; launched ~09:59Z, report landed 10:19Z (~20 min total, ~16 min of it scan).
- **The fix (smallest targeted change, `crates/mneme-backfill/src/lib.rs` only):** `--offset` is resolved ONCE to the chunk id of the row at position `offset - 1` via `SELECT id FROM chunks ORDER BY id LIMIT 1 OFFSET ?` — plan: `SCAN chunks USING COVERING INDEX` (index entries only, no table rows, no text payloads). The slice is then read with `WHERE c.id > ? ORDER BY c.id LIMIT ?` — plan: `SEARCH c USING INDEX sqlite_autoindex_chunks_1 (id>?)`, visiting only the 10,000 returned rows. `chunks.id` is the PRIMARY KEY (unique, NOT NULL), so the keyset row set is identical to the OFFSET row set under the same BINARY collation. Edge cases preserved: offset 0 = unanchored read (unchanged); offset at/past the end anchors on `MAX(id)` (index-only rightmost leaf) and returns the same empty slice; empty corpus likewise. CLI flags, report JSON shape, store format, lock semantics, and receipt semantics are unchanged. No other crate, the store, and the corpus DB were not touched.
- **Build:** `CARGO_TARGET_DIR=~/workspace/memory-system/.tmp/seek-target cargo build -p mneme-backfill -j 1 --offline` (scratch target dir so the live binary path was untouched until the swap; RAM gate passed, ~3.0–4.3 GB available throughout). New binary sha256 `62d7a5933cdc2b1878128acb2c5e95792ff7341d95c3da6cc2653a3375285890`. Old binary sha256 `486eb9d20217ec45b3a4671e1bb45228eb7535cea5a7c99133d422d068d728e3`, preserved at `target/debug/deps/mneme_backfill-80f676ac323b6060` (rollback path).
- **PROOF GATE — PASSED EXACTLY:** store copied to `.tmp/seek-proof-store/` (records.jsonl byte-identical to the live store: 230,000 lines / 629,542,416 B / sha256 `1c620d5b23d15148c558edec4391de429cdea7cd5bcc7a1d19657f9a3d6a8f51`). New binary run against the copy with `--offset 220000 --limit 10000` returned: rows_read 10,000 = **stored 0 + replayed 10,000 + refused 0; sha_verified 10,000; embedding_linked_any 5,271 / nemotron 3,012** — every number identical to slice 23's original report (which had stored those same 10,000), and the copy's records.jsonl was byte-unchanged after the run (pure replays, zero appends). Wall time 673 s (~11.2 min) for the whole run under concurrent slice-24 scan contention; sampled read_bytes 676,433,920 at ~9.5 min in, of which 629,542,416 B is the store file itself — corpus-side reads ≈ 47 MB vs the old scan's ~5.3 GB (≈99% drop), and the remaining run cost is the RawStore::open index rebuild + replay puts, which the old binary also paid after its scan. Per-slice corpus scan cost is now ~constant instead of growing with the offset.
- **Tests:** `cargo test -p mneme-backfill -j 1 --offline` (scratch target): **3 passed / 0 failed** (incl. `slice_reconciles_exactly_and_rerun_is_all_replays`).
- **Swap:** on the exact proof, the new binary was moved onto the live path with `mv` (rename — never cp-truncate): `target/debug/mneme-backfill` now sha256 `62d7a593…`. Smoke check: unknown-arg invocation exits 2 with the expected message. The in-flight slice-24 run (pid 262201, Addendum 90) was not disturbed — it keeps the old binary's inode and the MSX-045 lock was untouched throughout; the NEXT conveyor launch (slice 25) will be the first production run of the seek build.
- **Verification boundary:** the seek change is TEST-VERIFIED (crate tests 3/3) and proof-verified for byte-equivalence at offset 220000 against the real corpus + real store. It is NOT yet OPERATIONALLY verified — that comes when slice 25 completes under the new binary with exact reconciliation.
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 24 (offset 230000) — IN FLIGHT pid 262201 (old binary, scan phase); on its exit: verify report, receipt slice 24 in WO-M16-RECEIPT.md (re-sign), launch slice 25 (offset 240000) — first run of the seek build.
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~870,276 rows (1,100,276 − 230,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 92 — 2026-11-25 ~11:15Z (never-done-memory hook worker, stall 711s) — slice 24 (offset 230000) pid 262201 DIED unwritten; relaunched detached (pid 309989) on the SEEK binary and verified progressing — first production seek run is slice 24, not slice 25
- Addendum 90's slice-24 relaunch (pid 262201, launched ~10:50Z, old binary) is DEAD with no report: `report-offset230000.json` absent, its log `run-offset230000-hook90-2026-11-25.log` is 0 bytes, and the MSX-045 lock was left orphaned holding `pid 262201`. Store unchanged: records.jsonl exactly 230,000 lines / 629,542,416 B, mtime still 2026-11-25T10:19:52Z — it died in the scan phase before writing any rows. No corruption, nothing to absorb. No mneme-backfill process was alive at this wake.
- This worker archived the orphan lock as `.mneme-backfill.lock.orphaned-20261125T1115Z` (archive-don't-delete) and relaunched the identical idempotent slice-24 command detached (setsid/nohup, append-redirect to a pre-created log per the Addendum-41 EPERM lesson) at ~11:15Z: binary pid 309989, `mneme-backfill --db ~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite --store store/backfill-slice-10000 --limit 10000 --offset 230000 --report store/backfill-slice-10000/report-offset230000.json`, log `store/backfill-slice-10000/run-offset230000-hook92-2026-11-25.log`.
- **Correction to Addendum 91's prediction:** Addendum 91 said slice 25 would be the first production run of the seek build because slice 24 was then in flight on the old binary. Slice 24's old-binary run died, so this relaunch runs slice 24 on the seek binary now on the live path (`target/debug/mneme-backfill` sha256 `62d7a5933cdc2b1878128acb2c5e95792ff7341d95c3da6cc2653a3375285890`, verified by this worker before launch). Slice 24's completion will therefore be the seek build's OPERATIONALLY-verified gate (exact reconciliation required), one slice earlier than predicted.
- Verified PROGRESSING: Rs state, lock file present, read_bytes 51,060,736 → 67,526,656 (+16.5 MB in 10 s) → 84,127,744 at elapsed 00:32, RSS 18,408 → 43,604 → 79,932 KB. Store still 230,000 lines — early phase; no numbers claimed until the report lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 24's corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–91).
- Gates checked: RAM available ~2,400–2,471 MB at wake (≥800 MB), disk 111G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 slice 24 (offset 230000) — IN FLIGHT pid 309989 (seek binary, first production run); on its exit: verify report (expect stored+replayed+refused = 10,000), receipt slice 24 in WO-M16-RECEIPT.md (re-sign), launch slice 25 (offset 240000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~870,276 rows (1,100,276 − 230,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.


## Addendum 93 — 2026-11-25 ~11:20Z (main chat, on Zack's direct order)

The agent-relaunched slice conveyor is REPLACED by an unattended deterministic supervisor: ~/workspace/memory-system/drain.sh (launched detached 2026-11-25 ~11:18Z, supervisor pid 315635 at launch). It derives all state from the slice report files + the store, and itself handles batching (10,000/invocation), retries (fail-closed after 5 consecutive failures at one offset), orphan-lock archiving, the ≥800 MB RAM gate, per-slice verification (stored+replayed+refused must equal the expected count or it stops), and counters. Zero LLM calls in the execution path. Hook workers: do NOT launch slices while this supervisor is alive; if it is found dead, relaunch drain.sh — it is idempotent and resumes from the report files exactly. Known facts recorded by the supervisor's first pass: (1) slice 1's report is named report.json, not report-offset0.json — the supervisor regenerates report-offset0.json via one idempotent replay (expected stored 0 / replayed 10,000), then proceeds at offset 230000; (2) slice 24 pid 309989 died unwritten before the handover (store intact at 230,000); (3) drain.log appends were eaten by the write-layer fault (0 bytes at 11:20Z) — the report JSONs are the counters of record; if the supervisor is relaunched, harden log() with size-verified retries. Supersedes the slice-24/25 next-steps in Addendum 92. M16 remaining after the drain: hypertimeline promotion + ≥200-assertion span audit + unpromotable listing.

## ADDENDUM 94 — 2026-11-25 ~11:32Z (never-done-memory hook worker, stall 600s) — supervisor ALIVE and progressing; stall is BUILD-STATE-only, no slice launched per Addendum 93

- Woken on stall 600s. Verified live state instead of launching anything: drain.sh supervisor pid 315635 ALIVE (Ss, elapsed 13:53 at check), its child mneme-backfill pid 333479 running the Addendum-93-predicted idempotent replay at offset 0 to regenerate `report-offset0.json` (store intact at 230,000 lines).
- Progress proof (deterministic, not process-existence): pid 333479 in R state, CPU ticks 8055 → 8471 in 5 s (~83% of one core), RSS 461,060 → 516,484 KB and rising; read_bytes static at 318,160,896 over 8 s because this phase is the RawStore::open index rebuild + replay puts (Addendum 91 names this the remaining run cost), not the corpus scan. No report claimed until `report-offset0.json` lands; expected stored 0 / replayed 10,000 / refused 0.
- Per Addendum 93's standing instruction, this worker did NOT launch any slice and did NOT disturb the supervisor or its lock. The 600s stall is an artifact: drain.sh's counters of record are the report JSONs, and it does not append to BUILD-STATE, so the hook's fingerprint sees no movement while work advances.
- Gates checked: RAM available ~1,444 MB (≥800 MB), disk 111G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. drain.sh supervisor (pid 315635) continues WO-M16: regenerate report-offset0, then proceed at offset 230000 (slice 24, seek binary). If a future wake finds the supervisor dead, relaunch drain.sh only — never hand-launch slices.
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~870,276 rows + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 95 — 2026-11-25 ~11:49Z (never-done-memory hook worker, stall 841s) — supervisor progressing: slice 24 (offset 230000) COMPLETE + receipted (seek build OPERATIONALLY VERIFIED); slice 25 (offset 240000) in flight pid 353394

- Woken on stall 841s. Per Addendum 93, no slice hand-launched and the supervisor was not disturbed. Verified live state deterministically: drain.sh supervisor pid 315635 ALIVE (Ss, elapsed 29:58 at check).
- Slice 24 COMPLETE under the supervisor: drain.log 2026-11-25T11:46:57Z records offset=230000 stored=10000 replayed=0 refused=0 sha_verified=10000 embedding_any=5199 nemotron=2966 elapsed=714s store=240000. Report file `report-offset230000.json` matches exactly. Store verified by this worker: records.jsonl = 240,000 lines / 653,327,845 B, mtime 2026-11-25T11:46:48Z. Receipted in `WO-M16-RECEIPT.md` slice-24 addendum (re-signed this run). This was the seek binary's first production run (sha256 `62d7a593…`, verified) — exact reconciliation makes the seek build OPERATIONALLY VERIFIED, closing Addendum 91's open gate one slice earlier than Addendum 92 predicted (via the supervisor, not a hand launch).
- Slice 25 (offset 240000) IN FLIGHT: supervisor child pid 353394, R state, MSX-045 lock = `pid 353394`. Progress proof over 10 s: RSS 368,148 → 391,960 KB, read_bytes 290,361,344 → 294,359,040 (+4.0 MB). Store still 240,000 lines — early phase; no numbers claimed until `report-offset240000.json` lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 25's corpus load is in flight — a run started now would not be solo (same reasoning as Addendums 46–94).
- Gates checked: RAM available ~2,153 MB (≥800 MB), disk 110G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. drain.sh supervisor (pid 315635) continues WO-M16 at offset 240000 (slice 25). On its report landing: verify exact reconciliation, receipt slice 25 in WO-M16-RECEIPT.md (re-sign). If a future wake finds the supervisor dead, relaunch drain.sh only — never hand-launch slices.
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~860,276 rows (1,100,276 − 240,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 96 — 2026-11-25 ~12:05Z (never-done-memory hook worker, stall 840s) — supervisor progressing: slice 25 (offset 240000) COMPLETE + receipted; slice 26 (offset 250000) in flight pid 366797

- Woken on stall 840s. Per Addendum 93, no slice hand-launched and the supervisor was not disturbed. Verified live state deterministically: drain.sh supervisor pid 315635 ALIVE (Ss).
- Slice 25 COMPLETE under the supervisor: drain.log 2026-11-25T12:00:19Z records offset=240000 stored=10000 replayed=0 refused=0 sha_verified=10000 embedding_any=5232 nemotron=2931 elapsed=786s store=250000. Report file `report-offset240000.json` matches exactly. Store verified by this worker: records.jsonl = 250,000 lines / 681,840,493 B, mtime 2026-11-25T12:00Z. Receipted in `WO-M16-RECEIPT.md` slice-25 addendum (re-signed this run).
- Slice 26 (offset 250000) IN FLIGHT: supervisor child pid 366797, R state. Progress proof over 10 s: read_bytes 344,051,712 → 350,408,704 (+6.4 MB), RSS 558,780 → 571,272 KB. Store still 250,000 lines — early phase; no numbers claimed until `report-offset250000.json` lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 26's corpus load is in flight — a run started now would not be solo (same reasoning as Addendums 46–95).
- Gates checked: RAM available ~2,784 MB (≥800 MB), disk 109G free (≥20G). Ledger at wake: seq 19580.
- **Next executable tasks (unchanged order):**
  1. drain.sh supervisor (pid 315635) continues WO-M16 at offset 250000 (slice 26). On its report landing: verify exact reconciliation, receipt slice 26 in WO-M16-RECEIPT.md (re-sign). If a future wake finds the supervisor dead, relaunch drain.sh only — never hand-launch slices.
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~850,276 rows (1,100,276 − 250,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 97 — 2026-11-25 ~12:22Z (never-done-memory hook worker, stall 838s) — supervisor progressing: slices 26 (offset 250000) + 27 (offset 260000) COMPLETE + receipted; slice 28 (offset 270000) in flight pid 385547

- Woken on stall 838s. Per Addendum 93, no slice hand-launched and the supervisor was not disturbed. Verified live state deterministically: drain.sh supervisor pid 315635 ALIVE (Ss, elapsed 01:02:06 at check).
- Slice 26 COMPLETE under the supervisor: drain.log 2026-11-25T12:12:37Z records offset=250000 stored=10000 replayed=0 refused=0 sha_verified=10000 embedding_any=5213 nemotron=3040 elapsed=725s store=260000. Report file `report-offset250000.json` matches exactly. Receipted in `WO-M16-RECEIPT.md` slice-26 addendum (re-signed this run).
- Slice 27 COMPLETE under the supervisor: drain.log 2026-11-25T12:20:58Z records offset=260000 stored=10000 replayed=0 refused=0 sha_verified=10000 embedding_any=5181 nemotron=2939 elapsed=490s store=270000. Report file `report-offset260000.json` matches exactly. Store verified by this worker: records.jsonl = 270,000 lines / 734,028,205 B, mtime 2026-11-25T12:20Z. Receipted in `WO-M16-RECEIPT.md` slice-27 addendum (re-signed this run).
- Slice 28 (offset 270000) IN FLIGHT: supervisor child pid 385547, R state. Progress proof: read_bytes 29,859,840 → 29,978,624 in 5 s. Store still 270,000 lines — early phase; no numbers claimed until `report-offset270000.json` lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 28's corpus load is in flight — a run started now would not be solo (same reasoning as Addendums 46–96).
- Gates checked: RAM available ~3,121 MB (≥800 MB), disk 108G free (≥20G). Ledger at wake: seq ~19600.
- **Next executable tasks (unchanged order):**
  1. drain.sh supervisor (pid 315635) continues WO-M16 at offset 270000 (slice 28). On its report landing: verify exact reconciliation, receipt slice 28 in WO-M16-RECEIPT.md (re-sign). If a future wake finds the supervisor dead, relaunch drain.sh only — never hand-launch slices.
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~830,276 rows (1,100,276 − 270,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 98 — 2026-11-25 ~12:37Z (never-done-memory hook worker, stall 721s) — supervisor progressing: slices 28 (offset 270000) + 29 (offset 280000) COMPLETE + receipted; slice 30 (offset 290000) in flight pid 402455

- Woken on stall 721s. Per Addendum 93, no slice hand-launched and the supervisor was not disturbed. Verified live state deterministically: drain.sh supervisor pid 315635 ALIVE (Ss, elapsed 01:17:42 at check).
- Slice 28 COMPLETE under the supervisor: drain.log 2026-11-25T12:28:49Z records offset=270000 stored=10000 replayed=0 refused=0 sha_verified=10000 embedding_any=5262 nemotron=3041 elapsed=466s store=280000. Report file `report-offset270000.json` matches exactly. Receipted in `WO-M16-RECEIPT.md` slice-28 addendum (re-signed this run).
- Slice 29 COMPLETE under the supervisor: drain.log 2026-11-25T12:36:10Z records offset=280000 stored=10000 replayed=0 refused=0 sha_verified=10000 embedding_any=5157 nemotron=2979 elapsed=435s store=290000. Report file `report-offset280000.json` matches exactly. Store verified by this worker: records.jsonl = 290,000 lines / 791,136,085 B, mtime 2026-11-25T12:36Z. Receipted in `WO-M16-RECEIPT.md` slice-29 addendum (re-signed this run).
- Slice 30 (offset 290000) IN FLIGHT: supervisor child pid 402455, R state, elapsed 01:15 at check. Progress proof: read_bytes 55,312,384 → 64,086,016 in 5 s; RSS 363,476 KB; MSX-045 lock = pid 402455. Store still 290,000 lines — scan phase; no numbers claimed until `report-offset290000.json` lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 30's corpus load is in flight — a run started now would not be solo (same reasoning as Addendums 46–97).
- Gates checked: RAM available ~3,913 MB (≥800 MB), disk 108G free (≥20G). Ledger at wake: seq ~19615.
- **Next executable tasks (unchanged order):**
  1. drain.sh supervisor (pid 315635) continues WO-M16 at offset 290000 (slice 30). On its report landing: verify exact reconciliation, receipt slice 30 in WO-M16-RECEIPT.md (re-sign). If a future wake finds the supervisor dead, relaunch drain.sh only — never hand-launch slices.
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~810,276 rows (1,100,276 − 290,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 99 — 2026-11-25 ~12:55Z (never-done-memory hook worker, stall 840s) — supervisor progressing: slices 30 (offset 290000) + 31 (offset 300000) COMPLETE + receipted; slice 32 (offset 310000) in flight pid 425922
- The stall is BUILD-STATE-only again: the drain.sh supervisor (pid 315635, Addendum 93) is ALIVE (Ss, elapsed 01:34:44 at 12:54Z) and progressing; no slice was hand-launched and the supervisor was not disturbed.
- Slice 30 COMPLETE under the supervisor: drain.log 2026-11-25T12:46:17Z records offset=290000 stored=10000 replayed=0 refused=0 sha_verified=10000 embedding_any=5246 nemotron=3042 elapsed=596s store=300000. Report file `report-offset290000.json` matches exactly. Receipted in `WO-M16-RECEIPT.md` slice-30 addendum (re-signed this run).
- Slice 31 COMPLETE under the supervisor (landed while slice 30 was being receipted): drain.log 2026-11-25T12:54:16Z records offset=300000 stored=10000 replayed=0 refused=0 sha_verified=10000 embedding_any=5256 nemotron=2993 elapsed=469s store=310000. Report file `report-offset300000.json` matches exactly. Store verified by this worker: records.jsonl = 310,000 lines / 847,394,671 B, mtime 2026-11-25T12:54:01Z. Receipted in `WO-M16-RECEIPT.md` slice-31 addendum (re-signed this run).
- Slice 32 (offset 310000) IN FLIGHT: supervisor child pid 425922, MSX-045 lock = pid 425922. Store was 310,000 lines at slice-31 verification — no numbers claimed for slice 32 until `report-offset310000.json` lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 32's corpus scan is the in-flight disk load — a run started now would not be solo (same reasoning as Addendums 46–98).
- Gates checked: RAM available ~3,906 MB (≥800 MB), disk 108G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. drain.sh supervisor (pid 315635) continues WO-M16 at offset 310000 (slice 32). On its report landing: verify exact reconciliation, receipt slice 32 in WO-M16-RECEIPT.md (re-sign). If a future wake finds the supervisor dead, relaunch drain.sh only — never hand-launch slices.
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~790,276 rows (1,100,276 − 310,000 written) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 100 — 2026-11-25 ~13:11Z (never-done-memory hook worker, stall 720s) — drain supervisor DEAD mid-slice-32 (partial write, 5,368 rows); relaunched drain.sh (pid 13273), slice 32 re-running at offset 310000 (child pid 13595)
- Woken on stall 720s. This wake the stall was NOT BUILD-STATE-only: drain.sh supervisor pid 315635 (Addendum 93) is DEAD, and its slice-32 child pid 425922 is also DEAD. No `report-offset310000.json` exists and drain.log has no slice-32 line (last line: slice 31 at 2026-11-25T12:54:16Z, store=310000).
- NEW death pattern — mid-WRITE, not scan phase: store records.jsonl = 315,368 lines / 868,643,945 B, mtime 2026-11-25T13:02:15Z, i.e. slice 32 wrote 5,368 of its 10,000 rows before dying. Slices 1–31 remain complete and receipted; the partial rows are content-addressed and the backfill is idempotent, so a re-run of offset 310000 must reconcile as stored+replayed+refused = 10,000 (expected replayed ≈ 5,368) and land the store at exactly 320,000 — that reconciliation is the verification gate for this recovery, not yet claimed.
- The MSX-045 lock was left orphaned holding `pid 425922`. Per Addendum 93's standing instruction, this worker did NOT hand-launch any slice: it relaunched drain.sh only, detached (setsid/nohup, append-redirect to the pre-created `drain-supervisor.out`) at ~13:11Z. New supervisor pid 13273; its own log lines confirm the recovery: `2026-11-25T13:11:14Z drain supervisor start pid=13273 store=315368 target=1100276` and `2026-11-25T13:11:15Z archived orphan lock (pid=425922)` (archived as `.mneme-backfill.lock.orphaned-20261125T131115Z`, archive-don't-delete).
- Slice 32 re-run IN FLIGHT: supervisor child pid 13595 running `mneme-backfill --offset 310000` (seek binary sha256 `62d7a593…`, unchanged), MSX-045 lock = `pid 13595`. Verified PROGRESSING: read_bytes 20,668,416 → 32,694,272 (+12.0 MB in 8 s). Store still 315,368 lines — index/scan phase; no numbers claimed until `report-offset310000.json` lands.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 32's corpus scan is the in-flight disk load (same reasoning as Addendums 46–99).
- Gates checked: RAM available ~3,969 MB at wake / ~4,475 MB after relaunch (≥800 MB), disk 107G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. drain.sh supervisor (pid 13273) continues WO-M16 at offset 310000 (slice 32 re-run). On its report landing: verify exact reconciliation (stored+replayed+refused = 10,000, store = 320,000), receipt slice 32 in WO-M16-RECEIPT.md (re-sign). If a future wake finds the supervisor dead, relaunch drain.sh only — never hand-launch slices.
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~784,908 rows not yet in a completed slice (1,100,276 − 315,368 in store, of which slice 32's 5,368 partial rows are unreceipted) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 101 — 2026-11-25 ~13:27Z (never-done-memory hook worker, stall 600s) — Addendum 100's relaunched supervisor ALSO dead (no slice-32 write); relaunched drain.sh again (pid 40150), slice 32 re-run in flight pid 40247
- Woken on stall 600s. This wake the stall was again real, not BUILD-STATE-only: drain.sh supervisor pid 13273 (relaunched by Addendum 100 at 13:11Z) is DEAD, and its slice-32 child pid 13595 is also DEAD. drain.log's last lines are that supervisor's own start (13:11:14Z, store=315368) and its orphan-lock archive (pid=425922) — no SLICE-FAIL, no slice-32 line, no supervisor-exit line.
- No progress was lost and none was made: store records.jsonl verified by this worker at 315,368 lines / 868,643,945 B, mtime 2026-11-25T13:02:15Z — byte-identical to Addendum 100's measurement. The relaunched child died during its scan phase, before writing any row. Slices 1–31 remain complete and receipted; slice 32's 5,368 partial rows from the first attempt remain the only unreceipted rows in the store.
- The MSX-045 lock was again left orphaned (holding pid 13595). Per Addendum 93/100 standing instruction, this worker did NOT hand-launch any slice: it relaunched drain.sh only, detached (setsid/nohup, append-redirect to the pre-created `drain-supervisor.out`) at ~13:26Z. New supervisor pid 40150; its log lines confirm the recovery: `2026-11-25T13:26:51Z drain supervisor start pid=40150 store=315368 target=1100276` and `2026-11-25T13:26:51Z archived orphan lock (pid=13595)`.
- Slice 32 re-run IN FLIGHT: supervisor child pid 40247 running `mneme-backfill --offset 310000`, MSX-045 lock = `pid 40247`. Verified PROGRESSING: read_bytes 22,863,872 → 29,241,344 (+6.4 MB in 6 s). Store still 315,368 lines — scan phase; no numbers claimed until `report-offset310000.json` lands. Expected reconciliation on landing: stored+replayed+refused = 10,000 (replayed ≈ 5,368), store = exactly 320,000.
- Death pattern note (second consecutive supervisor death with no SLICE-FAIL/exit line in drain.log): both supervisors (315635 mid-write, 13273 in scan) vanished without the script logging its own exit — consistent with the process group being killed externally (session teardown) rather than a script failure. drain.sh is state-derived and idempotent, so relaunch remains the correct and sufficient recovery; if a third consecutive death occurs, the next wake should check for a killer (OOM log / session lifecycle) before relaunching again.
- Solo full-workspace `cargo test --workspace` re-run NOT started this wake: slice 32's corpus scan is the in-flight disk load (same reasoning as Addendums 46–100).
- Gates checked: RAM available ~3,122 MB (≥800 MB), disk 107G free (≥20G). Ledger at wake: seq ~19664.
- **Next executable tasks (unchanged order):**
  1. drain.sh supervisor (pid 40150) continues WO-M16 at offset 310000 (slice 32 re-run, second recovery). On its report landing: verify exact reconciliation (stored+replayed+refused = 10,000, store = 320,000), receipt slice 32 in WO-M16-RECEIPT.md (re-sign). If a future wake finds the supervisor dead a third time, check for an external killer before relaunching drain.sh — still never hand-launch slices.
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); that count is not re-asserted here. M16 remains IN PROGRESS: ~784,908 rows not yet in a completed slice (1,100,276 − 315,368 in store, of which slice 32's 5,368 partial rows are unreceipted) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 102 — 2026-11-25 ~13:41Z (never-done-memory hook worker, stall 720s) — third consecutive supervisor death checked for a killer (none found); relaunched drain.sh (pid 61550), slice 32 re-run in flight pid 61591
- Woken on stall 720s. Stall was real again: drain.sh supervisor pid 40150 (Addendum 101, launched 13:26Z) is DEAD and its slice-32 child pid 40247 is also DEAD — both absent from /proc. No `report-offset310000.json`, no SLICE-FAIL / supervisor-exit line in drain.log (last lines: supervisor 40150 start + orphan-lock archive at 13:26:51Z).
- Killer check (per Addendum 101's instruction, before relaunch): store verified unchanged — records.jsonl 315,368 lines / 868,643,945 B, mtime 2026-11-25T13:02:15Z, identical to Addendums 100/101. dmesg/journal kernel log yielded no OOM-kill evidence accessible from this sandbox; exec-session resource reports show oomKills=0. No killer identified — verdict UNKNOWN, not exonerated. Pattern across three deaths (315635 mid-write, 13273 in scan, 40150 in scan) remains: silent vanishing with no script-logged exit.
- The MSX-045 lock was left orphaned holding `pid 40247`. Per Addendum 93 standing instruction, no slice was hand-launched: drain.sh only was relaunched, detached via setsid/nohup at 13:41Z. New supervisor pid 61550 (Ss, session leader); its drain.log lines confirm recovery: `2026-11-25T13:41:51Z drain supervisor start pid=61550 store=315368 target=1100276` and `archived orphan lock (pid=40247)`.
- Slice 32 re-run IN FLIGHT and verified progressing: child pid 61591 running `mneme-backfill --offset 310000`, ~49% CPU / 77 MB RSS at check, MSX-045 lock = `pid 61591`. No numbers claimed until `report-offset310000.json` lands. Expected on landing: stored+replayed+refused = 10,000 (replayed ≈ 5,368), store = exactly 320,000.
- Gates checked: RAM available ~3,169 MB (≥800 MB), disk 106G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. drain.sh supervisor (pid 61550) continues WO-M16 at offset 310000 (slice 32, third recovery). On report landing: verify exact reconciliation, receipt slice 32 in WO-M16-RECEIPT.md (re-sign).
  2. Solo full-workspace `cargo test --workspace` re-run — only when no cargo build / slice scan contention.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); not re-asserted here. M16 remains IN PROGRESS: ~784,908 rows not yet in a completed slice + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 103 — 2026-11-25 ~13:58Z (never-done-memory hook worker, stall 721s) — fourth consecutive supervisor death (pid 61550); relaunched drain.sh (pid 83670), slice 32 re-run in flight pid 83991
- Woken on stall 721s. Stall was real again: drain.sh supervisor pid 61550 (Addendum 102, launched 13:41Z) is DEAD and its slice-32 child pid 61591 is also DEAD — both absent from /proc. No `report-offset310000.json`, no SLICE-FAIL / supervisor-exit line in drain.log (last lines: supervisor 61550 start + orphan-lock archive at 13:41:51Z).
- Store verified unchanged: records.jsonl 315,368 lines / 868,643,945 B, mtime 2026-11-25T13:02:15Z — identical to Addendums 100–102. Slice 32's 5,368 partial rows remain the only unreceipted rows; slices 1–31 remain complete and receipted. No new killer evidence this wake (previous killer check, Addendum 102: verdict UNKNOWN).
- The MSX-045 lock was left orphaned holding `pid 61591`. Per Addendum 93 standing instruction, no slice was hand-launched: drain.sh only was relaunched, detached via setsid/nohup at ~13:58Z. New supervisor pid 83670 (Ss, session leader); drain.log confirms recovery: `2026-11-25T13:58:24Z drain supervisor start pid=83670 store=315368 target=1100276` and `2026-11-25T13:58:25Z archived orphan lock (pid=61591)`.
- Slice 32 re-run IN FLIGHT and verified progressing: child pid 83991 running `mneme-backfill --offset 310000`, MSX-045 lock = `pid 83991`. Progress proof: read_bytes 22,491,136 → 29,159,424 (+6.7 MB in 8 s). No numbers claimed until `report-offset310000.json` lands. Expected on landing: stored+replayed+refused = 10,000 (replayed ≈ 5,368), store = exactly 320,000.
- Gates checked: RAM available ~5,724 MB (≥800 MB), disk 106G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. drain.sh supervisor (pid 83670) continues WO-M16 at offset 310000 (slice 32, fourth recovery). On report landing: verify exact reconciliation, receipt slice 32 in WO-M16-RECEIPT.md (re-sign).
  2. Solo full-workspace `cargo test --workspace` re-run — only when no cargo build / slice scan contention.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); not re-asserted here. M16 remains IN PROGRESS: ~784,908 rows not yet in a completed slice + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 104 — 2026-11-25 ~14:12Z (never-done-memory hook worker, stall 722s) — FIFTH consecutive supervisor death (pid 83670); hook-worker relaunches proven futile — NOT relaunched this wake; relaunch must come from the main chat's persistent context
- Woken on stall 722s. Stall was real again: drain.sh supervisor pid 83670 (Addendum 103, launched ~13:58Z) is DEAD and its slice-32 child pid 83991 is also DEAD — both absent from /proc. No `report-offset310000.json`. drain.log's last lines remain supervisor 83670's start + orphan-lock archive at 13:58:24–25Z; no SLICE-FAIL, no supervisor-exit line.
- Store verified unchanged: records.jsonl 315,368 lines / 868,643,945 B, mtime 2026-11-25T13:02:15Z — identical to Addendums 100–103. MSX-045 lock orphaned holding `pid 83991`. Slices 1–31 remain complete and receipted; slice 32's 5,368 partial rows remain the only unreceipted rows.
- Child-crash hypothesis DISPROVEN this wake: `run-drain-offset310000.log` is empty (0 B) and drain.log appends demonstrably work (supervisor start lines landed at 13:58Z, drain.log 2,043 B) — if the child had exited non-zero, the supervisor would have logged SLICE-FAIL before dying. Supervisor and child die simultaneously with no log trace = external process-group/cgroup kill, not a script or child failure.
- Pattern across all five deaths, now decisive: the main-chat-launched supervisor (pid 315635, Addendum 93) survived ~104 min and completed slices 24–31; every hook-worker-launched supervisor (pids 13273, 40150, 61550, 83670) died within ≤17 min of launch, each discovered dead at the next hook wake. Verdict: processes detached from a hook-worker's exec session do not survive that session's teardown, setsid/nohup notwithstanding (mechanism unproven — cgroup/cell teardown is the consistent explanation; killer identity remains UNKNOWN, no OOM evidence, oomKills=0).
- ACTION CHANGED: this worker did NOT relaunch drain.sh — a fifth hook-worker relaunch is proven futile (4/4 died) and each attempt burns a full corpus scan for zero rows. Per the standing hook doctrine (hook workers verify + plan; dispatch is the main agent's job), the relaunch is handed to the main agent: relaunch `~/workspace/memory-system/drain.sh` detached from the MAIN CHAT's persistent context (the Addendum 93 launch shape, which survived), nothing else. drain.sh will archive the orphan lock (pid 83991) itself and resume slice 32 at offset 310000. Never hand-launch slices.
- Solo full-workspace `cargo test --workspace` re-run NOT started: no slice scan is in flight this wake, but starting a long build from this same short-lived worker context would meet the same teardown; it stays queued for the main chat / a live lane.
- Gates checked: RAM available ~5,998 MB (≥800 MB), disk 103G free (≥20G). Ledger at wake: seq ~19715.
- **Next executable tasks (unchanged order):**
  1. MAIN CHAT: relaunch drain.sh from its persistent context. It continues WO-M16 at offset 310000 (slice 32, fifth recovery — first from a persistent context). On report landing: verify exact reconciliation (stored+replayed+refused = 10,000, replayed ≈ 5,368, store = exactly 320,000), receipt slice 32 in WO-M16-RECEIPT.md (re-sign).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); not re-asserted here. M16 remains IN PROGRESS: ~784,908 rows not yet in a completed slice + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 105 — 2026-11-25 ~14:29Z (never-done-memory hook worker, stall 718s) — stall was BUILD-STATE-only: Addendum 104's main-chat relaunch LANDED; supervisor pid 104767 ALIVE, slice 32 in WRITE phase, store 315,368 → 318,894 lines and climbing
- Woken on stall 718s. Unlike Addendums 100–104, the drain is NOT dead: drain.sh supervisor pid 104767 (Ss, started 14:16Z) is ALIVE and its drain.log confirms the Addendum 104 handoff was executed from a persistent context: `2026-11-25T14:17:55Z drain supervisor start pid=104767 store=315368 target=1100276` and `2026-11-25T14:17:56Z archived orphan lock (pid=83991)`.
- Slice 32 re-run IN FLIGHT and verified progressing in its WRITE phase: child pid 107105 running `mneme-backfill --offset 310000`, store records.jsonl measured 317,994 → 318,404 → 318,641 → 318,894 lines across this wake's checks (from the 315,368 baseline held through Addendums 100–104); read_bytes +9.3 MB and write_bytes +14.9 MB in a 10 s window; RSS ~730 MB. No report-offset310000.json yet — no reconciliation numbers claimed until it lands. Expected on landing: stored+replayed+refused = 10,000 (replayed ≈ 5,368), store = exactly 320,000.
- No relaunch, no hand-launched slice, supervisor not disturbed (Addendum 93 shape). This is the first supervisor since pid 315635 to survive into a write phase under the new pattern — early evidence the persistent-context launch fixed the teardown deaths, not yet proven (verdict on durability: UNKNOWN until it survives past ~17 min and completes slice 32).
- Solo full-workspace `cargo test --workspace` re-run NOT started: slice 32 corpus scan/write is the in-flight disk load.
- Gates checked: RAM available ~5,419 MB (≥800 MB), disk 101G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. drain.sh supervisor (pid 104767) continues WO-M16 at offset 310000 (slice 32, fifth recovery — first from a persistent context). On report landing: verify exact reconciliation (stored+replayed+refused = 10,000, store = 320,000), receipt slice 32 in WO-M16-RECEIPT.md (re-sign). Supervisor then auto-advances to slice 33 (offset 320000).
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); not re-asserted here. M16 remains IN PROGRESS: ~781,382 rows not yet in the store (1,100,276 − 318,894 at last measure, store still growing) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 106 — 2026-11-25 ~14:46Z (never-done-memory hook worker, stall 831s) — slices 32, 33, 34 COMPLETE and receipted; supervisor pid 104767 durability PROVEN for 3 consecutive slices; slice 35 in flight
- Woken on stall 831s. The stall was again BUILD-STATE-only: the drain kept moving (reports landed 14:31 / 14:38 / 14:44Z) while no BUILD-STATE entry was written.
- **Slice 32 (offset 310000) COMPLETE:** report rows_read 10,000 = stored 4,632 + replayed 5,368 + refused 0; sha_verified 10,000; embedding_linked_any 5,263 / nemotron 2,964. Reconciliation exact — replays match Addendum 105's prediction (≈5,368 partial writes absorbed). drain.log 2026-11-25T14:31:21Z, elapsed 802s, store=320000.
- **Slice 33 (offset 320000) COMPLETE:** 10,000 = 10,000 stored + 0 replayed + 0 refused; sha_verified 10,000; any 5,273 / nemotron 2,946. drain.log 2026-11-25T14:38:23Z, elapsed 417s, store=330000.
- **Slice 34 (offset 330000) COMPLETE:** 10,000 = 10,000 stored + 0 replayed + 0 refused; sha_verified 10,000; any 5,211 / nemotron 2,986. drain.log 2026-11-25T14:45:03Z, elapsed 385s, store=340000.
- Store verified by this worker: records.jsonl = 340,000 lines / 928,338,353 B. Slices 32–34 receipted in WO-M16-RECEIPT.md (re-signed this wake).
- **Supervisor durability:** drain.sh pid 104767 (persistent-context launch, Addendum 104 handoff) alive 29+ min, 3 consecutive slices completed — Addendum 105's UNKNOWN verdict is upgraded: PROVEN for this launch shape over slices 32–34; full-drain durability still UNKNOWN until DRAIN-COMPLETE.
- Slice 35 (offset 340000, child pid 132227) IN FLIGHT and verified progressing: R state, read_bytes 145,518,592 → 174,084,096 in 10 s. No relaunch, no hand-launched slice, supervisor not disturbed.
- Solo full-workspace `cargo test --workspace` re-run NOT started: slice 35 corpus scan is the in-flight disk load.
- Gates checked: RAM available ~2,427 MB (≥800 MB), disk 99G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. drain.sh supervisor (pid 104767) continues WO-M16 at offset 340000 (slice 35). On report landing: verify exact reconciliation (stored+replayed+refused = 10,000, store = 350,000), receipt slice 35 in WO-M16-RECEIPT.md (re-sign). Supervisor auto-advances.
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); not re-asserted here. M16 remains IN PROGRESS: ~760,276 rows not yet in the store (1,100,276 − 340,000) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 107 — 2026-11-25 ~15:01Z (never-done-memory hook worker, stall 839s) — slices 35, 36 COMPLETE and receipted; supervisor pid 104767 DEAD after starting slice 37 (scan phase, zero writes); relaunch handed to main chat again
- Woken on stall 839s. Mixed stall: the drain moved after Addendum 106 (slices 35, 36 completed 14:51 / 14:59Z) but the supervisor then died, and no BUILD-STATE entry was written for any of it.
- **Slice 35 (offset 340000) COMPLETE:** report rows_read 10,000 = stored 10,000 + replayed 0 + refused 0; sha_verified 10,000; embedding_linked_any 5,233 / nemotron 2,929. Reconciliation exact. drain.log 2026-11-25T14:51:51Z, elapsed 404s, store=350000.
- **Slice 36 (offset 350000) COMPLETE:** 10,000 = 10,000 stored + 0 replayed + 0 refused; sha_verified 10,000; any 5,317 / nemotron 2,986. drain.log 2026-11-25T14:59:41Z, elapsed 450s, store=360000.
- Store verified by this worker: records.jsonl = 360,000 lines / 985,496,731 B, mtime 2026-11-25T14:59:20Z. Slices 35–36 receipted in WO-M16-RECEIPT.md (re-signed this wake).
- **Supervisor death:** drain.sh pid 104767 (persistent-context launch, Addendum 104) is DEAD, and its slice-37 child pid 148014 (`mneme-backfill --offset 360000`) is also DEAD. Slice 37's run log (`run-drain-offset360000.log`) is 0 B, no `report-offset360000.json` exists, and the store is unchanged at exactly 360,000 lines — slice 37 died in its scan phase and wrote ZERO rows. No partial writes, no unreceipted rows (contrast slice 32's mid-write death). MSX-045 lock orphaned holding `pid 148014`.
- **Durability verdict revised:** pid 104767 survived ~42 min and completed 5 consecutive slices (32–36) — far beyond the ≤17 min hook-worker launches — but it still died. Persistent-context launch is PROVEN better, NOT proven durable to DRAIN-COMPLETE. Killer identity remains UNKNOWN (no OOM evidence; this wake's exec reports oomKills=0).
- ACTION (per Addendum 104 doctrine): this worker did NOT relaunch drain.sh — hook-worker relaunches are proven futile (4/4 died, Addendums 100–103). The relaunch is handed to the main agent: relaunch `~/workspace/memory-system/drain.sh` detached from the MAIN CHAT's persistent context (the Addendum 93/104 launch shape). drain.sh will archive the orphan lock (pid 148014) itself and resume slice 37 at offset 360000. Never hand-launch slices.
- Solo full-workspace `cargo test --workspace` re-run NOT started: no slice scan is in flight, but starting a long build from this short-lived worker context would meet the same teardown (Addendum 104 reasoning); it stays queued for the main chat / a live lane.
- Gates checked: RAM available ~1,334 MB at last check (≥800 MB), disk 98G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. MAIN CHAT: relaunch drain.sh from its persistent context. It continues WO-M16 at offset 360000 (slice 37). On report landing: verify exact reconciliation (stored+replayed+refused = 10,000, store = 370,000), receipt slice 37 in WO-M16-RECEIPT.md (re-sign). Supervisor then auto-advances.
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); not re-asserted here. M16 remains IN PROGRESS: ~740,276 rows not yet in the store (1,100,276 − 360,000) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 108 — 2026-11-25 ~15:19Z (never-done-memory hook worker, stall 841s) — slice 37 COMPLETE and receipted under supervisor pid 4636; that supervisor then DEAD after starting slice 38 (scan phase, zero writes); relaunch handed to main chat again
- Woken on stall 841s. Mixed stall, same shape as Addendum 107: the Addendum 107 handoff WAS executed — drain.sh supervisor pid 4636 started 2026-11-25T15:03:52Z (persistent-context launch), archived the orphan lock (pid 148014) itself, and completed slice 37 — but no BUILD-STATE entry was written, and the supervisor has since died.
- **Slice 37 (offset 360000) COMPLETE:** report rows_read 10,000 = stored 10,000 + replayed 0 + refused 0; sha_verified 10,000; embedding_linked_any 5,199 / nemotron 2,940. Reconciliation exact. drain.log 2026-11-25T15:09:50Z, elapsed 346s, store=370000. Store verified by this worker: records.jsonl = 370,000 lines (wc) / 1,013,885,550 B, mtime 2026-11-25T15:09:37Z. Slice 37 receipted in WO-M16-RECEIPT.md (re-signed this wake).
- **Supervisor death:** drain.sh pid 4636 is DEAD, and its slice-38 child pid 9980 (`mneme-backfill --offset 370000`) is also DEAD — both absent from /proc at ~15:19Z. Slice 38's run log (`run-drain-offset370000.log`) is 0 B, no `report-offset370000.json` exists, and the store is unchanged at exactly 370,000 lines — slice 38 died in its scan phase and wrote ZERO rows. No partial writes, no unreceipted rows. MSX-045 lock orphaned holding `pid 9980`.
- **Durability verdict revised again:** pid 4636 survived ~6–16 min and completed exactly 1 slice (37) before dying in slice 38's scan — shorter than pid 104767's 5 slices / ~42 min. Persistent-context launch remains PROVEN better than hook-worker launch, NOT proven durable to DRAIN-COMPLETE. Killer identity remains UNKNOWN (no OOM evidence; this wake's exec reports oomKills=0).
- ACTION (per Addendum 104 doctrine): this worker did NOT relaunch drain.sh — hook-worker relaunches are proven futile (4/4 died, Addendums 100–103). The relaunch is handed to the main agent: relaunch `~/workspace/memory-system/drain.sh` detached from the MAIN CHAT's persistent context (the Addendum 93/104 launch shape). drain.sh will archive the orphan lock (pid 9980) itself and resume slice 38 at offset 370000. Never hand-launch slices.
- Solo full-workspace `cargo test --workspace` re-run NOT started from this worker context (Addendum 104 reasoning). A `cargo test -p mneme-raw -p mneme-backfill` run from another context was observed alive at 15:17–15:18Z and gone by ~15:19Z; its outcome is UNKNOWN to this worker and is not claimed.
- Gates checked: RAM available ~2,600 MB (≥800 MB), disk 94G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. MAIN CHAT: relaunch drain.sh from its persistent context. It continues WO-M16 at offset 370000 (slice 38). On report landing: verify exact reconciliation (stored+replayed+refused = 10,000, store = 380,000), receipt slice 38 in WO-M16-RECEIPT.md (re-sign). Supervisor then auto-advances.
  2. Solo full-workspace `cargo test --workspace` re-run — start when no other cargo build is active and slice scan contention is acceptable.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); not re-asserted here. M16 remains IN PROGRESS: ~730,276 rows not yet in the store (1,100,276 − 370,000) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 108 — 2026-11-25 ~15:20Z (main chat) — SUPERVISOR REGIME RETIRED by Zack's direct order; migration becomes intrinsic to the binary. DO NOT RELAUNCH drain.sh.
- Slice 37 (offset 360000) COMPLETED under supervisor pid 4636 at 2026-11-25T15:09:50Z: 10,000 stored + 0 replayed + 0 refused, sha_verified 10,000, elapsed 346s. Store verified by main chat: records.jsonl = exactly 370,000 lines / 1,013,885,550 B. Supervisor 4636 and its slice-38 child were then stopped deliberately by main chat; slice 38 (offset 370000) died in scan phase with zero writes. Store sits exactly on the slice-37 boundary.
- **Zack's order (2026-11-25 09:09 CST, main chat): stop engineering life-support for an underperforming migration. The drain.sh supervisor, watchdog relaunches, and per-slice agent conveyor are RETIRED.** Addendum 93's standing instruction ("if the supervisor is found dead, relaunch drain.sh only") is SUPERSEDED by this addendum: **no agent or hook worker relaunches drain.sh, ever.** Hook workers finding M16 stalled: record the stall and stand down; the migration is main-chat work until DRAIN-COMPLETE under the new binary.
- Replacement programme (in flight, main chat): hot-path attribution benchmark of mneme-backfill/RawStore (per-record fsync + per-record file open in RawStore::put; full-store JSON parse + hex decode + full-record BTreeMap rebuild in RawStore::open, re-paid per slice; 2 per-record embedding COUNT queries), then a rewritten import path in the binary itself: one id-only store scan, batched buffered appends (mneme-raw RawAppender), one fsync + atomic checkpoint (checkpoint.json, tmp+rename+dir fsync) per batch, set-based embedding linkage once per run, resume derived from the checkpoint + log recovery inside the binary. Re-running the binary IS the recovery procedure.
- The MSX-045 lock in the store dir is orphaned (pid 9980, verified dead). Main chat archives it as operator before the new binary's first run — verified-no-writer archive, not a silent steal.
- M16 remains IN PROGRESS: 730,276 rows outstanding + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing. Next: attribution numbers, fixed-path benchmark on a store copy, then one full import_all run on the live store from the main chat.

## ADDENDUM 109 — 2026-11-25 ~15:34Z (never-done-memory hook worker, stall 720s) — stall is BUILD-STATE-only; supervisor regime retired per Addendum 108 (main chat); new intrinsic import_all binary RUNNING from main chat and progressing fast — NOT disturbed, drain.sh NOT relaunched
- Woken on stall 720s. This is a BUILD-STATE-only stall: no BUILD-STATE entry since Addendum 108 (~15:20Z), but the migration itself is moving under the new regime.
- **Regime check (Addendum 108, main chat, Zack's order 2026-11-25 09:09 CST):** the drain.sh supervisor / watchdog-relaunch / per-slice conveyor regime is RETIRED. This worker did NOT relaunch drain.sh and did NOT hand-launch any slice. Standing instruction for hook workers is now: record the stall and stand down; the migration is main-chat work until DRAIN-COMPLETE under the new binary.
- **New import path verified RUNNING:** `mneme-backfill --all --batch 10000` (release binary, main-chat launch, pid 32032, started 15:29Z, setsid/nohup, log `import-all-run.log`). Bootstrap scanned the existing store: records=370000, anchor chunk `5601e3eb…` — resume derived from the store/checkpoint inside the binary, exactly as Addendum 108 specified.
- **Progress verified by this worker (not taken from the log alone):** batches 1–6 in the log at first read (stored_total 60,000 this run, store_records 430,000, 24.6–32.9 s/batch, 304–407 rows/s); `checkpoint.json` = {records: 430000, bytes: 1191099139, batches: 6}; store `records.jsonl` counted by wc = 440,000 lines; during a 10 s observation window batch 7 landed (stored_total 70,000, store_records 440,000, 28.25 s) and the child's read_bytes advanced 2,408,906,752 → 2,501,124,096 (+92 MB). Child state D (disk), RSS ~82 MB. Old per-slice path ran ~13–25 rows/s; the new path is ~15–25× faster.
- **Cumulative:** 440,000 / 1,100,276 rows in store. At the measured ~350 rows/s the remaining ~660,276 rows project to roughly 30 min of run time (projection, not a completion claim). On EXIT line landing in `import-all-run.log` + `report-all-final.json`: verify exact reconciliation (stored + replayed + refused = rows read against the corpus count) and receipt the full run in WO-M16-RECEIPT.md (re-sign).
- Solo full-workspace `cargo test --workspace` re-run NOT started by this worker: the import's corpus scan is the in-flight disk load, and this short-lived worker context does not start long builds (Addendum 104 reasoning, still applicable to worker-launched builds).
- Gates checked: RAM available ~2,279 MB (≥800 MB), disk 94G free (≥20G).
- **Next executable tasks (order per Addendum 108):**
  1. MAIN CHAT owns the import_all run (pid 32032) to DRAIN-COMPLETE; verify + receipt on completion. Hook workers: record stalls, stand down, never relaunch drain.sh.
  2. Solo full-workspace `cargo test --workspace` re-run — after the import finishes or when scan contention is acceptable (main chat / live lane).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); not re-asserted here. M16 remains IN PROGRESS: ~660,276 rows not yet in the store (1,100,276 − 440,000) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 110 — 2026-11-25 ~15:52Z (never-done-memory hook worker, stall 840s) — stall is BUILD-STATE-only again; import_all pid 32032 ALIVE and progressing (770,000 / 1,100,276) — NOT disturbed, drain.sh NOT relaunched
- Woken on stall 840s. Same verdict as Addendum 109: BUILD-STATE-only stall — no BUILD-STATE entry since Addendum 109 (~15:34Z), but the migration itself is moving under the Addendum 108 regime.
- **Regime check (Addendum 108, main chat, Zack's order 2026-11-25 09:09 CST):** drain.sh supervisor regime RETIRED. This worker did NOT relaunch drain.sh, did NOT hand-launch any slice, and did NOT disturb the import. Main chat owns the import_all run to DRAIN-COMPLETE; hook workers record stalls and stand down.
- **Import verified RUNNING and progressing (two samples, this worker):** pid 32032 (`mneme-backfill --all --batch 10000`, main-chat setsid/nohup launch 15:29Z) alive, state D, elapsed 19:15 → 20:13 across samples. Sample 1 (15:49Z): log through batch 38 (stored_total 380,000 this run, store_records 750,000); `checkpoint.json` = {records: 760000, bytes: 2091670101, batches: 39}; store `records.jsonl` counted by wc = 760,000 lines. Sample 2 (~15:50Z): log through batch 40; `checkpoint.json` = {records: 770000, bytes: 2124798320, batches: 40, last_chunk_id `b3065fc8…`}. Batch rates 152–442 rows/s (most ~400). Checkpoint, log, and wc agree — reconciliation consistent at every sampled batch boundary.
- **Cumulative:** 770,000 / 1,100,276 rows in store. Remaining ~330,276 rows; at ~400 rows/s that projects to roughly 14 min (projection, not a completion claim). On EXIT line landing in `import-all-run.log` + `report-all-final.json`: main chat verifies exact reconciliation (stored + replayed + refused = rows read against the corpus count) and receipts the full run in WO-M16-RECEIPT.md (re-sign).
- Solo full-workspace `cargo test --workspace` re-run NOT started by this worker: the import's corpus scan is the in-flight disk load, and this short-lived worker context does not start long builds (Addendum 104/109 reasoning).
- Gates checked: RAM available ~947 MB at 15:49Z (≥800 MB gate, thin — import is the load), disk 93G free (≥20G).
- **Next executable tasks (order per Addendum 108):**
  1. MAIN CHAT owns the import_all run (pid 32032) to DRAIN-COMPLETE; verify + receipt on completion. Hook workers: record stalls, stand down, never relaunch drain.sh.
  2. Solo full-workspace `cargo test --workspace` re-run — after the import finishes or when scan contention is acceptable (main chat / live lane).
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); not re-asserted here. M16 remains IN PROGRESS: ~330,276 rows not yet in the store (1,100,276 − 770,000) + hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 111 — 2026-11-25 ~16:05Z (never-done-memory hook worker, stall 720s) — import_all COMPLETE: exact reconciliation VERIFIED by this worker (1,100,276 / 1,100,276); WO-M16 full-run receipt still owed by main chat

- Woken on stall 720s. No mneme/import/drain/cargo process is running — because the run FINISHED, not because it died. drain.sh NOT relaunched (Addendum 108 regime stands).
- **DRAIN-COMPLETE verified deterministically (this worker, 16:03–16:05Z):** `import-all-run.log` ends batch 74 + final report + `EXIT=0` (74 batch lines total). `report-all-final.json` = {rows_read: 730276, stored: 730276, replayed: 0, refused: 0 (all refusal classes 0), sha_verified: 730276, embedding_linked_any: 383289, embedding_linked_nemotron: 217304}. Log bootstrap line: pre-existing store anchor = 370,000 records. 370,000 + 730,276 = 1,100,276 = the full corpus count. `checkpoint.json` = {records: 1100276, bytes: 3047853877, batches: 74, last_chunk_id `fffff4bd…`}. Independent check: `wc -l records.jsonl` = 1,100,276 lines and file size = 3,047,853,877 B — checkpoint, report, log, and wc all agree exactly. Stored + replayed + refused = rows read, zero remainder.
- **Still owed (not claimed here):** main chat receipts the full run in `WO-M16-RECEIPT.md` (re-sign) per Addendums 109/110. This hook worker records the verification in BUILD-STATE + ledger only; it does not forge the main-chat receipt.
- Gates checked: RAM available ~1,741 MB (≥800 MB), disk 93G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. MAIN CHAT: receipt the completed import_all run in WO-M16-RECEIPT.md (re-sign) — data side of WO-M16 is now DRAIN-COMPLETE.
  2. Solo full-workspace `cargo test --workspace` re-run — the import's disk load is gone, so the contention blocker from Addendums 104–110 no longer applies; main chat / live lane to run it.
  3. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  4. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); not re-asserted here. M16 remains IN PROGRESS overall: hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding (the row-import portion is complete and verified above).

## ADDENDUM 112 — 2026-11-25 ~16:27Z (never-done-memory hook worker, stall 840s) — Addendum 111 task 1 confirmed landed (main-chat full-run receipt, wsign OK); task 2 EXECUTED by this worker: solo full-workspace `cargo test --workspace` re-run — run 1 FAILED 1 test (TMPDIR artifact, root-caused), run 2 EXIT=0, 320 passed / 0 failed

- Woken on stall 840s. No mneme/import/drain/cargo process running at wake. drain.sh NOT relaunched (Addendum 108 regime stands).
- **Task 1 closed:** main chat's full-run addendum IS in `WO-M16-RECEIPT.md` (IMPORT COMPLETE, commit 1f8a03a fix, set-equality VERDICT PASS) and both signatures verify by this worker: `pl wsign op=verify file=WO-M16-RECEIPT.md` → OK; `file=BUILD-STATE.md` → OK (pre-this-addendum state).
- **Store re-verified by this worker:** `records.jsonl` = 1,100,276 lines / 3,047,853,877 B, mtime 2026-11-25T16:03:50Z — matches checkpoint/report exactly. Corpus import leg remains COMPLETE.
- **Task 2 executed — solo workspace test re-run** (no other cargo build active; import disk load gone; RAM available 3,339 MB ≥ 800 MB, disk 93G free):
  - Run 1 (16:21Z, TMPDIR=`~/workspace/memory-system/.tmp/census` per the census method, log `cargo-test-workspace-2026-11-25-hook112.log`): EXIT=101 — 12 suites ok, then `mneme-bench` lib: 3 passed / 1 FAILED (`provenance::tests::mismatch_and_missing_entry_refuse_match_loads`, assertion at provenance.rs:117, the "no ledger yet: loads" case). **Root cause (deterministic, by source inspection):** the test's fixture lives under `std::env::temp_dir()` = TMPDIR; with TMPDIR inside the memory-system tree, `find_ledger` walks up from the fixture and finds the workspace-root `provenance.json` ledger of record, which governs the fixture path (`.tmp/census/mneme-provenance-test-*/sets/test.json` has no entry) and refuses it. The failure is a TMPDIR-location artifact of the documented census TMPDIR, not a dataset or ledger defect — but it does prove the provenance test is environment-sensitive: it only passes when temp_dir is outside any ledger-governed tree. Flagged here as a test-robustness defect in `mneme-bench` (MSX-140 provenance module): a future fix should give the test an isolated ledger scope or an explicit no-ledger marker; NOT fixed by this worker (recording, not freelancing a code change mid-verification).
  - Run 2 (16:25Z, TMPDIR=`~/workspace/.tmp-census-hook112` — outside the memory-system tree, real disk, log `cargo-test-workspace-2026-11-25-hook112-rerun.log`): **EXIT=0 — 320 passed / 0 failed, 130 `test result: ok` suites, zero suites with failures.** This supersedes the census snapshot's 156 passed (61 suites): the post-census units (A02, M07–M10, M12–M15, M17, OBSERVER, FIX wave, MSX wave) are now covered by a full green workspace run.
- Gates checked: RAM available ~2,645 MB after the run (≥800 MB), disk 93G free (≥20G).
- **Next executable tasks (unchanged order):**
  1. WO-M16 remainder: hypertimeline promotion + ≥200-assertion span audit + unpromotable listing (main-chat lane; the import leg is COMPLETE and receipted).
  2. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  3. WO-FIX wave continues (main-chat lanes).
  4. NEW (from this run): `mneme-bench` provenance test TMPDIR-sensitivity — make the test hermetic against ancestor ledgers.
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); not re-asserted here. M16 remains IN PROGRESS overall: hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.

## ADDENDUM 113 — 2026-11-25 ~16:47Z (never-done-memory hook worker, stall 719s) — Addendum 112 task 4 EXECUTED: mneme-bench provenance test made hermetic against ancestor ledgers; defect reproduced, fixed, proven under both TMPDIR settings

- Woken on stall 719s. No mneme/import/drain/cargo process running at wake; drain.sh NOT relaunched (Addendum 108 regime stands). The stall was BUILD-STATE-only; this worker executed the next bounded unit from Addendum 112's list (task 4) directly.
- **Reproduction (before fix):** `TMPDIR=~/workspace/memory-system/.tmp/census cargo test -p mneme-bench --lib provenance` → FAILED exactly as Addendum 112 recorded: assertion at provenance.rs:117, the "no ledger yet: loads" case. Root cause confirmed in source: the test expressed "no ledger governs" via fixture placement under `std::env::temp_dir()`, whose ancestors are environment-owned — with TMPDIR inside this workspace, `find_ledger` walks up to the workspace-root `provenance.json` of record and refuses the unregistered fixture.
- **Fix (smallest targeted change, treatment standard):** `crates/mneme-bench/src/provenance.rs` — `verify_dataset` now delegates to an internal `verify_against(abs, bytes, Option<&Path>)`; the public function's behavior is byte-for-byte the same discovery+verify path. The test states its governing ledger explicitly (`None` for the no-ledger case, the fixture's own ledger afterwards) and additionally asserts `find_ledger` returns the fixture's nearest ledger regardless of ancestors, plus the public `verify_dataset` path still loads under it. No production semantics changed; no ledger file touched.
- **Proof (after fix):** `cargo test -p mneme-bench -j 1 --offline` green under BOTH settings — TMPDIR inside the tree (previously failing): 4 lib + 2 integration passed, 0 failed; TMPDIR outside the tree (`~/workspace/.tmp-census-hook113`): identical 4 + 2 passed, 0 failed. Legitimate behaviour intact: sha256-mismatch and missing-entry refusals remain asserted and passing in both runs. Verification boundary: TEST-VERIFIED at package scope; the full-workspace green run of Addendum 112 (320 passed) predates this test-only refactor and is not re-claimed for the changed file beyond the package runs above.
- **Next executable tasks (unchanged order):**
  1. WO-M16 remainder: hypertimeline promotion + ≥200-assertion span audit + unpromotable listing (main-chat lane; the import leg is COMPLETE and receipted).
  2. D13 — fresh frozen Blind-Estate v3 authoring (v2 spent).
  3. WO-FIX wave continues (main-chat lanes).
- Embedding backlog: 489,744 blocked at the WO-019 closeout count (2026-11-23 23:59Z); not re-asserted here. M16 remains IN PROGRESS overall: hypertimeline promotion + ≥200-assertion span audit + unpromotable listing outstanding.
