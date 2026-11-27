# MSX-106 — report

Order (QUEUE-NEXT-1000 Wave 5): "MCP staleness refusal:
serve manual_resolve over MCP against a catalog whose
recorded hash no longer matches the source; the surface
must refuse (stale), never serve the edited text."

Acceptance (verbatim): "a stdio session presenting a
tampered catalog gets a typed refusal, not partial
content."

Status check (2026-11-24): QUEUED in the board mirror; no
ledger entry. The refusal path existed in the resolver
(Catalog::load → StaleCatalog) but had never been proven
through the MCP surface itself.

What was done: integration test
`crates/mneme-mcp/tests/tampered_manual.rs`. A fixture
manual is indexed honestly, then the catalog copy's
recorded sha256 is rewritten to zeros — the exact
catalog-tamper shape of M17 #10. The real mneme-mcp
binary is spawned over stdio with that catalog, and a
`manual_resolve` call is made for the fixture manual,
whose body carries a unique marker string.

Evidence:

- `cargo test -j 1 --offline -p mneme-mcp --test tampered_manual`
  → 1 passed.
- The response is a tool error (isError) whose text
  carries the typed refusal ("manual resolve: stale
  catalog: …"), and the fixture's body marker
  (TAMPERFIXTURE-BODY-MARKER-7f3a) appears nowhere in the
  response — no partial content is served.

Verdict: EXECUTED. TEST-VERIFIED (stdio integration test
against the real server binary).
