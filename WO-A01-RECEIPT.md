# WO-A01 RECEIPT — grant & gate binding

**Crate:** `mneme-gate` v0.1.0 — `~/workspace/memory-system/crates/mneme-gate/` (src/lib.rs 586 lines; workspace member added to `~/workspace/memory-system/Cargo.toml`). Composes org-028 `ref-credential-broker` (issue/revoke via broker only; `NoTransport` — the gate performs no HTTP), org-029 `ref-policy-gate` (`evaluate` over per-call caller policy data), org-034 `ref-replay-registry` (seal = sha256 of `handle_id|nonce`, caller-supplied `Retention`).

**API:** `MemoryGate::new(backend, retention)` · `issue_grant(...) -> GrantHandle` · `revoke(...)` · `decide(&GateRequest, &serde_json::Value) -> GateDecision`. Request carries identity chain (Merkle inclusion proofs per link, levels strictly descending org>policy>human>software>bot>api>mcp), grant handle id, scope ask, nonce, `now_ms`. Allow carries the first-presentation `Registration` + org-029 `trace_sha256` + full `Evaluation`. Gate stores only its own issuance records; it holds no memory data and constructs no policy.

**Tests:** `cargo test -j 1 -p mneme-gate` (TMPDIR on real disk, 3,312 MB available at run) — **13 passed, 0 failed** (12 acceptance + 1 grep test; 0 unit/doc).

Proof points, all as tests in `tests/gate_acceptance.rs`:
- `valid_grant_passes_with_trace_hash` — Allow, 64-hex trace hash, presentation #1 at the request's `now_ms`.
- `replayed_presentation_refused_with_original_record` — same (handle, nonce) re-presented → `ReplayedPresentation` carrying the original record (`first_seen_ms` = first presentation, `presentations` = 2).
- `chain_without_human_terminus_refused` — org→software chain → policy denial at the CHAIN gate with trace hash attached.
- `underspecified_policy_fails_closed` — policy JSON missing a required field → `PolicyDataInvalid` Deny; `{}` likewise; complete-but-empty policy under caller's deny-on-empty → unattributed `PolicyDenied`.
- `swapping_policy_data_flips_the_verdict` — same request, two caller policies, opposite verdicts, zero code change (Amendment §A5.1(v)).
- Plus: unknown handle, revoked grant, expired grant (denied at EXPIRY gate), altered Merkle path → `ChainInvalid`, multi-link Merkle proof verifies, `max_uses=1` budget enforced across fresh nonces, broker refuses issuance for an unresolvable ref.

**Zero policy data, grep-provable:** `tests/no_policy_data.rs` scans `src/` and passes; independently re-run by hand —
`grep -rnE 'threshold|Predicate|predicate|on_empty|on_missing_input|ref_policy_gate::Gate|Policy \{' src/` → **no hits (grep exit 1)**.

**Blockers:** none. Notes: human-terminus is enforced as a policy input (`human_terminus_present` fact), per §A1.2 — not hardcoded; chain *proof* failure is structural (`ChainInvalid`) per §A1.2's "does not exist as far as the gate is concerned". A presentation seal is spent even when policy later denies (the presentation happened; the replay record is the receipt of it).
