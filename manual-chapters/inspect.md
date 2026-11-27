# 1 Lucidota manual — inspect

# 2 The observer is the inspection surface
`mneme-observer` is read-only: it writes nothing, anywhere — the
report is the caller's to keep (`crates/mneme-observer/src/bin/mneme-observer.rs`).
Usage, copied verbatim from that file:

```
mneme-observer store <spine-dir>   (key: env MNEME_OBSERVER_KEY_HEX)
mneme-observer chain <receipts.jsonl>  (key: env MNEME_OBSERVER_KEY_HEX)
mneme-observer raw <records.jsonl>
mneme-observer graph <graph.sqlite>
mneme-observer database <any.sqlite>
mneme-observer ledger <ledger.jsonl> [line-limit]
```

# 3 Executed run (MSX-025 acceptance evidence)
Every observer command in this chapter was executed once against
a COPIED store — a copy of the §13 demo spine store at
`queue-exec-evidence/inspect-copied-store/spine` (the live store
was never opened by this run). Key supplied via
`MNEME_OBSERVER_KEY_HEX`. Full JSON outputs are captured in
`queue-exec-evidence/observer-{store,chain,raw,graph,database}.json`;
the decisive fields:

## 3.1 store
Exit 0. Chain: 12 envelopes, ok=true, kinds {assertion_filed: 5,
raw_stored: 7}, head seal
f86e457be522cd3a3d2090d9884be1d663890f3bf1c29c36152c6cf683b793dd.
Witness: present, ok=true, witnessed_height 12, witnessed head
seal identical to the chain head seal. Raw: 7 records, 7 id-verified.

## 3.2 chain
Exit 0. `{envelopes: 12, ok: true, first_error: null}` — the
receipt chain verifies end to end over the copied store.

## 3.3 raw
Exit 0. `{records: 7, id_verified: 7, id_mismatches: [],
duplicate_ids: 0, empty_provenance: 0, unparseable_lines: [],
ok: true}` — every raw record's content id recomputes.

## 3.4 graph
Exit 0. `{assertions: 5, states: {claimed: 5},
supersedes_links: 0, interval_violations: 0, ok: true}`.

## 3.5 database
Exit 0. `{integrity: "ok", tables: {assertions: 5, nodes: 0},
ok: true}` — SQLite integrity_check passes over the graph store.

# 4 Reading a report
`ok == false` on any surface is a stop condition, not a warning:
the store is not served until the verify chapter's checks name
the failure (chain break, witness mismatch, unreconciled raw —
→ troubleshoot chapter).
