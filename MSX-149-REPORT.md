# MSX-149 REPORT — Obtain longmemeval_oracle.json from the LongMemEval release and verify its sha256

- Order: MSX-149 (QUEUE-NEXT-1000 Q0142, Wave 6)
- Acceptance (verbatim): "file present with the release hash recorded, unblocking the full-LME extraction run (the WO-M06B named missing input)."
- Executed: 2026-11-24 (queue-exec wave-6 partD lane)

## What was done

1. Estate search first (per the order's instruction): `longmemeval_oracle.json`
   was absent from the estate — the WO-M06B receipt records the same absence
   (the donor's expected path `~/workspace/city/memory-system/system_one/data/external/`
   does not exist; only the donor-built derivative
   `~/workspace/city/memory-system/system_one/data/lme_e2e/lme_e2e.json` is held).
2. Identified the official release from the LongMemEval project's README
   (github.com/xiaowu0162/LongMemEval): the dataset is officially released at
   HuggingFace `xiaowu0162/longmemeval-cleaned`, with the documented download
   `https://huggingface.co/datasets/xiaowu0162/longmemeval-cleaned/resolve/main/longmemeval_oracle.json`.
   (The older dataset repo `xiaowu0162/longmem_eval` answers through this box's
   egress proxy with `Invalid username or password.`; the cleaned-release URL
   works.)
3. Downloaded the file twice via two independent routes (the HF resolve URL
   directly, and via hf-mirror.com) and compared bytes.

## Evidence

- `curl -sSL -o lme_oracle_try.json https://huggingface.co/datasets/xiaowu0162/longmemeval-cleaned/resolve/main/longmemeval_oracle.json` → 15,388,478 bytes.
- Second fetch via `https://hf-mirror.com/datasets/xiaowu0162/longmemeval-cleaned/resolve/main/longmemeval_oracle.json` → 15,388,478 bytes.
- `sha256sum` of both downloads, and of the placed copy — identical:
  `821a2034d219ab45846873dd14c14f12cfe7776e73527a483f9dac095d38620c`
- Structure check (python json.load): a list of **500 questions** with keys
  `question_id, question_type, question, question_date, answer,
  answer_session_ids, haystack_dates, haystack_session_ids, haystack_sessions`;
  type counts: temporal-reasoning 133, multi-session 133, knowledge-update 78,
  single-session-user 70, single-session-assistant 56, single-session-preference 30.
  This matches the published LongMemEval oracle split (500 questions; the
  oracle variant carries only the answer-bearing sessions).

## Destination

- File: `~/workspace/memory-system/data/longmemeval_oracle.json` (15,388,478 bytes,
  sha256 `821a2034d219ab45846873dd14c14f12cfe7776e73527a483f9dac095d38620c`).
- Provenance: an entry for `data/longmemeval_oracle.json` with this sha256 was
  added to `~/workspace/memory-system/provenance.json` (MSX-140 ledger).

## Boundary

This closes the named missing input for the full-LME extraction run
(WO-M06B): the original LongMemEval user turns are now on disk. The
extraction run itself was not part of this order and has not been run here.
The sha256 recorded is the hash of the release file as served by the
official cleaned-release URL on 2026-11-24, cross-verified across two
independent fetches; no upstream-signed hash exists to compare against
(the release publishes no checksum file), so the two-route byte equality
is the verification of record.

Verdict: **EXECUTED**
