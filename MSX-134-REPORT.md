# MSX-134 — Blind-Estate-Adversarial v1 set (200 items)

- Acceptance (verbatim): "200 items, label balance within ±5%, set sha256 pinned before first use."
- What was built: `crates/mneme-bench/examples/author_adversarial.rs` — authors the set deterministically from the **unfrozen** Blind-Estate v3 authoring parts (`blind-estate/v3/parts/author_{a,b,c,d}.json`, 12 scenarios); the frozen v1/v2 test splits are never read by the tool (deriving from them would spend/leak them). Three kinds from fixed templates:
  - paraphrase (67): a v3 question rewritten by template, gold answers unchanged (pool 120).
  - negation (67): a gold-replaced stale statement posed as a true/false probe, gold = the stale statement id, label `no-longer-true` (pool 168).
  - entity-swap (66): a v3 question whose named entity is swapped for another scenario's entity, gold = absent-in-scenario (pool 400).
- Result (log `queue-exec-evidence/msx134-run.log`):
  - `blind-estate/adversarial-v1/items.json`: **200 items — 67 paraphrase / 67 negation / 66 entity-swap** (each within ±5% of the 1/3 share; verified by independent count after the run).
  - Set sha256 **2324c944261d05129122fe7b188ce995589c05cfd1872f00a88fbfb429fc66d5**, pinned in `blind-estate/adversarial-v1/FREEZE.json` at authoring time; `sha256sum items.json` re-verified equal after the run. The set has **not been scored by any system** — the freeze is genuinely before first use. The authoring tool refuses to overwrite an existing set.
- Verdict: EXECUTED — 200 items, balance 67/67/66, sha256 pinned before first use.
