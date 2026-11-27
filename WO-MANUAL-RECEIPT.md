# WO-MANUAL receipt — mneme-manual

Crate: `crates/mneme-manual` (lib + `mneme-manual` CLI: index / resolve / forge). Workspace member added.

## What it does
- INDEX: scans roots for `MANUAL.md` whose first heading carries address `1` (the forge's conformance shape); parses sections with `mf`'s own heading/xref rules replicated exactly. Catalog = id, title, subject, section map (address → heading), source path, sha256 → `store/manual/manual-catalog.json`.
- RESOLVE: deterministic token scoring (id > title > section titles); returns full sections re-read from the source file, hash-verified against the catalog (mismatch = typed `StaleCatalog`, never served). No match → typed `NoManual`. Nothing fabricated.
- FETCH-AND-FORGE: `fetch_snapshot` (curl stdout) → snapshot pinned in `store/manual/snapshots/` (URL + sha256 in `FORGE-JOB.json`) → scaffold in the standardized external frame (§1 overview + docs link, §2 why, §3 how, §4 compatibility + version pin, §5 references) → `mf check` + `mf build` when invocable, else `JobPrepared` with the pinned job as deliverable.

## Proofs (cargo test -j 1 -p mneme-manual: 5/5 pass)
- catalog hashes match disk for every entry (recomputed in-test).
- resolve "mem0 …" → mem0-manual; catalog map spot-verified: `1`=Overview, `3`=How we use it, `1.5.3`=Retrieval: how a memory is read; §1 body and §1.5.3 parent (`1.5`) verified from the resolved payload.
- resolve "xyzzy quantum banana hammock repair" → NoManual.
- forge without mf → JobPrepared, snapshot bytes + sha256 pinned, scaffold parses.
- forge with real `mf` → `law holds`, `manual/graph.json` built, forged manual indexes and resolves.

## Production catalog (store/manual/)
6 manuals, 321 sections, 4 skipped:
- mem0-manual 105 · notion-docs 96 · notion-as-os 52 · wehrle-game-design 37 · manualforge 25 · example-domain 6 (forged live, below)
- skipped (first heading carries no address `1`): legallibrary-organelle, notion-org ant-colonies, boring-ops-corporate, notion-mechanics — recorded in the catalog with reasons, not silently dropped.

## Live fetch-and-forge proof
`forge example-domain https://example.com/` → fetched, snapshot sha256 `25ddf2c883e0d1958ea971d279a7e4f0fd446724ee3db7db19dadabd4a62e484`, `mf check`: "law holds: 6 sections, all addresses unique, all xrefs resolve", views built (graph.json / index.html / sections.json).

## Not wired
- No MCP surface (SPEC's mneme MCP unit serves sections; this crate is the index/resolve/forge core it will call).
- §1.1 excerpt is a bounded textify of the snapshot (3,000 chars, heading-neutralized), not a distilled summary — distillation is a model job; the full pinned bytes are the authority.
- Archive/extracted duplicate MANUAL.md copies (contract-bootstrap, repomix archives) are not indexed — live trees only; id-collision suffixing exists if roots ever overlap.
- Boundary held: sources read-only everywhere; all writes inside `store/manual/` (catalog, snapshots, forged).
