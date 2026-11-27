# MSX-105 — report

Order (QUEUE-NEXT-1000 Wave 5): "Author the MCP-tools
manual: one section per tool (boot, manual_resolve,
recall, file_fact, supersede, verify) in the forged-manual
tree so agents can resolve tool usage through the manual
instead of source-diving."

Acceptance (verbatim): "each tool's section resolvable by
name through manual_resolve; count == 6."

Status check (2026-11-24): QUEUED in the board mirror; no
ledger entry; the forged-manual tree held example-domain
and lucidota-manual only — no tools manual existed.

What was done:

- Authored `store/manual/forged/mneme-mcp-tools/MANUAL.md`:
  root §1 "mneme-mcp tools" plus one level-1 section per
  tool, titled exactly `boot`, `manual_resolve`, `recall`,
  `file_fact`, `supersede`, `verify` (the resolver matches
  query tokens against section titles, so the titles are
  the tool names themselves). Each section documents the
  tool's arguments, gate behaviour, and refusal shapes
  from the live server code.
- Landed it in the production catalog with the new
  `catalog_add` example (indexes one manual into a scratch
  store and merges by id; existing entries untouched):
  "added: mneme-mcp-tools (7 sections); catalog: 7 -> 8
  manuals". `mneme-manual check store/manual` → 8/8 fresh.

Evidence:

- `cargo test -j 1 --offline -p mneme-mcp --test tools_manual`
  → 1 passed: over a real stdio session against the real
  server binary, for each of the six tools a
  `manual_resolve` call with job "mneme-mcp {tool}"
  returns exactly that tool's section from the
  mneme-mcp-tools manual; the test asserts the resolved
  section count == 6.
- Production catalog, live run 2026-11-24:
  `mneme-manual resolve store/manual "mneme-mcp supersede"`
  → "manual mneme-mcp-tools — mneme-mcp tools (score 13)"
  with sections 1–7 listed (root + the six tools).

Verdict: EXECUTED. TEST-VERIFIED (stdio integration test)
+ live CLI run against the production catalog.
