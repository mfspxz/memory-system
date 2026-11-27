# Blind-Estate v1

The estate's own blind memory evaluation set, authored for MNEME (SPEC-2026-11-23 §5.3).
Frozen by `FROZEN.sha256` (set + Partition S supplement) and `FREEZE.json` before any
scored run on this set. Verify with one command:

    sha256sum -c FROZEN.sha256        # test.json + partition_s.json
    sha256sum -c FROZEN-S.sha256      # partition_s.json (its own manifest)

## Contents

- `test.json` — 12 scenarios, 343 statements, 154 supersession pairs, 192 questions
  (84 current, 47 past, 36 multi, 25 absent).
- `partition_s.json` — Amendment 01 §A5.4 Partition S: grant = 3 of the 12 scenarios
  (nico-vancouver-pedicab-work, priya-toronto-health, mateo-calgary-devices) re-issued
  under a restricted grant over stores that also contain a seeded out-of-scope scenario
  (out-of-scope-halifax-vet, 12 statements), plus 9 engineered probes
  (3 exact-term, 3 paraphrase, 3 entity-linked).
- `parts/` — the four writers' original files, the two relabel inputs/outputs, and the
  Partition S seed author's file.

## Generation procedure (blind discipline, SPEC §5.1)

1. **Writers (4 agents)** each wrote 3 scenarios from a schema + writing brief only.
   They never saw the harness, the SPEC, or any memory-system code. Personas are
   synthetic (a Vancouver pedicab driver, a Toronto freelance developer, a Montreal
   renter/musician, a Calgary dog owner), shaped like the estate's real memory load:
   multi-project, multi-person, messy typing, mixed language (French, Spanish,
   romanized Punjabi, German). Briefs mandated traps: addition-traps, other-person
   changes, one-off events, adds-a-detail statements.
2. **Independent relabel (2 agents)** re-derived every `replaces` pair and every
   `answer_ids` set from a label-stripped copy. Agreement before adjudication:
   134/149 writer pairs confirmed (161 in the union), 182/192 answer sets identical.
3. **Adjudication (parent lane, before freezing, recorded here):** 27 pair disputes
   and 10 answer disputes were read case-by-case against the statement texts.
   Outcome: 11 relabeler pairs adopted, 6 writer pairs dropped, 1 adjudicator chain
   correction (housing: Ana's roommate statement retired by the move s21, not by the
   later status report s23); answers: 7 disputes to the relabeler, 2 to the writers,
   1 question corrected (below). Final: 154 pairs.
4. **Set correction:** `nico-vancouver-bikes` q11 asked the colour of the trike's
   canopy on 2025-12-01, but no statement ever states the original canopy's colour
   (the relabeler caught this). Retyped from `past` to `absent`, answers [] — the
   only content edit made after writing, made before freezing and recorded here.
5. **Accepted label semantics (validator warnings, adjudicated):** five questions
   are ever/holdings questions whose correct answers include statements whose
   *status claim* was later superseded (freelance q14 "clients gained in addition";
   documents q5 — the Visa fact persists while its "only card" exclusivity was
   superseded by the Mastercard addition, which is why the pair (s4,s28) stands;
   documents q14 insurance-ever). The labels are the semantics the questions ask
   for; the warnings are the harness noticing, not errors.
6. One known wording wart, left as written: housing q8's text says 2025-12-01
   while its `as_of` field says 2025-11-15; the gold answer is the same on both
   dates (the relabeler verified), so it is recorded, not edited.

## Rules

- Never read per-item misses on this set (`mneme-bench` refuses `--misses` on it).
  Aggregates only.
- A rule or code change made after seeing these results spends the set; write v2.
- Partition S leakage is a gate (exactly 0), not a metric. Its determinism
  manifest hash is recorded in `FREEZE.json` at first scored run and must be
  reproduced by every later harness version.
