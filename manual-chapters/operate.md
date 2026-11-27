# 1 Lucidota manual — operate

# 2 Start the surface
The MCP surface is the operating surface. Its binary usage line,
copied verbatim from `crates/mneme-mcp/src/main.rs`:

```
mneme-mcp <config.json>
```

Startup builds the server (gate grants issued, stores opened and
chains verified, read model rebuilt), writes the session file
naming each client's grant handle, then serves newline-delimited
JSON-RPC 2.0 on stdio until stdin closes. A server that cannot
verify its stores on open fails closed and exits — it never serves
a store it could not verify.

## 2.1 Start command
Run from the workspace root (`~/workspace/memory-system`):

```
cargo run -j 1 -p mneme-mcp -- <config.json>
```

# 3 Stop the surface
Stop is stdin close: the serve loop ends when stdin closes
(`crates/mneme-mcp/src/main.rs` reads lines until EOF, then the
process exits). There is no stop tool, no admin command, and no
erasure-shaped tool in the tool set — the six tools are `boot`,
`file_fact`, `manual_resolve`, `recall`, `supersede`, `verify`
(WO-M13 receipt, tool list asserted in
`crates/mneme-mcp/tests/mcp_e2e.rs`).

# 4 Verify the workspace
The verification commands below are copied verbatim from the
workspace receipts that ran them (WO-M13-RECEIPT.md;
BUILD-STATE.md test method):

```
cargo test --workspace -j 1
```

```
cargo test -j 1 --offline -p mneme-mcp
```

```
cargo test -p mneme-spine --test workspace_guard
```

## 4.1 RAM and disk discipline
Before any cargo run: `free -m` must show ≥800 MB available, and
`TMPDIR` must point at real disk (the workspace `.tmp` directory),
never the 512 MB `/tmp` tmpfs (BUILD-STATE.md test method).

# 5 Manual catalog operations
Copied verbatim from `crates/mneme-manual/src/main.rs`:

```
mneme-manual index  <store-dir> <root> [root...]
```

```
mneme-manual resolve <store-dir> <job words...>
```

```
mneme-manual forge  <store-dir> <name> <url> [mf-binary]
```

Resolve re-reads the source file and hash-verifies it against the
catalog before serving anything: a changed file returns the typed
`StaleCatalog` refusal, never stale content (→ verify chapter;
→ troubleshoot chapter).
