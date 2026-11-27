# ARCHITECTURE DIAGRAMS — Lucidota memory system (queue order Q0002 DELIV-S14)

Generated 2026-11-24 from the live workspace crate list in
`~/workspace/memory-system/Cargo.toml` — **31 workspace crates**
(node count == crate count, verified at generation).

## Component map (all 31 crates)

```mermaid
graph TD
  subgraph surfaces["Surfaces"]
    MCP[mneme-mcp]
    DEMO[mneme-demo13]
    BENCH[mneme-bench]
    RT[mneme-redteam]
  end
  subgraph readpath["Read path — Stage 0 outermost (gate + projection)"]
    GATE[mneme-gate]
    PERSP[mneme-perspective]
    INDEX[mneme-index]
    OBS[mneme-observer]
  end
  subgraph writepath["Write path"]
    FILTER[mneme-filter]
    WRITE[mneme-write]
    CONFLICT[mneme-conflict]
    HEAD[mneme-head]
    VERIFY[mneme-verify]
    FOLDERS[mneme-folders]
    CONS[mneme-consolidate]
  end
  subgraph store["Store of record"]
    RAW[mneme-raw]
    SPINE[mneme-spine]
  end
  subgraph bootmanual["Boot + manual"]
    BOOT[mneme-boot]
    BOOTM[mneme-boot-manual]
    BOOTB[mneme-boot-blocks]
    BLOCKS[mneme-blocks]
    MANUAL[mneme-manual]
    LESSONS[mneme-lessons]
  end
  subgraph cross["Cross-scope + corpus"]
    RAIL[mneme-rail]
    BACKFILL[mneme-backfill]
    MEM0[mneme-mem0-compare]
  end
  subgraph comms["Reticulum-derived comms"]
    CI[comms-identity]
    CT[comms-transport]
    CL[comms-link]
    CLANE[comms-lane]
    CRB[comms-receipt-bridge]
  end
  MCP --> GATE
  MCP --> PERSP
  GATE --> PERSP
  PERSP --> INDEX
  INDEX --> SPINE
  WRITE --> FILTER
  WRITE --> SPINE
  CONFLICT --> SPINE
  VERIFY --> SPINE
  FOLDERS --> SPINE
  CONS --> SPINE
  SPINE --> RAW
  BOOT --> GATE
  BOOT --> BOOTM
  BOOTM --> MANUAL
  BOOT --> BOOTB
  BOOTB --> BLOCKS
  BLOCKS --> FILTER
  RAIL --> GATE
  BACKFILL --> RAW
  OBS --> SPINE
  DEMO --> MCP
  RT --> MCP
  CLANE --> CL --> CT --> CI
  CRB --> SPINE
```

## Read path (SPEC §1.4 + Amendment A3.2, Stage 0 = gate + projection outermost)

```
caller → mneme-mcp recall → mneme-gate (grant chain, human terminus, EXPIRY policy gate)
       → mneme-perspective (scoped projection, layer registry, state ceiling)
       → mneme-index (hybrid retrieval + temporal resolution, persistent M04B state)
       → projection manifest (receipted) → caller
mneme-observer audits every leg read-only; it holds no execution path.
```

## Write path (SPEC §1.3)

```
caller → mneme-mcp file_fact / supersede → mneme-gate presentation
       → mneme-filter (sanitize → directive gate → length gate → labeling)
       → mneme-write (span-citation validation; extraction never mints proven)
       → mneme-conflict (+ mneme-head v2 on escalations) for change pairs
       → mneme-spine (hash-chained lucidota-receipt/1 envelopes) → mneme-raw
mneme-verify flags contradicted assertions post-hoc by receipt;
mneme-consolidate files contestation links (never auto-supersedes).
```

## Crate inventory (31, from Cargo.toml members, 2026-11-24)

comms-identity, comms-lane, comms-link, comms-receipt-bridge, comms-transport,
mneme-backfill, mneme-bench, mneme-blocks, mneme-boot, mneme-boot-blocks,
mneme-boot-manual, mneme-conflict, mneme-consolidate, mneme-demo13,
mneme-filter, mneme-folders, mneme-gate, mneme-head, mneme-index,
mneme-lessons, mneme-manual, mneme-mcp, mneme-mem0-compare, mneme-observer,
mneme-perspective, mneme-rail, mneme-raw, mneme-redteam, mneme-spine,
mneme-verify, mneme-write.
