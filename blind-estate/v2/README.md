# Blind-Estate v2 — change split

The WO-M09 gate set: a fresh frozen change-detection split, authored after
Blind-Estate v1 was spent, for scoring the combined rules + change-head system
against the rules-only floor on a set neither was tuned on.

Frozen by `FROZEN.sha256` and `FREEZE.json` before any scored run on this set.
Verify with one command:

    sha256sum -c FROZEN.sha256        # test.json

## Contents

- `test.json` — 12 scenarios, 350 statements, 143 supersession pairs,
  60 questions. Personas are new and disjoint from v1: Sana Iqbal (Edmonton,
  nursing), Diego Fuentes (Halifax, fishing/catering), Amara Okafor
  (Winnipeg, teaching), Yusuf Haddad (Ottawa, translation).
- `parts/` — the four writers' original files (`author_a..d.json`), the two
  label-stripped relabel inputs, and the two relabel outputs. The combined
  `test.json` is derivable from the parts plus the adjudication record below:
  statement texts/dates/ids are the writers' verbatim; labels are the
  adjudicated set defined below.

## Generation procedure (blind discipline, SPEC §5.1, WO-M01 pattern)

1. **Writers (4 agents)** each wrote 3 scenarios from a schema + writing
   brief only. They never saw the harness, the SPEC, any memory-system code,
   or the change head's features (the head's feature vector was fixed by the
   WO-M09 brief before authoring began). Briefs mandated the trap classes
   WO-M05's receipt names as its liabilities, as realism requirements:
   weekday-narrated standing facts (some later genuinely changed in plain
   wording), residence-slot traps (mailing vs home address, temporary stays,
   other people's addresses beside one genuine plainly-stated move),
   same-slot non-changes (restated values, added details, another person's
   similar fact), bare value restatements with no change wording,
   additive/multi-valued coexistence, other-person changes, safety facts
   with proper reversals and non-naming near-misses, one-off events.
2. **Independent relabel (2 agents)** re-derived every `replaces` pair and
   every `answer_ids` set from a label-stripped copy. Writers labelled
   138 pairs; each relabeler independently derived 137. Union 144;
   137 pairs confirmed by at least 2 of the 3 labellings.
3. **Adjudication (parent lane, before freezing, recorded here):** 7 pair
   disputes and 2 answer disputes, read case-by-case against the texts.
   - Adopted (6): amara-winnipeg-health s5→s27 (run distance 5k→8k, "my run …
     now"; relabeler 1 only); amara-winnipeg-teaching s16→s30 (principal
     Nguyen→Osei, embedded in an event sentence; writer only);
     diego-halifax-boat s3→s16 (day rate $210→$235, bare restatement;
     writer only); diego-halifax-kitchen s7→s24 ($24→$28 a head; writer
     only); diego-halifax-truck-home s3→s20 (rent $1,450→$1,525; writer
     only); yusuf-ottawa-translation s9→s25 (proofreading $45→$52; writer
     only). Five of the six are exactly the bare-restatement class the set
     was built to carry; both relabelers missed all five, which is recorded,
     not smoothed.
   - Dropped (1): sana-edmonton-family s10→s29 (writer only) — "studying
     accounting" → "studying accounting and finance … he added finance":
     the text itself marks an addition; the accounting fact is not retired.
   - Answers (2): amara-winnipeg-choir-travel q1 and amara-winnipeg-health
     q1 — writer named the value-establishing statement, both relabelers
     the later same-value restatement; both statements state the true
     current value, so gold is the union (q1 → [s12, s22]; health q1 →
     [s10, s16]).
   Final: **143 pairs**, 60 questions.
4. **Freeze integrity:** `test.json` was constructed programmatically from
   the parts (never hand-edited), and a derivation check re-derives the
   combined file from `parts/` + the adjudication sets above and compares
   deep-equal — the Primnox lesson (a combined file disagreeing with its
   parts) is gated, not trusted.

## Rules

- Never read per-item misses on this set. Aggregates only.
- A rule, feature, or threshold change made after seeing these results
  spends the set; write v3.
- The head's training surfaces are the donor dev split and Blind-Estate v1
  only. This set is a gate, not a training surface.
