# WO-M08 RECEIPT — mneme-folders (folders filing layer, C10)

Status: BUILT. Clean-room from SPEC §1.2/§2.2 behavior only; no donor code or text used (donor is BSL 1.1).
Crate: `crates/mneme-folders` (lib.rs core + spine.rs adapter), workspace member. Config-as-data: `crates/mneme-folders/folder-defs.spec.json`.

## What it is

- **Folder definitions are data.** `FolderDefSet` deserializes from JSON: each `FolderDef` is { name, aliases, `match_any` label predicates, `shared_slots`, `catch_all` }. A predicate sets any of topic / slot / kind / safety / scope / subject; every set field must equal the fact's label or binding. The crate hardcodes **no folder name, topic, or slot** — grep the source: the taxonomy lives only in def files. The SPEC's named-folder behavior ships as `folder-defs.spec.json`: one folder per topic the write filter labels, a safety folder (safety-flagged facts file into every folder they touch), one catch-all ("unfiled"). Def validation: non-empty set, unique non-empty names, at most one catch-all.
- **Assignment keys on mneme-filter labels.** `FolderFact` is a fact reduced to its filter labels (topic/slot/kind/cardinality/safety) + scope/subject bindings + validity start. It carries no text and no provenance — a derived structure that cannot hold fact content cannot become a second copy of the fact. `filing_choices()` is the SPEC's choice-based filing surface: the candidate folders with the exact predicate index that claimed the fact (or the catch-all path), so a small model files by picking named options.
- **Membership is derived at read time, never stored.** `derive_membership(defs, facts)` is a pure function returning two sorted maps (fact → folders, folder → facts). There is no membership table anywhere. `Membership::sha256()` over the canonical JSON is the determinism witness. Also derived, same discipline: **folder cards** (name + aliases + per-slot counts + content hash — the index entries the retrieval folder arm reads, SPEC §1.2) and the **days index** (facts grouped by UTC validity-start day; undated facts listed separately, never dropped).
- **Conflict decisions respect folder scope.** `decide_scoped` / `decide_all_scoped` run mneme-conflict first (batch discipline included), then apply the folder rule to any supersession: it stands iff (a) the two facts share at least one folder, or (b) both sides' folders declare the pair's slot in `shared_slots` (mutual, in the defs). Otherwise the supersession is **blocked**: effective decision becomes Coexist, the engine's original decision + rule are preserved verbatim in the `ScopedOutcome`, and `payload()` emits a `folder_scoped_decision` receipt record (kind, both decisions, block reason, both folder lists, shared slot checked, the engine's `inputs_sha256`) for the caller to chain. A supersession with an unfiled side (defs without a catch-all, a fact no predicate claimed) is blocked with reason `folder_scope_unfiled_side` — the conservative direction, stated rather than hidden.
- **Spine adapter** (`spine.rs`): `head_facts` rebuilds folder facts from live chain heads (read-only derivation), and `file_with_folders` files through the scoped layer — Duplicate suppresses, first effective supersession goes through `Spine::supersede`, blocked supersessions file alongside and retire nothing.

## Tests — `cargo test -p mneme-folders -j 1`: 11/11 green

- lib unit: 7 (label-keyed assignment incl. safety multi-filing; def validation rejects duplicates / double catch-all / empty set; membership byte-determinism incl. input-order independence; unfiled named when no catch-all; day-string known instants 1970-01-01 / 2026-01-01 / 1969-12-31; card content binding; label round-trip).
- acceptance: 4 (below).

## Acceptance evidence

**(1) Assignment determinism.** In-process: same corpus + defs derived twice → byte-identical canonical JSON and sha256, including with the input slice reversed. Across restarts: facts re-derived from a reopened spine are `assert_eq` to the pre-restart facts, membership under the original defs byte-identical, receipt chain length and head seal unchanged. On the Blind-Estate corpus: two derivations, identical `membership_sha256=eeca89d33f11bf4c4345a86bae0309f71ab6369d80d636398e3f3afea618e5e2`.

**(2) Cross-folder isolation.** Unit level, where the folder rule alone decides (both views carry subject "zack", scope/actor unknown — the engine's guards fire only on known-and-different, so nothing else can stop the retirement): old "My phone is the Pixel 8" (topic devices, slot phone) vs new "I switched my phone to the Galaxy S23" (topic work, slot phone). Engine alone: **Supersede (`slot_transition`)**. Under defs {personal-devices ← topic devices, work-kit ← topic work}: **blocked** — effective Coexist, reason `folder_scope_disjoint`, engine verdict preserved in the payload (`engine_decision: "supersede"`, `effective_decision: "coexist"`). With `"shared_slots":["phone"]` declared in **both** defs: effective Supersede, `shared_slot: "phone"` — normal M05 behavior restored. With one folder claiming both: Supersede untouched. Through the spine: personal-scope "My visa is my primary card" and work-scope "I switched to mastercard as my primary card" under scope-bound folder defs — filed via `file_with_folders`, **neither retires the other** (both heads stand at t=2500, no `assertion_superseded` receipt exists; here the engine's scope guard and the folder rule agree — stated plainly, the unit test above is the one where the folder rule alone carries it). Control: the same switch statement in personal scope then supersedes the personal fact in-folder (lineage length 3, original intact) and leaves the work fact standing.

**(3) Redefinition writes nothing.** Spine with two filed facts; defs v1 = the SPEC config. Defs v2 renames money → finance and narrows health → care-team (doctor slot only). Membership re-derives differently (sha changes; `finance` present, `money` gone; the money fact moved) while the spine's receipt count and head seal are asserted **identical** before/after, and `verify_receipts()` passes. Derivation holds no spine state and appends no receipts — by construction (the derive functions take plain fact values) and by this test.

**(4) Blind-Estate v1 files with zero facts lost.** Frozen corpus loaded via mneme-bench, statements in bleed-free protocol order, labels from the real filter (cap 4096), defs = `folder-defs.spec.json`. Filing report (from the test's `--nocapture` output, reproducible):

```
statements=343 accepted=343 rejected=0
  folder devices: 12
  folder food: 12
  folder health: 8
  folder housing: 45
  folder money: 15
  folder people: 11
  folder pets: 7
  folder safety: 4
  folder schedule: 18
  folder transport: 40
  folder travel: 7
  folder unfiled: 343
  folder work: 28
  catch-all-only (unfiled folder): 140
  membership_sha256=eeca89d33f11bf4c4345a86bae0309f71ab6369d80d636398e3f3afea618e5e2
```

Every accepted statement is in ≥1 folder (`unfiled()` empty); accepted + rejected = 343 exactly; folder cards cover all 13 defs; the days index accounts for all 343 facts (all dated, `undated` empty). The 140 catch-all-only statements are named individually in the test output — they are the explicit unfiled report (see Limits).

## Workspace-root run

`cargo test -j 1` at the workspace root: **exit 0, 172 passed / 0 failed across 67 suites**, including the workspace guard **2/2 green** with this crate's production code in scope (no delete-class token, no write aimed at a source or outside path). Builds `-j 1`, TMPDIR on real disk, RAM gate checked (≥800 MB available throughout).

## Honest limits

- **Catch-all-only = 140/343 (40.8%).** These statements' filter labels carry `topic: None` (the WO-M03 lexicon has no match — music, documents, tenancy-detail statements), so no topic folder claims them; they are reachable only through the catch-all. That is a filter-lexicon coverage fact, not lost data — zero facts are unfiled — but folder *quality* is bounded by label coverage, and the number is reported, not rounded away. The full 140-id list is in the acceptance test's nocapture output.
- **SPEC §WO-M08's own acceptance** also named a retrieval ablation (top-1 with folders vs without) and two-person-chat filing coverage ≥90% per speaker class. Not run here: the parent acceptance set (determinism / isolation / redefinition / zero-loss) governed this unit, and the retrieval ablation belongs with the read path (WO-M04/M07 measurements) — the folder cards this unit derives are the input that ablation consumes. Choice-filing is implemented as the deterministic `filing_choices` surface; no small-model filing run was measured.
- **Folder scope is a filing-layer rule, not a store guarantee.** `decide_scoped` governs callers who file through it (as `file_with_folders` does); a caller filing through `mneme_conflict::spine::file_with_conflict` directly bypasses the folder rule exactly as it would bypass any composition layer. The spine itself remains append-only + supersede-only regardless.
- The scoped layer re-checks sharing only for the pair's own slot (`new.slot == old.slot`); an anchor-path supersession across disjoint folders with differing slots is blocked with no shared-slot release. Declaring cross-slot sharing is not expressible in the def format — by design, until a caller needs it.
- Test temp dirs are unique per run and left in place under TMPDIR (no delete-class operations anywhere in this crate, tests included).
