# WO-OBSERVER receipt — the read-only observer (no coined name)

Crate: `crates/mneme-observer` (lib + `mneme-observer` CLI, stdout only). Workspace member added.

## Role — canon, not invention

RFC-003 v2 Security Kernel (~/workspace/rfc/RFC-003-v2-security-kernel.md, 2026-10-12), §2.3: the `auditor` role is frozen in canon — may do **read everything**, may never do **write anything**. This crate is that role as a component. §2.3.1 compartmentalization: the auditor holds the clearance no other role holds (executor sees only its task contract; verifier sees contract + evidence) — the full-graph read surface exists only here, paired with zero hands. §2.3.3 absolute blindness binds doers; this crate is not a doer — no session, no token, no dispatch, addresses nothing; reports are data returned to the caller. Ancestor: the Auditor Memory Pack (Drive, 2026-03-18, relevance-scoped auditor memory) — same role, except that auditor still appended its own logs; this one appends nothing. Prior-art hunt (~/workspace/memory-work-audit/PRIOR-ART-HUNT-2026-11-23.md): the composition is the genuinely new piece; the role is canon.

## What it does

Read + verify + report, nothing else exists in the API: spine receipt-chain verification (estate envelope chain, caller-supplied key), raw-record content-hash audit, graph-DB invariant audit (provenance present, intervals sane, state distribution, supersession links), generic read-only SQLite inspection (integrity + table counts), ledger-file sequence verification (full or bounded spot view), projection-manifest audit (Amendment 01 field completeness + hash self-consistency). Files opened read-only; databases opened with the SQLite read-only flag; the spine store's own open path is never invoked (observation does not need the store's cooperation). No grant to write, file, supersede, or act exists in the crate.

## Capability audit — every public function (from `grep ^pub fn src/lib.rs`)

| function | kind |
|---|---|
| role_attestation | report |
| capability_audit | report |
| verify_receipt_envelopes | verify |
| verify_receipt_chain | verify |
| audit_raw_records | verify |
| inspect_database | verify |
| audit_graph_database | verify |
| verify_ledger_file | verify |
| audit_projection_manifest | verify |
| observe_spine_store | verify |
| store_findings | report |

11 functions; kinds are read/verify/report only (the audit above is also returned as data by `capability_audit()` and asserted by test). The CLI's only output is stdout.

## Proofs — `cargo test -j 1 -p mneme-observer`, 8/8 pass, RAM ≥800 MB gate held, TMPDIR on real disk

- Real spine store end-to-end: built a live mneme-spine store (ingest + file + supersede) → chain 3/3 envelopes verified (raw_stored, assertion_filed, assertion_superseded), raw record id recomputed, graph 4 assertions / 1 supersedes link, report ok, zero findings.
- Tamper detection, chain: copied store, one payload word rewritten in the copied receipts → chain verification fails with the error named; findings non-empty.
- Tamper detection, raw: copied store, speaker rewritten in the copied record → content-id mismatch reported (1 mismatch).
- Ledger: synthetic full + spot views pass; a seq disagreeing with its line is reported.
- Manifest: complete manifest with canonical hash → ok, hash matches; field-thin manifest → missing fields named.
- Canon role test: role_attestation returns auditor / read everything / write anything (never), per RFC-003 §2.3.
- Own-source scan test: no mutation or write tokens in lib or CLI source.

## Workspace guard — honest state

Observer source is clean (direct grep over `crates/mneme-observer/src`: no delete-class token, no write token). The full-workspace guard test (`mneme-spine --test workspace_guard`) currently fires on **one violation outside this crate**: `crates/mneme-bench/src/systems.rs:337,346` — `remove_dir_all` temp-dir cleanup in a concurrent lane's production code. Not this unit's file; flagged here, not fixed here.

## Live read-only views (real sources, nothing written)

- Ledger spot view (first 2,000 lines of ledger-0001.jsonl): 2,000/2,000 parsed, 0 unparseable; seq present 1,975, missing 25, seq/line mismatches 7 — the known pre-repair historical anomalies, reported as-is, not smoothed.
- Hypertimeline DB (read-only URI): sources 66,395 · assertions 306 · chunks 1,100,276 · embeddings 421,397 — all matching the estate's recorded counts. A full `integrity_check` pass over the 10 GB store did not complete in-session (the run was terminated at ~50 min); bounded counts verified instead — the full integrity scan is owed, stated plainly.

## Not wired

- No scheduled/hooked run — observation happens when a caller invokes it.
- Ledger verification is structural (parse + sequence accounting); entry-id recomputation (Python-canonical hash) is the ledger-rs port's surface, not duplicated here.
