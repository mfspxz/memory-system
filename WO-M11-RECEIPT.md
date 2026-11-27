# WO-M11 receipt — core blocks (C12)

Crates: `crates/mneme-blocks` (core) + `crates/mneme-boot-blocks` (boot adapter, the mneme-boot-manual pattern: boot knows nothing of blocks, blocks know nothing of boot). Both added as workspace members.

## What was built
- `BlockStore`: named blocks (class/scope/editor are caller data) in the memory store — one dir per block, append-only `versions.jsonl` + content files named by sha256. Every version record carries: parent content hash, prev chain hash, own chain hash (verified on open, fail-closed), the mneme-filter receipt payload of its filing. Content re-hashed on every read.
- Writes are filings: create/edit/rollback all pass `mneme-filter` (same gate as C4). A refusal appends nothing. Rollback appends a NEW version whose content is the target version's content-addressed bytes — history is never rewritten. Line diff (LCS) between any two versions. `erase_block` is a typed refusal stub; no delete capability exists.
- Render: by reference (block id, name, class, scope, head version, content sha256, byte count) + the full head text when it fits the caller cap; over cap → typed `BlockRender::Refused`. Partial text is never served.
- Adapter: `attach_blocks(bundle, store, ids, caps)` → `StartingContext { bundle, blocks: BlockSlot }`. Any block render refusal or unknown block refuses the slot by name; if bundle + blocks exceed the caller's combined ceiling, the block slot degrades to a typed refusal and the bundle is returned byte-untouched.

## Tests (cargo test -j 1, TMPDIR on real disk, RAM gate 5,089 MB available at start)
- mneme-blocks 6/6: create→edit→restart→every prior version byte-identical + chain verified on open; directive create AND directive edit refused by the filter (reason `directive`, head/history untouched); rollback restores v1 text byte-identically as v3 (history len 3 after restart, diff names the changed lines); over-cap render is a refusal with no excerpt; erasure refused, block survives; tampered chain on disk fails the open closed.
- mneme-boot-blocks e2e 3/3 (real gate grant, real block store): bundle + persona/user block slot complete and under the 32,768-byte ceiling; over-cap block refuses the slot, bundle complete and same serialized size; combined-ceiling breach refuses the slot only.
- Full workspace: 132 passed / 0 failed on the final run, workspace guard 2/2 green (incl. its plant self-test). One non-M11 test failed once in an intermediate run and passed in the runs before and after (parallel lanes were landing crates throughout; not reproduced, not in these crates).

## Disclosure — one edit outside the assigned crates
The workspace guard was red on arrival: `crates/mneme-bench/src/systems.rs` carried `remove_dir_all` in production code (the bench harness cleaning its own temp scratch index dirs). Minimal fix in the guard's direction, behavior preserved: scratch dirs are now unique per run (pid + sequence + nanosecond stamp, so a stale dir can never be reopened) and the pre-clean + `Drop` cleanup were removed — production code holds no delete capability, scratch goes to the temp reaper. No scoring behavior changed. Flagging it here because it is the bench lane's file; if that lane prefers a different shape, the guard will say so.

## Not wired
- Blocks precede retrieved content in a prompt block — that assembly is the read path's (WO-M04/M13 surfaces consume `BlockRender`/`StartingContext`); this unit delivers the render + bundle slot, not a prompt assembler.
- No MCP/CLI surface (WO-M13's job). Block class vocabulary is caller data by design.
