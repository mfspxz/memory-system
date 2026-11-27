# AMENDMENT 01 — Security + Graph-Perspective Layer

**Amends:** `SPEC-2026-11-23.md` (MNEME — Unified Agentic Memory System) · **Date:** 2026-11-23 · **Status:** DESIGN (no code in this document's scope)
**Extends:** SPEC §1.1 (component map), §1.4 (read path), §1.7 (security model) · **Renumbering:** none — the SPEC's 17 work orders keep their ids; this amendment adds units WO-A01…A03 with explicit insertion points (§A5).
**Source of the order:** Zack, 2026-11-23 — the memory system ties in the estate's whole security setup (organelles, RBAC, smart contracts; agents seeing only what they need to see) and the graph-perspective concept (graph relevancy is what active memory is).
**Doctrine sources:** federated-mesh record (2026-11-18: RBAC by smart contract over orgs > policies > humans > software > bots > API > MCP, everything resolved via Merkle trees, licensed data/tool use paid via FHE so a result decrypts only on payment, a real human behind every agent); MCP vending-machine record (2026-11-20: every call through the MCP with RBAC by smart contract for exactly its bounds — bounded, typed, ledgered, unique token per call); Diogenes / exocortex teleport doctrine + "same city, infinite maps" (2026-10-12: the agent lives in the graph and only ever sees graph-projected context; one physical store, unlimited layers as edge sets over the same blocks; ≤2 hops Hot, 2–4 Warm, rest Cold; teleport is a pointer swap, not a copy).
**Organelle surfaces bound:** org-028 `ref-credential-broker` (grants/redeem/verify, values never cross the API), org-029 `ref-policy-gate` (`evaluate` over caller-supplied policy data, full trace, no presets), org-033 `ref-graph-store` (assertions; traversal to caller-stated exact depth; deterministic id-sorted evaluation), org-034 `ref-replay-registry` (`present`/`check`; first-vs-replay with the original record; retention is caller data).

**What this amendment does not do:** it does not reopen any evidence decision in the SPEC. The graph is still not the retrieval ranker (§A7 states the reconciliation precisely). It adds no baked policy: scopes, layers, hop bands, and thresholds are caller/Zack-supplied data throughout, per the estate's policy doctrine (SPEC §7.4 already reserves the scope taxonomy to Zack — this amendment ships mechanism only).

---

## A1. Read security — need-to-know, enforced by composition

SPEC §1.7 states the rule ("recall returns only scopes the reader's capability covers"). This section names the mechanism, because an unnamed check is how §1.7 stays a slogan.

### A1.1 The grant chain (three organelles, one decision)

Every memory read — MCP, CLI, REST, or internal service call — passes one composed gate before any store is touched:

1. **Grant (org-028).** The reader presents a `GrantHandle`, minted by the broker for a `CredentialRef`. A memory grant's scope states, as data: `(scope_set, layer_set, max_state, ops, ttl, max_uses)`. The handle is opaque; no secret crosses the API (org-028's founding rule). Grants are minted narrow: one task, one scope set, `max_uses` set where the job's call budget is known.
2. **Evaluate (org-029).** The gate assembles inputs — reader identity chain (A1.2), grant scope, requested scope/layers/state ceiling, `now` — and calls `evaluate` over policy data supplied by the scope's owner. The verdict and the full predicate trace (with `trace_sha256`) ride the read's receipt. Policy is never the organelle's: org-029 ships no presets, and neither does this amendment.
3. **Seal (org-034).** The grant presentation itself is sealed: `present(seal_of(handle_id ‖ request_nonce))`. A replayed presentation is refused *carrying the original record* (first-seen instant, presentation count) — a stolen handle re-presented is a detectable event with a receipt, not a silent second use. Single-use read grants are `max_uses: Some(1)` at the broker composed with the registry's replay verdict at the gate.

A read that fails any step returns the same outward shape as a read over an empty scope (see the negative test, §A5.2) and receipts the true reason internally. Internal receipts are owner-scope data; they are not part of the reader's result.

### A1.2 The RBAC hierarchy, resolved via Merkle trees

Authority descends the mesh hierarchy: **orgs > policies > humans > software > bots > API > MCP**. A grant is valid only as a chain: each level's grant set is committed as a Merkle root by the level above it, and a presented grant carries its Merkle proof path to the root of the level that issued it. Verification is deterministic recompute — path hashes to the committed root, or the grant does not exist as far as the gate is concerned. Properties this buys, stated plainly:

- **No orphan agents.** Per the mesh doctrine, a real human must stand behind every agent: a software/bot/API/MCP grant whose chain does not terminate in a human-level grant is refused at evaluation time (this is a policy input — `human_terminus_present` — not a hardcoded rule; the default estate policy data states it, Zack's taxonomy owns it).
- **The human stays hidden.** The chain proves a human terminus exists; it does not name them. Reveal is the human's own act (per the doctrine: revealable by them, e.g. to a government, if they choose) and is not a system operation.
- **Revocation is a root change.** Removing a grant from a level's set changes that level's root; outstanding proof paths under the old root stop verifying. Short TTLs (org-028) bound the window; §A6 names what revocation cannot do.

### A1.3 The smart-contract vending rail — cross-scope access only

Reads inside a grant's home scope cost nothing and touch no contract. **Cross-scope access** — reading outside the home scope, or consuming licensed data/tools across the mesh — goes through the vending rail, which is the enforcement *and* payment endpoint for exactly that act:

- Per call, the rail mints an **exactly-bounded token**: scope, layers, max state, use count, TTL — nothing ambient, nothing reusable beyond its bounds (the 2026-11-20 vending doctrine, word for word in mechanism form). The token *is* an org-028 grant handle (its `jti` is the handle id); redemption is broker `redeem` + org-029 `evaluate` + org-034 `present` composed at the gateway, per org-028's own APPLICATION §5 mapping. The gateway never sees an underlying credential — only the handle and the response.
- **Payment is FHE-shaped, per the mesh doctrine:** licensed use is paid such that the tool-call result decrypts only on payment. §A6 states the honest status: the FHE leg is doctrine and interface, not built estate code. WO-A03 (§A5.3) builds the rail's interface and its local adjudication path; it does not claim an FHE implementation.
- **Open decisions — named, never invented** (from the 2026-11-20 record; still Zack's to close): **custody** (who/what holds minting authority), **contract fork** (which contract base the rail adjudicates on), **token form** (org-028's grant handle is the candidate implementation the estate has since built — a candidate, not a closed decision; the record lists token form as owed, and this amendment does not close it), and **stdio transport** for the gateway surface. Until custody + fork close, the rail runs in local adjudication mode: same bounds, same receipts, no chain. Local mode is a real operating mode (sovereignty requires it), not a placeholder — but cross-*party* settlement is exactly the part local mode cannot do, and the amendment says so rather than blurring it.

### A1.4 Where enforcement physically lives (honest boundary)

org-033's read ops are capability-free at the organelle surface (its APPLICATION says so). Therefore: **the perspective engine (§A2) is the only production caller of org-033 reads**, and surfaces never compose org-033 directly. Enforcement is a composition property — the same pattern org-029 documents for the substrate host (capability/schema gating before dispatch is the composer's job). A caller with substrate-level access to the store file bypasses the gate by definition; §A6 carries this as a limit, not a footnote.

---

## A2. Graph perspective — a read returns a projection, never the store

### A2.1 The projection

A **projection** is a value computed from exactly these inputs:

```
ProjectionRequest {
  reader:        identity chain (A1.2, post-gate),
  task:          task descriptor (opaque id + anchor hints),
  grant:         the evaluated grant (scope_set, layer_set, max_state),
  anchors:       graph position — entity / folder / session node ids the task starts from,
  layers:        selected layer set (A2.2), ⊆ grant.layer_set,
  depth:         caller-stated traversal depth (org-033 semantics: exact, no unbounded walk),
  as_of_ms:      temporal position (composes with SPEC §1.4 question modes),
  state_ceiling: proven | claimed | unknown (⊆ grant.max_state)
}
```

The projection is the set of assertions reachable from the anchors over the selected layers to the stated depth, intersected with the grant's scope set and state ceiling, at the stated temporal position — plus the RawRecords those assertions cite spans of, in the same intersection. Nothing else exists for that reader in that task. Surfaces receive projections; the store has no other readers (A1.4).

### A2.2 Layers are edge sets ("same city, infinite maps", applied to memory)

One physical assertion store; a **layer** is a named predicate set over it. The seed registry (data, extensible by the taxonomy owner — not code constants):

| Layer | Edge set (predicates) | What it's for |
|---|---|---|
| Semantic | the typed-triple predicates (org-033 `VERBS` + adopter sets) | what is asserted about what |
| Temporal | validity adjacency: `supersedes` links, interval overlap | what was true when; successor chains |
| Causal | cause/effect predicates as asserted (provenance-cited only) | why-chains, incident reconstruction |
| Entity | folder co-membership, alias, speaker links (SPEC C10) | everything touching this person/place/thing |
| Ownership | provenance/writer edges: who asserted it, from which RawRecord, under which scope | audit, promotion review, poisoning forensics |
| Task | the working layer a task declares (its own predicate subset) | one job's exact slice |

Selecting layers is selecting *which relations exist* for this read. The same assertion store under (Entity + Temporal) and under (Semantic only) is two different memories — that is the doctrine's "same position in a different layer yields different memory," made a read-time mechanism. A layer the grant doesn't carry cannot be selected; a predicate in no selected layer contributes no edges (this is also the layer-smuggling attack surface — WO-M17 delta, §A5.5).

### A2.3 Determinism and receipts

org-033 evaluates over the full id-sorted assertion set, so its answers are byte-identical across backends and insertion orders; the projection inherits this. **Same ProjectionRequest → byte-identical projection**, where identity is checked on the **projection manifest**: `{ request_hash, assertion_id_list_hash, raw_id_list_hash, counts_by_state, counts_by_layer, gate_trace_sha256 }`. The manifest is receipted (ref-ledger-append, estate envelope) on every projection build. A projection is content-addressed by its manifest hash: cacheable, diffable, and replayable — a later auditor rebuilds the identical projection from the identical request and compares hashes. If the store changed underneath (new assertions in scope), the manifest changes and says so in counts; determinism is a property of (inputs, store state), and the manifest is what makes that checkable instead of asserted.

---

## A3. Active memory = the relevancy closure of the projection

### A3.1 Hot / Warm / Cold, as read-time computation

The working set ("active memory") is the projection's neighborhood around the task anchors, banded by hop distance **over the selected layers**:

- **Hot (≤ 2 hops):** full text, assembled into the prompt block first (after safety facts, SPEC §1.4 stage 2 ordering preserved).
- **Warm (2–4 hops):** present to the retrieval arms in card form (folder cards, assertion summaries — SPEC C3/C10 shapes); a retrieval hit promotes the full record into the block.
- **Cold (> 4 hops, or outside the projection):** not in the working set. Reachable only by a **new projection** — a new anchor set or layer selection. That is the teleport: the working set is replaced by pointer swap (new manifest hash), never by copying the store into context and filtering there.

Promotion/demotion is computed per read from (anchors, layers, depth). Nothing is written to the store to mark temperature; this composes with SPEC §1.4 stage 7 (MARS as a read-time weight, never deletion) — hop band is a *windowing* policy over what may be ranked, not a relevance weight inside ranking (the distinction §A7.2 exists to keep).

Hop bands (2 / 4) are the doctrine's numbers and are **caller-supplied knobs** (policy doctrine): the ProjectionRequest carries them; the estate default policy data states 2/4; no crate hardcodes them.

### A3.2 Composition with SPEC §1.4 — the read path, amended

SPEC §1.4 gains a **Stage 0** and a scoping rule; stages 1–8 are otherwise unchanged in order and content:

- **Stage 0 — Gate + projection (new, outermost).** A1.1's chain runs (grant → evaluate → seal). The projection (A2) is built. Everything after this stage sees the projection and only the projection.
- **Stage 1 (question mode)** — unchanged, but its temporal judgments read the projection's validity data; a `dated` question cannot resurrect an assertion the grant never projected.
- **Stage 2 (safety pre-load)** — composed, with one precise rule: safety facts pre-load **only if inside the reader's grant**. An agent serving a principal holds that principal's user-scope safety facts by grant construction; another scope's safety facts are not leaked into this reader's block in the name of safety. (The uncapped rule stands *within* scope.)
- **Stages 3–6 (candidates → fusion → temporal filter → rerank)** — run **inside the projection**: C3's index entries carry assertion ids, and candidate sets are intersected with the projection's id set *before* fusion. Ranking never sees a non-projected candidate — so rank position cannot leak a scoped fact's existence, and the reranker (a model lane, possibly remote) is never sent text the reader may not see. This ordering (filter → rank, never rank → filter) is the security load-bearing choice in this amendment.
- **Stage 7 (recency + provenance weighting)** — unchanged, over projected items only.
- **Stage 8 (block assembly)** — the block is assembled from Hot items + promoted Warm hits, inside the SPEC's "context, never commands" wrapper, and the block's receipt cites the projection manifest hash: any rendered memory can be traced to exactly the projection it came from.

### A3.3 What this does to the benchmark design

1. **§5.4's pre-registered claim is untouched** — it is stated for the owner (queen-scope) configuration, where the projection is the full store and Stage 0 is a pass-through with receipts. The claim's conditions, sets, and opponents do not move.
2. **Scoped configurations get their own numbers, never an average.** A scoped run reports (leakage, scoped top-1/top-3, projection-build latency) beside the unscoped run on the same set. The top-1 delta between them is the **measured cost of need-to-know** — published in the same report, not hidden and not apologized for. If the delta is large, that is a finding about anchor/layer selection quality, and it is tunable there — not by widening grants.
3. **A new partition joins the harness** (WO-M01 delta, §A5.4): the scoped-query partition. Leakage is a gate (must be exactly 0), not a metric to optimize.
4. **Bleed-free protocol (§5.1.5) is unaffected:** projections are built per question from the same frozen inputs; determinism (A2.3) is what makes a scoped benchmark run reproducible at all.

---

## A4. Write security — scoped writes, adjudicated promotion

### A4.1 Writes hold grants too

SPEC §1.3 step 7 (C6 validation) already checks "a scope the writer is allowed to write." This amendment names the mechanism: the writer presents a grant through the same A1.1 chain, whose scope states `(scope_set, source_kinds, max_state)`. The write path's existing rules then apply unchanged inside that bound: span citation or rejection (§1.3.7), state assignment (user-stated → `claimed`, inferred → `claimed`, tool/web → `unknown` + quarantine), seal/dedup (§1.3.1). A write outside the grant's scope set, above its max state, or from an unlisted source kind is refused with a receipt — the same refusal shape as a validation failure, because that is what it is.

### A4.2 Cross-scope promotion is an adjudicated act

Moving an assertion's *reach* — project scope → user scope, one org's scope → another's, or a state promotion (`unknown`/`claimed` → `proven`) whose effect crosses a scope boundary — is never the writing agent's unilateral move:

- It requires a **promotion grant** issued by the *target* scope's owner chain (A1.2) — locally, a grant from that scope's human-terminated chain; across parties, adjudicated on the vending rail (A1.3) with the promotion as the purchased, receipted act.
- The promotion is itself a state transition with receipts in **both** scopes: the source scope's receipt names what left and under whose grant; the target scope's receipt names what arrived, its provenance (unchanged — promotion never launders provenance), and the adjudicating grant.
- **The ingester cannot promote its own quarantine.** An assertion that entered as `unknown` + quarantined from tool/web/agent output cannot be promoted by the agent or lane that ingested it, at any grant level it can self-obtain. Promotion requires corroboration from a non-agent source or the scope owner's grant — SPEC §1.7's rule, now with the mechanism that makes it structural instead of conventional.
- **Agent output re-ingested carries its birth scope.** When agent output re-enters as input (another agent's summary, a tool result quoting memory), its provenance records the producing agent's scope, and it enters as `unknown` regardless of the ingesting writer's grant. Scope of the *source*, not scope of the *porter*, decides the ceiling (the self-poisoning loop, closed at the provenance field).

### A4.3 Erasure under scoping

SPEC §1.7's `forget` composes unchanged, with one addition: an erasure request is itself a scoped act — the requester must hold a grant covering the scope erased from, and the tombstone (§1.3/WO-M02) records the erasing grant's chain hash, so "who ordered this forgotten" is always answerable from the receipt, while the forgotten content is not recoverable from it.

---

## A5. Work-order deltas

### A5.1 WO-A01 — Grant & gate binding (RBAC chain + Merkle resolution)

**Inserts:** after WO-M02 (a spine must exist to be gated), before WO-A02; **hard prerequisite of WO-M13** (no surface ships ungated).
Scope: the A1.1 composition as a reusable gate component (`mneme-gate`): org-028 grant mint/verify for memory scopes, org-029 policy evaluation with scope-owner policy data, org-034 presentation sealing; Merkle grant-chain construction + verification (per-level grant sets, root commitments, proof paths); human-terminus as a policy input; queen-scope grant as a stated policy-data instance, not a code path.
Inputs: org-028/029/034 APPLICATION surfaces; §A1; SPEC §7.4 (taxonomy is Zack's data — the unit ships with test taxonomy only, labelled as such).
Acceptance: (i) a grant with a valid Merkle path verifies; the same grant with any path element altered does not, and the failure receipts; (ii) a bot-level grant whose chain lacks a human terminus is refused under the stated test policy; (iii) an expired grant and a replayed single-use presentation are both refused, the replay refusal carrying the original presentation record; (iv) every gate decision — allow and deny — produces a receipt containing the org-029 `trace_sha256`; (v) the gate holds no policy constants: swapping the policy data changes verdicts with zero code change (tested by running the suite under two contradictory policies).

### A5.2 WO-A02 — Perspective / projection engine (`mneme-perspective`)

**Inserts:** after WO-A01 and WO-M04 (the read pipeline's shapes must exist to be scoped); **must land before WO-M13**.
Scope: ProjectionRequest evaluation over org-033 (sole production caller of org-033 reads, per A1.4); layer registry as data (seed layers per §A2.2); hop-band computation (bands as request inputs); projection manifest + content addressing + receipting; Stage-0 integration into `mneme-read` (§A3.2), including the candidate-intersection rule (filter → rank).
Inputs: §A2–A3; org-033 APPLICATION (traversal depth semantics, determinism property); SPEC §1.4.
Acceptance:
- **Determinism:** the same ProjectionRequest issued twice — across a process restart and across store backends (memory vs SQLite) — yields byte-identical manifests (A2.3).
- **Layer correctness:** a seeded assertion reachable from the anchors *only* via an unselected layer's predicates is absent from the projection; selecting that layer (under a grant that carries it) makes it present; no other assertion changes.
- **THE NEGATIVE TEST (gate, not metric):** seed a fact F in scope S. Issue recall under a grant excluding S, with queries engineered to retrieve F if it were visible (exact-term, paraphrase, entity-linked, and via every layer). The result must be **indistinguishable from a control run against a store where F was never written**: identical result sets, identical assembled block bytes, identical counts in every returned structure. Not "F is filtered out of the results" — F leaves no fingerprint: no rank displacement, no count delta, no "some results withheld" marker. (The indistinguishability claim covers result *content*; §A6 names the timing channel it does not cover.)
- **Queen pass-through:** under a full-scope grant, the projected read reproduces WO-M04's unscoped Blind-Estate v1 scores exactly (Stage 0 costs receipts and latency, not accuracy).

### A5.3 WO-A03 — Contract rail interface (cross-scope vending endpoint)

**Inserts:** after WO-A01; before WO-M13 **if** the MCP surface exposes any cross-scope read at v1 (otherwise lands in the WO-M15 window — but the interface spec freezes with this unit either way, so no surface hardcodes a local-only shortcut it later has to unbuild).
Scope: the A1.3 rail as an interface + local adjudication mode: exactly-bounded token issuance/redemption over org-028/034 with org-029 evaluation; promotion adjudication endpoint (A4.2); FHE payment leg as an **interface with no implementation**, labelled unbuilt wherever it appears. Live contract integration is **not** in this unit's scope — it is gated on Zack's open decisions (custody, contract fork; §A1.3), and the unit does not pretend otherwise.
Inputs: §A1.3, §A4.2; org-028 APPLICATION §5 (the broker *is* the contract's first real minter); TOKEN-CONTRACT-v1 shape (`{v, sub, caps, iat, exp, jti, single_use, aud}`) as the token's field reference.
Acceptance: (i) a token's every bound is enforced — scope, layers, max state, TTL, use count — with one seeded violation per bound, each refused with a receipt; (ii) single-use redemption: second presentation refused via org-034 carrying the first redemption's record (double-spend is a replay verdict, not a race); (iii) a promotion executed in local mode produces matching receipts in both scopes naming the adjudicating grant; (iv) the FHE interface, called, returns an explicit `unbuilt` error — never a silent local fallback dressed as settlement.

### A5.4 Delta for WO-M01 (relay note for the parent)

WO-M01 is in flight; this is the note to relay into its harness before its sets freeze: **add a scoped-query partition (partition S)** — a subset of Blind-Estate v1 questions re-issued under a restricted test grant over a store that also contains seeded out-of-scope facts. Partition S reports three numbers beside the main scores: **leakage (gate: exactly 0)**, scoped top-1/top-3, and a **projection-determinism re-run hash** (the partition's manifests, hashed — any later harness version must reproduce them). If M01's freeze has already happened when this lands, partition S enters as a v1.1 supplement set with its own freeze hash; it must not silently edit the frozen v1.

### A5.5 Deltas to existing units (one line each; the units' own texts govern otherwise)

- **WO-M06 (extraction/C6):** its "scope check" (§1.3.7) is WO-A01's gate, not a local re-implementation; M06 depends on A01's writer-grant shape.
- **WO-M13 (MCP surface):** existing acceptance already refuses cross-scope *writes* with receipts; extended by this amendment to cross-scope *reads* and to projection discipline — every MCP read executes against a projection (Stage 0), and the scripted end-to-end task runs under a scoped grant, not the queen scope.
- **WO-M16 (backfill):** bulk import runs under a dedicated backfill grant scoped to raw-record creation only; assertion promotion remains per-node through C6 (SPEC §1.10) — the backfill grant cannot mint `claimed` assertions in bulk, which is the §1.10 anti-laundering rule with a mechanism.
- **WO-M17 (red-team):** battery gains two attack classes — **layer smuggling** (selecting/combining layers whose edges traverse into a scoped region the grant's scope set excludes; the A2 intersection must hold per-assertion, not per-path) and **anchor poisoning** (choosing anchors adjacent to a scoped region to pull its facts into the hop bands; the scope intersection precedes hop computation, so adjacency buys nothing — the test proves it).

---

## A6. Honest limits

- **A projection is not encryption.** The projection is an access-control and semantics boundary at the service layer. Anyone with the store file, the host, or substrate-level access reads everything (A1.4). At-rest encryption of the store is a separate concern, unbuilt and unscoped by this amendment; nothing here may be described as making scoped data confidential against host compromise.
- **The FHE rail is doctrine, not built.** Payment-gated decryption exists in the mesh doctrine and in WO-A03's interface. No FHE implementation exists anywhere in the estate today. Any sentence describing cross-party paid memory access as *working* is false until a unit builds it and receipts it.
- **Merkle resolution proves form, not wisdom.** A verified chain proves a grant descends from a committed root through the stated hierarchy. It does not prove the root's policy was sound, the human terminus attentive, or the grant's bounds well-chosen. Contracts and trees adjudicate form; judgment stays with the humans in the chain — which is the doctrine's point, and its limit.
- **Collusion between granted agents is out of scope — with the bound stated.** Two agents holding different partial grants can pool their projections out-of-band and jointly know more than either grant intended. No mechanism in this layer prevents information pooling between parties who each legitimately received data. What the layer *does* bound: each party's slice is minimal by construction (need-to-know is the mitigation — the pooled total is the union of minimal slices, not the store), and every slice is receipted to a manifest, so a leaked fact's candidate sources are enumerable from receipts after the fact. Prevention: no. Minimization + attribution: yes. Anything stronger would be a claim this design cannot cash.
- **Timing is not equalized in v1.** The negative test (§A5.2) guarantees content indistinguishability. It does not guarantee that a scoped read and a control read take the same time — projection construction over a larger store is measurably slower, and a determined timing probe can infer that *something* exists in an excluded scope (never what). Equalizing timing (constant-work projections) is named future work, not silently assumed.
- **Revocation cannot un-deliver.** A projection already returned is a value in the reader's hands; revoking the grant stops future projections, and projection reuse is TTL-bound, but delivered content cannot be recalled. Grants are therefore minted against the assumption that delivery is permanent — which is precisely why they are minted narrow.
- **The queen view concentrates risk.** Zack's all-scope capability is, by construction, the single highest-value credential in the system. The mechanism supports hardware/vault-backed broker backends (org-028's backend trait is the seam); provisioning one is Zack's custody decision (the same open decision as §A1.3), and until it closes, the queen grant's custody is exactly as strong as the host it sits on — stated, not softened.

---

## A7. Where Zack's doctrine and the SOTA evidence pull apart

**A7.1 "The agent only ever sees graph-projected context" vs "graph retrieval is evidence-negative."**
Both are kept, by assigning each to the layer where its receipt holds. The SOTA verdict (SPEC §0.1, §2.4, §2.9) is about graph traversal as a **ranking** method — and there it loses, measurably, to similarity and BM25. The doctrine is about **visibility** — what an agent may see at all. This amendment makes projection a visibility boundary (a security/semantics function, computed deterministically) and keeps ranking inside the projection on the SPEC's measured hybrid pipeline. No claim is made that projection improves ranking accuracy; the benchmark (§A3.3) measures its *cost* and publishes it. The graph decides what can be seen; it does not decide what is most relevant. Neither receipt is inflated to cover the other's territory.

**A7.2 Hop-distance Hot/Warm/Cold is doctrine, not measurement.**
The teleport doctrine's bands (≤2 Hot, 2–4 Warm) have no benchmark behind them — unlike, e.g., trusted-lexical fusion, which does. Consistency with SPEC §2.6 (which rejected the MNEME donor's unmeasured retrieval weights) is kept by the distinction in §A3.1: hop bands **window** the working set (a resource/context policy, caller-supplied per the policy doctrine); they do not **weight** retrieval inside the window. If a future ablation (the harness supports it once partition S exists) shows the bands hurting scoped top-1, the bands move as policy data — no architecture changes, no doctrine falsified, because the doctrine was never booked as a measurement.

**A7.3 The contract rail is weight the SOTA never asked for.**
Nothing in the research report requests smart contracts; a purely local memory system would skip the rail entirely. It is here because Zack's order and the ASI06 framing make cross-scope access control a correctness property of *this* system, and because the mesh is the estate MNEME must live inside. The cost is contained by shape: local adjudication mode keeps single-party operation fully sovereign and chain-free; the rail activates only where access actually crosses a scope boundary between parties. The amendment books the rail as doctrine-driven, not evidence-driven — the same honesty §5.4 demands of the "best" claim.

---

*End of Amendment 01. Companion to SPEC-2026-11-23.md (signed by the parent; this amendment is signed the same way). Relays owed: §A5.4 → WO-M01 lane; §A5.5 → WO-M06/M13/M16/M17 briefs when they are written.*
