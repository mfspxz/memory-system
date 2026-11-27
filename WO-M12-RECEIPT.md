# WO-M12 receipt — mneme-lessons (C13: lessons & skills, the procedural layer)

Crate: `crates/mneme-lessons` (lib: lesson/skill filing + citation validation + outcome links + run registry + read-model mirror). Workspace member added. Composition follows the WO-M13 pattern: canonical `Spine` at `<dir>/spine`, a per-generation `mneme-index` read model at `<dir>/index/gen-<n>` rebuilt by replaying the spine's receipt chain (prior generations left in place), plus the layer's own append-only, hash-chained receipt registry at `<dir>/registry.jsonl` (runs + outcome links, chain verified on open, fail-closed).

## How it works

- **No parallel store.** Lessons and skills live in the spine as assertions: subject `lesson:<name>` / `skill:<name>`, predicate `lesson` / `skill`, object = the structured body as data (when/do/because + evidence set for a lesson; steps + run ref for a skill; `verification` carried in the body, distinct from the ternary state, per SPEC §1.2). Recall runs through mneme-index (mirrored text = the assertion's statement, scope = the cited raw record's scope) and the WO-A02 projection machinery consumes the same read model unchanged.
- **Lesson filing (atomic refusal).** A draft must carry ≥1 evidence citation (empty → typed `NoEvidence`). **Every** citation is validated before anything is filed, reusing the WO-M06 discipline: the raw record must be held by the spine, the span must be in bounds, the bytes at the span must equal the claimed quote byte-exactly, and the cited record must live in the lesson's own scope (`ScopeMismatch` — evidence cannot be laundered across scopes). Any failure → typed `CitationInvalid`/`ScopeMismatch`, zero stored, receipt chain unchanged (asserted in test). The head assertion's spine provenance is the first citation; the full citation set rides the body. Lessons file `claimed` / `unverified`. The lesson statement is never run through the fact write path's directive gate: a lesson is an instruction by nature, and filing one is a distinct typed act, not a fact smuggled past C4.
- **Outcome links (recorded, never judged).** `record_outcome` takes a caller-supplied outcome receipt: a byte-exact citation of an outcome record already in the spine, plus the caller's `followed` / `worked` attestation. The link is appended to the registry verbatim. Followed + worked → promotion: the head is superseded by a `proven` successor citing the same first evidence span, body now `verification: "verified"` with `outcome_ref` = the registry id of the outcome record. Any other attestation is recorded and promotes nothing. **Who judges an outcome is out of scope for this layer by design**: the caller (a runner, a verifier, Zack) supplies the attestation; the store records the link and performs the state transition, it does not parse the outcome record's text or derive `worked` itself.
- **Lesson supersession goes through mneme-conflict.** `supersede_lesson` builds statement-level FactViews (filter labels, spine standing) for the old head and the new draft and calls `ConflictEngine::decide`. Only a `Supersede` decision retires the old head, via the spine's receipted supersession; any other decision returns typed `ConflictRefused { decision, rule }` and files nothing. In the acceptance run the engine decided `supersede` via rule `slot_transition` (jaccard 500 milli).
- **Skills: no paper skills.** `record_run` receipts a run twice: the run's canonical summary (`skill-run skill=<name> inputs=<sha256> outputs=<sha256> exit=<n>`) is ingested into the spine as a raw record, and the run is appended to the registry. `file_skill` requires the named registry record to exist (`RunReceiptMissing`), to name the same skill and scope (`RunMismatch`), and to have exit status 0 (`RunNotSuccessful` — a failed run proves an attempt, not a verification). The skill assertion cites the run's raw record in full (`raw:<id>#0..<len>`): its provenance is the execution receipt. `verify_run` re-verifies the registry chain and checks the spine still holds the run record with exactly the summary bytes the registry fields imply.
- **State discipline.** Extraction-style promotion rules hold here too: lessons file `claimed` and reach `proven` only through the outcome path above; skills file `claimed` with `verification: "verified"` (the run proves the procedure executed once; it does not prove the procedure is generally efficacious, and the state does not claim otherwise).

## Acceptance — `cargo test -j 1 --offline -p mneme-lessons` : 5/5 pass

Quoted from the `--nocapture` run:

```
(a) fabricated quote refused: citation invalid (raw 87c0c5a6…#0..29): the bytes at the cited span are not the claimed quote
(a) zero stored after all refusals; receipts unchanged at 1
(b) lesson filed: b6f94b62… provenance raw:4ea643ee…#44..83
(b) index recall top hit is the lesson, score 0.0328
(c) skill without run refused: run receipt 0000…0000 not recorded; skill refused
(c) run 99b25c93… verifies against registry + spine
(c) skill filed citing run record 96294fb0…
(d) contradicting outcome recorded; no promotion
(d) conflict engine: supersede via rule slot_transition (jaccard 500 milli)
(d) promoted: proven successor 78f9804c…, outcome c92bf613…
(e) scope-b projection identical with/without the scope-a lesson; leakage 0
test result: ok. 5 passed; 0 failed
```

Per criterion: **(a)** fabricated quote, shifted span, and out-of-bounds span all refused `CitationInvalid`; empty evidence refused `NoEvidence`; afterwards `lookup_current` holds zero lesson/skill assertions and the spine receipt count is unchanged. **(b)** a lesson citing `"the dispatcher radioed the new schedule"` files with byte-exact provenance and is the top mneme-index hit for its subject matter; typed read shows `claimed` / `unverified` with the evidence set in the body. **(c)** unrecorded run → `RunReceiptMissing` (zero stored); exit-1 run → `RunNotSuccessful`; another skill's run → `RunMismatch`; the qualifying run verifies (`verify_run` true; an unknown id verifies false) and the skill files citing the run record. **(d)** contradicting outcome (`followed, !worked`) is registry-recorded with head state/verification untouched; the replacement supersedes through the conflict engine (decision + rule asserted), lineage is `[original, closed, successor]`, the original compares byte-equal to its pre-supersession self; a later followed+worked outcome promotes v2 to a `proven` / `verified` successor carrying `outcome_ref`, lineage length 5. **(e)** A02 strong form: scope-B projection manifest hash is identical between a control store and a store additionally holding a scope-A lesson; adversarial queries under scope B return bit-identical hits in both stores (leakage 0); under a scope-A grant the same store yields the lesson as top hit — the invisibility is scoping, not loss.

## Workspace final run

- `cargo test -j 1 --offline --workspace`: **204 passed / 0 failed** (44 test binaries), with mneme-lessons in the workspace.
- Workspace guard (`mneme-spine --test workspace_guard`): **2/2 green** in the final run — the new crate carries no delete-class capability and no write aimed at a source.
- RAM gate held (≥800 MB available throughout; TMPDIR on real disk; `-j 1 --offline`).

## Not wired / limits

- **Outcome judgment is the caller's.** `followed`/`worked` are attestations recorded verbatim; nothing in this layer reads an outcome record and decides whether the lesson worked. Wiring a judge (e.g. WO-M10's verifier over outcome records) is a surface decision above this layer.
- **The read model is a view, not the authority.** Mirroring follows the WO-M13 generation pattern; a superseded lesson's earlier versions remain in the index as history docs (mneme-index resolves standing state through its own successor chains only for retirements its decider made). Standing state must be read from the spine (`get_procedural`); index recall is for discovery. The mirror also inherits the caller's `RetrievalConfig`: a decider-enabled config can retire mirrored docs inside the index's own spine — the canonical spine is unaffected, and the acceptance config disables the decider, as A02's does.
- **Multi-citation provenance.** The head assertion's spine provenance is the first citation; remaining citations are validated byte-exact at filing and carried in the body, but do not each get their own spine assertion. Promoting each to a first-class provenance assertion is a possible refinement, not done here.
- **Run hashes are caller-supplied digests.** The layer checks their shape (sha256 hex) and binds them into both receipts; it never sees the run's actual inputs/outputs, so it cannot recompute them. A caller that lies about a hash produces a well-formed receipt of a false claim — the same trust boundary as every receipt in the estate: the receipt proves what was recorded, by whom, and when.
- **Decay weighting (SPEC WO-M12's MARS clause) is not in this unit**: §1.4.7 weighting lives in the read pipeline's scoring (WO-M04 config), and no lesson-specific decay knob was added — adding one is a caller-policy decision for the read path, not a store change. Not claimed as done.
- No MCP/CLI surface (WO-M13's layer can expose these ops unchanged). Unsigned, per brief (parent signs).
