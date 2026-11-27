# MSX-125 — Enforce scoped-write grants on the MCP file_fact path (Amendment A4)

- Order: QUEUE-NEXT-1000 Q0119 · MSX-125 (Memory System, expansion wave 1)
- Acceptance (verbatim): "a write outside the grant's scope set or above its max_state is refused with a receipt over stdio."
- Verdict: **BLOCKED on environment** — the enforcement gap was found and fixed in the tree; the proving stdio test could not execute (exact missing input below). No test result is claimed.
- Executed: 2026-11-24, queue-exec wave-5 part-B lane. Live-status re-check: Status=QUEUED in the board mirror; no ledger entry.

## Audit of the path as found

`tool_file_fact` in `crates/mneme-mcp/src/lib.rs` already enforced the
scope half: `require_granted_scopes` refuses a scope outside the presenting
client's grant before any presentation is spent (WO-FIX-1 shape, naming the
scope), the gate decides the write, and the pipeline re-checks
`WriteConfig.allowed_scopes` = the client's grant scopes (rejection code
`scope_not_granted` in the outcome).

The max_state half was NOT enforced against the presenting client:
`WriteConfig.max_state` was hardcoded to `Claimed`. A client whose grant
carries `max_state: "unknown"` could file chat facts the pipeline assigns
`Claimed` — above its grant — and nothing refused. (The server writer's own
gate check inside the pipeline uses the writer identity's grant, not the
client's, so it did not catch this either.)

## The fix (in the tree, unverified)

In `tool_file_fact`: the write ceiling is now derived from the presenting
client's `grant.max_state` (`proven`/`claimed` map to those states; any
other value fails closed to `Unknown` instead of defaulting upward). With
the ceiling set from the grant, mneme-write's existing C6 check refuses an
above-ceiling proposal with a `state_ceiling` rejection carrying its
receipt payload and proposal sha256 in the outcome returned over stdio —
the refusal-with-receipt shape the acceptance names, produced by the
pipeline's own machinery rather than a new surface check.

## The proving test (written, not run)

`crates/mneme-mcp/tests/msx125_file_fact_grants.rs` — a subprocess stdio
session in the WO-M13 harness shape with three clients' worth of cases:
(1) agent-a (grant: scope-alpha) files into scope-beta → refused whole,
`decision: deny`, `scope_not_granted`, naming scope-beta; (2) agent-c
(grant: scope-alpha, max_state `unknown`) files a chat fact → outcome
`filed == []`, exactly one rejection `code == state_ceiling`,
`state == claimed`, with `receipt_payload` object and 64-hex
`proposal_sha256`; (3) control: agent-c files the same text tool-sourced
(assigned `unknown`, at its ceiling) → files 1 at `unknown`, quarantined;
(4) control: agent-a files a chat fact → files 1 at `claimed`; (5) the
observer `verify` tool reports `ok` after the refusals.

## Exact missing input / recovery command

Exec-sandbox write layer down estate-wide from ~14:5xZ, still down after
~45 min / 14 probe cycles (new-file creation EPERM on all probed paths;
appends OK; `df` 111G free — AGENTS.md 2026-11-20/21 overlay outage). The
test spawns the mneme-mcp binary, which must be compiled first — impossible
while cargo cannot create artifacts. On recovery, run exactly:

```
export PATH="$HOME/.cargo/bin:$PATH" RUSTUP_TOOLCHAIN=1.97.0-x86_64-unknown-linux-gnu
export CARGO_TARGET_DIR=~/workspace/memory-system/.tmp/msx-target TMPDIR=~/workspace/memory-system/.tmp/msx
cd ~/workspace/memory-system
cargo test -p mneme-mcp -j 1 --offline --test msx125_file_fact_grants
cargo test -p mneme-mcp -j 1 --offline   # regression: WO-M13 e2e + fix6 suites
```

(1.99.0 toolchain damaged — missing manifest; shared target dir lock-piled
by ~12 lanes.) Record the result here and flip the verdict on its evidence.
