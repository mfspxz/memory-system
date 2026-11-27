# 1 Lucidota manual — troubleshoot

# 2 Unreconciled raw
**Symptom.** A raw record is held in the store and appears in
listings, but citing it fails and the observer reports the store
not-ok.

**Typed error.** `SpineError::Unreconciled(id)` (`mneme-spine`),
displayed as: "unreconciled raw record: {id} is held but no
raw_stored receipt commits it; citations refused until an ingest
commits it". Cause: the put-before-receipt crash window —
`Spine::ingest` puts (and syncs) the raw record before appending
its `raw_stored` receipt; a crash between the two leaves a held,
unreceipted record (WO-FIX-5, M17 attack #13).

**Recovery path.** Do not delete the record (no-delete is
absolute; the record stays listed, marked
`RawCitation::Unreconciled` on the read path). Re-ingest the same
content: an ingest whose content replays onto a held-but-
unreconciled record is that record's committing event — the
missing `raw_stored` receipt is appended, the outcome is `Stored`,
and the record cites normally from then on. `Spine::open`
reconciles on open and appends one `raw_reconcile` receipt when
the unreconciled set changes; the observer surfaces it via
`audit_raw_reconciliation` and a `raw_reconcile` finding in
`store_findings`.

# 3 StateRefused
**Symptom.** Opening or rebuilding the retrieval index over a
store fails before any query is served.

**Typed error.** `IndexError::StateRefused(message)` (`mneme-index`),
displayed as "state refused: {message}". Raised when the index's
persisted state envelope fails validation: the envelope is not
valid JSON, is missing its format field, its payload is not a
string, its sha256 field is missing, or the payload's recomputed
hash does not match the envelope (see `crates/mneme-index/src/lib.rs`,
the state-load path). The refusal is fail-closed: a state file
whose integrity cannot be proven is never partially trusted, and
the index is left unloaded rather than silently rebuilt over
unverified state.

**Recovery path.** Keep the refused state file as evidence (do
not edit it into validity — that would forge the hash chain it
failed). Rebuild the read model from the spine store of record:
the spine is the authority, the index is a rebuildable projection
of it (the MCP surface does exactly this on startup — it rebuilds
the read model into a fresh index generation on open). If the
spine itself fails verification, stop: that is the verify
chapter's territory, not an index problem.

# 4 Torn-line recovery
**Symptom.** A store file (`records.jsonl` / `receipts.jsonl`)
ends in a partial final line — the signature of a kill mid-append.

**Typed behaviour.** Torn lines fail closed (M17 attack #13, both
torn legs of `t13_torn_lines_fail_closed_and_an_unreceipted_raw_is_flagged_and_uncitable`
in `crates/mneme-redteam/tests/attacks_store.rs`): the store
refuses to open as if the torn content were valid, and no
half-written record is citable or redeemable. There is no silent
repair and no truncation-to-fit on the read path.

**Recovery path.** (1) Preserve the torn file untouched as
evidence. (2) Reopen under the current code: chain and head-
witness verification (→ verify chapter) name the damage exactly —
a tail-truncated receipt chain is refused with an error naming
"tail truncation" (WO-FIX-2). (3) Any complete raw record left
unreceipted by the interrupted write is handled by the
Unreconciled-raw path (§2 above): a healing ingest of the same
content commits it. (4) If the chain itself does not verify, the
store is not served — restore from a verified copy or a backup;
never hand-edit a receipt line back into place.
