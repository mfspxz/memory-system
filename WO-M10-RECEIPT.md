# WO-M10 receipt — mneme-verify (the verifier: post-hoc entailment, not re-validation)

Crate: `crates/mneme-verify` (lib: citation re-read + deterministic entailment checks + verification receipt chain; `model.rs`: pinned org-035 verdict lane). Workspace member added.

## Planted-case table (seeded spine, `cargo test -p mneme-verify --test planted -- --nocapture`)

| case | expected | got | reasons |
|---|---|---|---|
| faithful-number | verified | verified | [] |
| faithful-negation | verified | verified | [] |
| faithful-allergy | verified | verified | [] |
| faithful-date | verified | verified | [] |
| number-changed | contradicted | contradicted | ["number_mismatch"] |
| negation-flipped | contradicted | contradicted | ["negation_flipped"] |
| hedge-dropped | contradicted | contradicted | ["hedge_dropped"] |
| subject-swapped | contradicted | contradicted | ["subject_swapped"] |
| span-about-something-else | contradicted | contradicted | ["object_absent_from_span"] |
| ambiguous-alternative | unverifiable | unverifiable | ["ambiguous_alternative"] |
| citation-not-a-byte-range | unverifiable | unverifiable | ["citation_unresolvable"] |

**Precision on the planted set: zero faithful assertions flagged** (4/4 faithful verified, 0 contradicted). The faithful controls include the two dangerous classes: a negation carried faithfully in the claim's predicate, and the shellfish allergy ("Never eat shellfish, I'm allergic to it") — where the span's "Never" sits in a clause that does not carry the claim's relation word, so the scoped negation check abstains instead of falsely accusing.

## What it is — and is not

WO-M06's validation proved a citation is *real* (the cited bytes equal the claimed quote). This unit is the independent second pass over assertions **already filed**: it re-reads the cited raw span from the spine's provenance (`raw:<id>#<span>`, spine-constructed, WO-M02) and judges **entailment** — does the claim actually follow from that span? A correctly cited span that does not support the claim is exactly the failure class it exists to catch. It is not a re-run of the filing-time checks, and it is not the observer (WO-OBSERVER verifies chains/hashes; this verifies meaning).

## How a verdict is reached

1. **Citation re-read.** Provenance parsed; the raw record re-fetched; the span re-sliced from the raw bytes. Unresolvable citation (record not held, span not a byte range, out of bounds, non-UTF-8) → `unverifiable` with `citation_unresolvable` naming the defect — never `contradicted`.
2. **Deterministic checks** (each: pass / contradict / abstain, all receipted): number agreement (ISO dates blanked first so date components are not quantities), date agreement (ISO / month-name / bare-year / weekday, granularity-honest), object grounding (phrase, token set, or via the number/date checks), subject grounding (in-span, or the record's speaker; a different caller-lexicon entity in the span → `subject_swapped`), negation polarity (**scoped**: fires only when the clause carrying the object also carries the claim's own relation words), hedges/quantifiers (modal hedge dropped by a flat claim → `hedge_dropped`; frequency hedge → unverifiable `frequency_hedged`; hedged alternatives — "might arrive Tuesday or Wednesday" — → unverifiable `ambiguous_alternative`, checked before the hedge rule so ambiguity can never become an accusation).
3. **Aggregation.** Any contradiction → `contradicted`. Else any uncertainty flag → `unverifiable`. Else `verified` only with positive grounding of both subject and object. Contradiction requires positive evidence inside the span; everything short of that is an abstention, and abstentions aggregate to `unverifiable`, never to `contradicted`.
4. **Model lane (residue only).** A caller-supplied `VerdictLane` — `model::ModelVerdictLane` over org-035, pinned `"<lane>/<model-id>"`, one typed question — is consulted **only** when the deterministic verdict is `unverifiable` and a span was readable. It can never override a deterministic `verified`/`contradicted` (test-proven: call count stays 1 across a decided case). Its verdicts land with `source: "model_lane"`, the org-035 honesty fields (requested/sent/served/substituted) in the payload, and receipt status **`claimed` — never `established`**. Deterministic verdicts receipt as `established`. A lane error leaves the deterministic `unverifiable` standing, with `model_lane_failed` named in the reasons.

## Receipts and the flag-not-fix rule

Every verdict appends one `lucidota-receipt/1` envelope (mneme-spine's receipt construction, caller-injected key) to the verifier's **own** chain (`verifications.jsonl` in a caller-supplied directory), verified on open, fail-closed on a foreign key. Payload: assertion id, verdict, reasons, per-check outcomes, source, the claim triple, assertion state, provenance, and model honesty fields when a lane ran. A contradicted assertion is **flagged by that receipt and nothing else**: the verifier holds no spine-mutation path — test-proven that after a contradicted verdict the assertion is byte-identical, still standing in `lookup_current`, and the spine's own receipt count is unchanged. No auto-supersede, no deletion; escalation is a caller decision.

Surfaces: `verify_one` (by id), `verify_ids` (caller-supplied sample), `verify_current` (the spine's lineage-resolved standing set at a timestamp).

## Tests — `cargo test -j 1 --offline -p mneme-verify`: 7/7 pass (2 unit + 5 acceptance)

- Planted table above, asserted per case including named reasons; precision asserted (0 faithful flagged).
- Flag-never-fix (above): assertion identical + standing + spine chain untouched; the sole new artifact is the verification receipt (payload `assertion_verification` / `contradicted`, status `established`).
- Chain persistence: reopen verifies, count intact; wrong key fails closed on open.
- `verify_current` sweep returns one outcome per standing assertion.
- Model lane over a scripted org-035 transport (no network): residue case goes deterministic-`unverifiable` (`subject_not_grounded`) → lane proposal `verified`, receipted `claimed` with `model_sent = fixture-model-1`, `substituted = false`; decided case never consults the lane.
- Workspace guard (`mneme-spine --test workspace_guard`): **2/2 green** in the final run, with mneme-verify in the workspace.
- RAM gate held (≥800 MB available throughout; TMPDIR on real disk; `-j 1 --offline`).

## Not wired / limits

- Span vocabulary: byte ranges (`a..b`) only. Other spine span forms (e.g. `line:3`) verify as `unverifiable / citation_unresolvable` with the form named — honest, but a line-span reader is future work.
- The deterministic checks are lexical, not semantic: paraphrase-level entailment ("automobile" vs "car") is the model lane's residue by design, and model verdicts are claims, not proofs. Entity agreement is only as good as the caller's lexicon (`VerifyConfig.entities` — caller data, no defaults, per policy doctrine).
- SPEC WO-M10's org-030 queue framing (the C9 verifier queue for unsure *pairs* in the change pipeline) is a different surface: this unit verifies filed *assertions* against evidence, per the work-order brief; the pair-queue worker can sit on top of `Verifier` unchanged. No live provider call was made (scripted transport only, as with WO-M06).
- Unsigned, per brief (parent signs).
