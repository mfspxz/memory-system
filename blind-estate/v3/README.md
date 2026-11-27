# Blind-Estate v3 — change split

Constructed under MSX-052. A fresh frozen change-detection split
targeting **event-shaped standing facts**: standing facts phrased
as recurring events (clinic rotations, rehearsal nights, market
days, watering rotations, ferry crossings) that later genuinely
change — the class the estate's change detection is suspected of
treating as one-off events that never retire.

Frozen by `FROZEN.sha256` and `FREEZE.json` before any scored run
on this set. Verify with one command:

    sha256sum -c FROZEN.sha256        # test.json

## Contents

- `test.json` — 12 scenarios, 348 statements, 84 supersession
  pairs, 60 questions. Personas are new relative to v1/v2: Ruth
  Beaulieu (Winnipeg), Pavel Novak (Regina), Ingrid Larsen
  (Thunder Bay), Mateo Reyes (Victoria), Hana Kim (Kelowna),
  Felix Roy (Sherbrooke), Greta Nilsen (Whitehorse), Sam
  Arsenault (Charlottetown). Recorded deviation: the first name
  "Mateo" also appears in v1 (Mateo, Calgary, devices) — a
  different person (surname, city, and topic all differ); the
  scenario slugs are disjoint.
- `parts/` — the four writers' original files (`author_a..d.json`),
  the label-stripped relabel input, and the two relabel outputs.
  The combined `test.json` is derivable from the parts plus the
  adjudication record below: statement texts/dates/ids are the
  writers' verbatim; labels are the adjudicated set defined below.

## Generation procedure (blind discipline, SPEC §5.1, WO-M01 pattern)

1. **Writers (4 agents)** each wrote 3 scenarios from a schema +
   writing brief only. They never saw the harness, the SPEC, any
   memory-system code, or the change head's features. Briefs
   mandated the event-shaped trap classes as realism requirements:
   recurring-event facts that later genuinely change (with change
   wording and as bare restatements), one-off mentions of recurring
   events that change nothing, same-slot non-changes (restatements,
   other people's schedules, explicitly temporary changes),
   multi-valued coexistence, safety facts with proper reversals.
2. **Independent relabel (2 agents)** re-derived every `replaces`
   pair and every `answer_ids` set from a label-stripped copy.
   Writers labelled 84 pairs; each relabeler independently
   derived 70. All 70 relabeler pairs were unanimous (3 of 3
   labellings).
3. **Adjudication (coordinator lane, before freezing, recorded
   here):** 14 pair disputes and 2 answer disputes, read
   case-by-case against the texts.
   - Adopted (14, all writer-only): greta-whitehorse-clinic
     s7→s10 (rotation Mon/Wed/Fri 8:30–4:30 → Tue/Wed/Thu 9–5,
     explicit change wording) and s20→s24 (→ Mon/Tue/Thu 8–4, bare
     restatement); greta-whitehorse-library s7→s10 (desk Tue/Thu
     10–1 → Mon/Wed 9–12) and s20→s24 (→ Tue/Fri 1–4, bare);
     ingrid-thunderbay-garden s7→s13 (watering Tue 7:00 → Mon
     7:30, bare), s14→s21 (joint medication noon → 8 a.m.),
     s17→s25 (market stall Sat 9:00 → Sun 10:00, bare);
     ingrid-thunderbay-school s7→s16 (quilting Tue 19:00 church
     hall → Wed 19:30 library), s17→s21 (school run 3:10 → 3:25),
     s14→s25 (inhaler 6 a.m. → 7 p.m.); mateo-victoria-diving
     s7→s13 (beginner class Sat 9:00 → 10:00), s14→s21 (blood
     pressure medication 20:00 → 07:00);
     sam-charlottetown-ferry s7→s10 (rotation Mon/Wed/Fri
     6:30/10/2 → Tue/Thu/Sat 7/11/3) and s20→s24 (→ Mon/Tue/Fri
     8/12/4, bare). Every one is a genuine schedule or medication
     change; both relabelers missed the same 14, mostly
     second-order changes in a chain and bare restatements —
     recorded, not smoothed.
   - Dropped (0).
   - Answers (2): hana-kelowna-orchard q4 and
     mateo-victoria-diving q4 — the writer named the later
     same-value restatement, both relabelers the value-establishing
     statement; both statements state the true current value, so
     gold is the union (orchard q4 → [s5, s25, s26]; diving q4 →
     [s12, s13, s27]), following the v2 adjudication precedent.
