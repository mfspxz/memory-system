# MSX-147 REPORT — Blind-Estate v2 FULL retrieval set over the 350 v2 statements

- Order: MSX-147 (QUEUE-NEXT-1000 Q0140, Wave 6)
- Acceptance (verbatim): "question count and freeze hash recorded (only the v2 change split exists today)."
- Executed: 2026-11-24 (queue-exec wave-6 partD lane)

## What was built

`~/workspace/memory-system/blind-estate/v2-full/test.json` — the full
retrieval set over the **same 350 statements** as the frozen v2 change
split (statements byte-identical to `blind-estate/v2/test.json`; the
frozen change split is untouched). The change split's 60 questions
(5 per scenario) are carried over verbatim, and **132 new gold questions
(q6–q16 per scenario)** were authored against the statements and their
`replaces` chains, bringing the set to v1 density:

- **192 questions total** — current 84, past 48, multi 36, absent 24
  (v1's mix: 84 / 47 / 36 / 25 over the same 12-scenario shape).
- Per scenario: +5 current (chain-final or standing facts), +3 past
  (replaced statements, each with an `as_of` between the statement's
  date and its successor's date, and a month cue in the text),
  +2 multi (two current facts), +1 absent (a plausible topic the
  scenario never states).
- Label self-check (the harness `validate` rules, applied to all 132
  added questions): 0 hard errors, 0 warnings — every answer id exists,
  no current/multi answer is gold-retired, every past answer was
  stated before its `as_of` and not yet replaced by it, every absent
  question has no answers, every multi has ≥2 answers. (One defect was
  found and fixed in this check: amara-winnipeg-health q13's `as_of`
  now 2026-06-01, after its answer's 2026-05-25 statement date.)

## Freeze record

- Question count: **192** (statements 350, scenarios 12, replaces-pairs 143).
- Set sha256: `6d3f7c20b0c19983846ca4e0029388293c1ece500c6ea7b276ce1a5b62320c5e`
  (102,505 bytes).
- The set lives in its own directory (`blind-estate/v2-full/`) so its
  freeze does not disturb the change split's FREEZE.json/FROZEN.sha256.
- A provenance entry for `blind-estate/v2-full/test.json` with this
  sha256 was added to `~/workspace/memory-system/provenance.json`
  (MSX-140 ledger).
- Bench `validate` + `freeze` runs: EVIDENCE PENDING (see the wave-6
  partD file — the box's exec write layer was in an EPERM outage
  during this lane).

## Boundary

The statements are the frozen v2 statements; only the question layer
is new, so retrieval numbers on this set (MSX-148) are comparable to
the change split's change-detection numbers without re-spending the
statements for tuning. The new questions were authored by this lane
from the statements on disk — they were not blind-authored by
independent writers as v1/v2's were; that provenance difference is
recorded here, not smoothed.

Verdict: **PENDING-RUN** (set authored and hash-recorded; bench validate/freeze evidence in the part file)
