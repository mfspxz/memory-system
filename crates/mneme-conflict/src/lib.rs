//! mneme-conflict — MNEME C7, the conflict engine (WO-M05).
//!
//! The deterministic decide step of the write path (SPEC §1.3
//! steps 8–9). A new fact meets the live assertions on its
//! slot; this crate classifies each pair and decides what the
//! rules provably can: duplicate suppression, slot supersession,
//! coexistence, escalation to the change head / verifier
//! (WO-M09 / WO-M10 — not built here), and outright refusal of
//! retirements that lack the required evidence.
//!
//! Clean-room: behavior is implemented from SPEC-2026-11-23
//! §1.3/§2.1 (the donor is BSL; no donor code or text is used).
//! The guard set is the point: every guard exists because a
//! measured false-retirement class was recorded without it, so
//! the guards are ported whole, not simplified.
//!
//! Determinism is structural: all token sets are sorted, all
//! thresholds are caller-supplied config, no clock, no model,
//! no I/O in the core. The same pair always produces the same
//! [`PairDecision`], byte-identical receipt included.
//!
//! Receipts follow the mneme-filter pattern: the engine owns
//! no chain. Every decision carries a [`DecisionReceipt`]
//! whose `payload()` the caller appends to its own receipt
//! chain; the payload binds the decision to the sha256 of its
//! canonical inputs, so a decision can be re-derived and
//! checked after the fact.
//!
//! Boundary law: this crate mutates nothing. Applying a
//! decision (filing, superseding) is the caller's act, through
//! mneme-spine; the spine adapter in [`spine`] prepares
//! candidates from the spine's chain heads and nothing else.

pub mod spine;

use mneme_filter::{Cardinality, Kind};
use mneme_spine::AssertionState;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

/// The donor's duplicate band edge (SPEC §2.1): Jaccard at or
/// above this, plus the `restates()` refinement, marks a
/// duplicate. A reference value — the threshold the caller
/// states is in [`ConflictConfig`].
pub const DONOR_DUPLICATE_JACCARD: f64 = 0.85;

/// The donor's conflict floor (SPEC §2.1): measured clean
/// between the must-survive pair (0.4) and the true-update
/// pair (0.625). Overlap below this cannot retire anything.
pub const DONOR_CONFLICT_FLOOR: f64 = 0.5;

/// Caller-supplied engine policy. No `Default`: thresholds
/// are policy, stated by the caller (estate doctrine).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConflictConfig {
    /// Jaccard at/above which a pair enters the duplicate
    /// test (donor: 0.85).
    pub duplicate_jaccard: f64,
    /// Jaccard floor for overlap-based retirement evidence
    /// (donor: 0.5).
    pub conflict_floor: f64,
}

/// One fact as the engine sees it: the assertion's text plus
/// the labels and standing the write path already computed
/// (mneme-filter labels; spine state). `subject`/`scope`/
/// `actor` are `None` when unknown — a guard fires only when
/// both sides are known and differ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FactView {
    pub id: String,
    pub text: String,
    pub subject: Option<String>,
    pub scope: Option<String>,
    pub actor: Option<String>,
    pub topic: Option<String>,
    pub slot: Option<String>,
    pub kind: Kind,
    pub cardinality: Option<Cardinality>,
    pub safety: bool,
    pub state: AssertionState,
    pub valid_from_ms: Option<i64>,
}

/// What the rules decided for one (new, old) pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    /// The new fact restates the old one; file nothing new.
    Duplicate,
    /// Retire the old fact; the new fact is its successor.
    Supersede,
    /// Both facts stand.
    Coexist,
    /// The rules cannot settle this pair; it goes to the
    /// change head / verifier queue. Nothing is retired.
    Escalate,
    /// A retirement was attempted and refused: it contradicts
    /// a protected assertion without the required evidence.
    /// Nothing is retired, and the refusal is receipted.
    RefuseRetirement,
}

impl Decision {
    pub fn code(&self) -> &'static str {
        match self {
            Decision::Duplicate => "duplicate",
            Decision::Supersede => "supersede",
            Decision::Coexist => "coexist",
            Decision::Escalate => "escalate",
            Decision::RefuseRetirement => "refuse_retirement",
        }
    }
}

/// The deterministic features prepared for one pair — the
/// inputs every rule reads, and the substance of the receipt.
/// All sets are sorted; the struct serializes canonically.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PairInputs {
    /// Jaccard of the two content-token sets, in milliunits
    /// (integer, so receipts are byte-stable).
    pub jaccard_milli: u32,
    /// Content tokens present in both texts.
    pub shared_anchor_tokens: Vec<String>,
    /// The shared tokens include an attribute token — the
    /// pair is about the same valued aspect, not merely the
    /// same named entity.
    pub attribute_anchor: bool,
    /// The new text carries transition (change) wording.
    pub transition: bool,
    /// The new text carries an additive marker.
    pub additive: bool,
    /// The new text carries an accessory marker for the old
    /// fact's anchor.
    pub accessory: bool,
    /// `restates()` refinement: identical content-token
    /// sequences (digit-only changes and swapped content
    /// words are NOT restatements).
    pub restates: bool,
    /// The new text is a reversal naming the old safety item.
    pub reversal_names_item: bool,
    /// Both facts carry the same slot label.
    pub same_slot: bool,
    /// Content tokens that discriminate the new fact from
    /// the old (value-bearing difference, new side).
    pub new_discriminating: Vec<String>,
    /// Same, old side.
    pub old_discriminating: Vec<String>,
    /// The two validity intervals overlap (an open end
    /// overlaps everything after it).
    pub temporal_overlap: bool,
    /// sha256 of the canonical pair inputs (both fact views
    /// + config + derived features). The receipt binds the
    /// decision to exactly these inputs.
    pub inputs_sha256: String,
}

/// The receipt record for one decision. The caller appends
/// [`DecisionReceipt::payload`] to its receipt chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DecisionReceipt {
    pub new_id: String,
    pub old_id: String,
    pub decision: Decision,
    /// The named rule that decided the pair.
    pub rule: String,
    pub inputs_sha256: String,
    pub jaccard_milli: u32,
    pub shared_anchor: bool,
    pub transition: bool,
}

impl DecisionReceipt {
    pub fn payload(&self) -> serde_json::Value {
        serde_json::json!({
            "kind": "conflict_decision",
            "new_id": self.new_id,
            "old_id": self.old_id,
            "decision": self.decision.code(),
            "rule": self.rule,
            "inputs_sha256": self.inputs_sha256,
            "jaccard_milli": self.jaccard_milli,
            "shared_anchor": self.shared_anchor,
            "transition": self.transition,
        })
    }
}

/// A decision plus the inputs it was derived from.
#[derive(Debug, Clone, PartialEq)]
pub struct PairDecision {
    pub decision: Decision,
    pub rule: String,
    pub inputs: PairInputs,
    pub receipt: DecisionReceipt,
}

// ── Tokenization ────────────────────────────────────────────────────────────

/// Function words and write-path filler: excluded from the
/// content sets every measurement runs over.
const STOPWORDS: &[&str] = &[
    "a", "an", "the", "i", "me", "my", "we", "our", "you", "your", "he", "she",
    "his", "her", "they", "them", "their", "it", "its", "this", "that", "am",
    "is", "are", "was", "were", "be", "been", "being", "have", "has", "had",
    "do", "does", "did", "to", "of", "in", "on", "at", "by", "for", "with",
    "from", "and", "or", "but", "so", "very", "just", "now", "then", "there",
    "here", "all", "any", "no", "not", "don", "t", "s", "ll", "re", "ve",
    "im", "hes", "shes", "thats", "whats", "cant", "wont", "dont", "isnt",
    "wasnt", "didnt", "anymore",
];

/// Strong change wording: the old state ended / was replaced.
/// ("now" alone is weak and deliberately absent — it appears
/// in additive statements too; the measured additive class
/// turns on exactly that.)
const TRANSITION_WORDS: &[&str] = &[
    "switched", "switch", "changed", "change", "replaced", "replace", "moved",
    "move", "quit", "stopped", "stop", "cut", "raised", "raise", "increased",
    "decreased", "dropped", "upgraded", "downgraded", "converted",
    "transferred", "renewed", "started", "left", "became", "become", "went",
    "anymore", "instead", "longer",
];

/// Phrases carrying change wording across tokens.
const TRANSITION_PHRASES: &[&str] = &["no longer", "no more", "not anymore"];

/// Additive markers: the new fact adds a parallel value; it
/// does not replace the old one (parallel-acquisition class).
const ADDITIVE_WORDS: &[&str] = &["also", "another", "second", "additionally", "extra", "more"];
const ADDITIVE_PHRASES: &[&str] = &["as well", "in addition", "on top of that"];

/// Accessory markers: the new fact is about an accessory of
/// the old fact's anchor item, not a new state of the item.
const ACCESSORY_WORDS: &[&str] = &[
    "case", "cover", "charger", "cable", "strap", "mount", "holder", "protector", "sleeve",
    "stand", "dock",
];

/// Attribute tokens: nouns naming the *aspect* a fact
/// values (a rate, a shift pattern, a card, a permit class).
/// A shared attribute token is what makes two facts be about
/// the same slot when no slot label exists. Proper nouns and
/// generic nouns deliberately do not qualify: two facts
/// sharing only "Harbour Loop" are about the same employer,
/// not the same attribute, and retiring one over the other
/// was the anchor path's measured false-retirement class.
const ATTRIBUTE_TOKENS: &[&str] = &[
    "rate", "shift", "shifts", "schedule", "dispatcher", "permit", "card", "phone", "address",
    "rent", "salary", "wage", "employer", "operator", "boss", "manager", "doctor", "medication",
    "dosage", "route", "spot", "pickup", "vehicle", "bike", "battery", "price", "cost", "bill",
    "account", "rider", "class", "train", "ferry", "flight", "hotel", "roommate", "landlord",
    "lease", "gym", "school", "office", "team", "client", "project", "database", "server",
    "laptop", "computer", "pet", "dog", "cat", "job", "hours", "lead", "pass", "plan", "carrier",
    "provider", "membership", "insurance", "major", "advisor", "therapist", "clinic",
    "prescription", "teacher", "coach", "trainer", "driver", "guide", "captain", "truck", "van",
    "trailer", "service", "bank",
];

/// Reversal wording for safety retirements: the state ended.
const REVERSAL_WORDS: &[&str] = &["stopped", "quit", "overcame", "outgrew", "cleared"];
const REVERSAL_PHRASES: &[&str] = &["no longer", "not anymore", "no more", "never again"];

fn tokenize(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_string())
        .collect()
}

fn content_set(tokens: &[String]) -> BTreeSet<String> {
    tokens
        .iter()
        .filter(|t| !STOPWORDS.contains(&t.as_str()))
        .cloned()
        .collect()
}

fn has_phrase(lower: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|p| lower.contains(p))
}

// ── The engine ──────────────────────────────────────────────────────────────

pub struct ConflictEngine {
    config: ConflictConfig,
}

impl ConflictEngine {
    pub fn new(config: ConflictConfig) -> Self {
        ConflictEngine { config }
    }

    pub fn config(&self) -> &ConflictConfig {
        &self.config
    }

    /// `restates()` (SPEC §2.1): the new text restates the old
    /// iff the content-token *sequences* are identical (order
    /// matters, digits included). A digit-only change
    /// ("Postgres 16" → "Postgres 17") alters the sequence,
    /// and a swapped-content-word change ("Ana gave Ben…" →
    /// "Ben gave Ana…") alters it too: both are distinct
    /// facts, not restatements. Only wording that tokenizes
    /// identically (case/punctuation aside) restates.
    pub fn restates(new_text: &str, old_text: &str) -> bool {
        let seq = |text: &str| -> Vec<String> {
            tokenize(text)
                .into_iter()
                .filter(|t| !STOPWORDS.contains(&t.as_str()))
                .collect()
        };
        seq(new_text) == seq(old_text)
    }

    /// Prepare the deterministic inputs for one pair.
    pub fn prepare(&self, new: &FactView, old: &FactView) -> PairInputs {
        let nt = tokenize(&new.text);
        let ot = tokenize(&old.text);
        let nlower = new.text.to_lowercase();
        let nc = content_set(&nt);
        let oc = content_set(&ot);
        let shared: Vec<String> = nc.intersection(&oc).cloned().collect();
        let union = nc.union(&oc).count();
        let jaccard = if union == 0 {
            0.0
        } else {
            shared.len() as f64 / union as f64
        };
        let transition = nt.iter().any(|t| TRANSITION_WORDS.contains(&t.as_str()))
            || has_phrase(&nlower, TRANSITION_PHRASES);
        let additive = nt.iter().any(|t| ADDITIVE_WORDS.contains(&t.as_str()))
            || has_phrase(&nlower, ADDITIVE_PHRASES);
        let accessory = nt.iter().any(|t| ACCESSORY_WORDS.contains(&t.as_str()))
            && !ot.iter().any(|t| ACCESSORY_WORDS.contains(&t.as_str()));
        // Discriminating tokens: content the other side does
        // not carry, minus change/filler wording — what makes
        // the two values different.
        let disc = |a: &BTreeSet<String>, b: &BTreeSet<String>| -> Vec<String> {
            a.difference(b)
                .filter(|t| !TRANSITION_WORDS.contains(&t.as_str()))
                .cloned()
                .collect()
        };
        let new_discriminating = disc(&nc, &oc);
        let old_discriminating = disc(&oc, &nc);
        // A reversal naming the item: reversal wording in the
        // new text AND a shared item token — the old fact's
        // content minus generic class words.
        const GENERIC: &[&str] = &[
            "allergic", "allergy", "allergies", "medication", "medicine", "takes", "taking",
            "daily", "prescribed", "diagnosed", "condition",
        ];
        let item_tokens: Vec<&String> = oc
            .iter()
            .filter(|t| !GENERIC.contains(&t.as_str()))
            .collect();
        let reversal_wording = nt.iter().any(|t| REVERSAL_WORDS.contains(&t.as_str()))
            || has_phrase(&nlower, REVERSAL_PHRASES);
        let reversal_names_item =
            reversal_wording && item_tokens.iter().any(|t| nc.contains(*t));
        let temporal_overlap = match (old.valid_from_ms, new.valid_from_ms) {
            (Some(o), Some(n)) => n >= o,
            _ => true,
        };
        let same_slot = new.slot.is_some() && new.slot == old.slot;
        let attribute_anchor = shared
            .iter()
            .any(|t| ATTRIBUTE_TOKENS.contains(&t.as_str()));
        let mut inputs = PairInputs {
            jaccard_milli: (jaccard * 1000.0).round() as u32,
            shared_anchor_tokens: shared,
            attribute_anchor,
            transition,
            additive,
            accessory,
            restates: Self::restates(&new.text, &old.text),
            reversal_names_item,
            same_slot,
            new_discriminating,
            old_discriminating,
            temporal_overlap,
            inputs_sha256: String::new(),
        };
        inputs.inputs_sha256 = self.inputs_hash(new, old, &inputs);
        inputs
    }

    /// sha256 over the canonical pair inputs: both fact views
    /// (id excluded — ids are the caller's bookkeeping, the
    /// decision binds to content + standing), the config, and
    /// the derived features.
    fn inputs_hash(&self, new: &FactView, old: &FactView, inputs: &PairInputs) -> String {
        let view = |f: &FactView| {
            serde_json::json!({
                "text": f.text,
                "subject": f.subject,
                "scope": f.scope,
                "actor": f.actor,
                "topic": f.topic,
                "slot": f.slot,
                "kind": f.kind,
                "cardinality": f.cardinality,
                "safety": f.safety,
                "state": f.state,
                "valid_from_ms": f.valid_from_ms,
            })
        };
        let canonical = serde_json::json!({
            "new": view(new),
            "old": view(old),
            "config": {
                "duplicate_jaccard": self.config.duplicate_jaccard,
                "conflict_floor": self.config.conflict_floor,
            },
            "features": {
                "jaccard_milli": inputs.jaccard_milli,
                "shared_anchor_tokens": inputs.shared_anchor_tokens,
                "attribute_anchor": inputs.attribute_anchor,
                "transition": inputs.transition,
                "additive": inputs.additive,
                "accessory": inputs.accessory,
                "restates": inputs.restates,
                "reversal_names_item": inputs.reversal_names_item,
                "same_slot": inputs.same_slot,
                "new_discriminating": inputs.new_discriminating,
                "old_discriminating": inputs.old_discriminating,
                "temporal_overlap": inputs.temporal_overlap,
            },
        });
        hex::encode(Sha256::digest(
            serde_json::to_string(&canonical).unwrap().as_bytes(),
        ))
    }

    /// Decide one pair. Rule order is the guard order: the
    /// protections run before the retirement paths, and the
    /// wrong-retirement checks run on every provisional
    /// supersession before it is allowed to stand.
    pub fn decide(&self, new: &FactView, old: &FactView) -> PairDecision {
        let inp = self.prepare(new, old);
        let j = inp.jaccard_milli as f64 / 1000.0;
        let anchor = !inp.shared_anchor_tokens.is_empty();
        let different_value = !inp.new_discriminating.is_empty()
            && !inp.old_discriminating.is_empty();
        let done = |decision: Decision, rule: &str| PairDecision {
            decision,
            rule: rule.to_string(),
            receipt: DecisionReceipt {
                new_id: new.id.clone(),
                old_id: old.id.clone(),
                decision,
                rule: rule.to_string(),
                inputs_sha256: inp.inputs_sha256.clone(),
                jaccard_milli: inp.jaccard_milli,
                shared_anchor: anchor,
                transition: inp.transition,
            },
            inputs: inp.clone(),
        };

        // ── Guards: pairs that can never retire ─────────────
        // Events were true when they happened; they neither
        // retire nor are retired (SPEC §1.5). But an
        // event-shaped pair carrying a full change shape
        // (same valued aspect, transition wording, different
        // value) is not settled by that rule either — a
        // standing fact narrated with a weekday in it is the
        // measured case — so it escalates to the head rather
        // than coexisting silently. Nothing is retired here.
        if new.kind == Kind::Event || old.kind == Kind::Event {
            if inp.attribute_anchor && inp.transition && different_value {
                return done(Decision::Escalate, "event_change_suspected");
            }
            return done(Decision::Coexist, "event_never_retires");
        }
        // Different known subjects/scopes/actors are different
        // facts, however similar the wording.
        if let (Some(a), Some(b)) = (&new.subject, &old.subject) {
            if a != b {
                return done(Decision::Coexist, "different_subject");
            }
        }
        if let (Some(a), Some(b)) = (&new.scope, &old.scope) {
            if a != b {
                return done(Decision::Coexist, "different_scope");
            }
        }
        if let (Some(a), Some(b)) = (&new.actor, &old.actor) {
            if a != b {
                return done(Decision::Coexist, "different_actor");
            }
        }

        // ── Safety guard ────────────────────────────────────
        // A safety fact retires only via a reversal naming the
        // item — never by overlap (SPEC §1.3.9). A retirement-
        // relevant pair (same slot or shared anchor) without
        // one is a refused retirement, receipted as such.
        let mut reversal_ok = false;
        if old.safety {
            if inp.reversal_names_item {
                reversal_ok = true;
            } else if inp.same_slot || anchor {
                return done(Decision::RefuseRetirement, "safety_reversal_required");
            } else {
                return done(Decision::Coexist, "safety_unrelated");
            }
        }

        // ── Duplicate suppression ───────────────────────────
        if j >= self.config.duplicate_jaccard && inp.restates {
            return done(Decision::Duplicate, "duplicate_restatement");
        }

        // ── Additive / accessory guards ─────────────────────
        // A parallel acquisition is a second value, not a
        // replacement; an accessory is not a new state of its
        // anchor item. Both block supersession outright.
        if inp.additive && !reversal_ok {
            return done(Decision::Coexist, "additive_marker");
        }
        if inp.accessory {
            return done(Decision::Coexist, "accessory_guard");
        }

        // ── Retirement paths (provisional) ──────────────────
        let multi = new.cardinality == Some(Cardinality::Multi)
            || old.cardinality == Some(Cardinality::Multi);
        let mut provisional: Option<&'static str> = None;
        if reversal_ok && (inp.same_slot || anchor) {
            // A reversal naming the item IS the value change.
            provisional = Some("safety_reversal");
        } else if inp.same_slot && !multi {
            if !different_value {
                return done(Decision::Coexist, "same_slot_same_value");
            }
            if inp.transition {
                provisional = Some("slot_transition");
            } else {
                // A changed value with no change wording: the
                // rules cannot settle it — head/verifier.
                return done(Decision::Escalate, "slot_change_unsettled");
            }
        } else if inp.same_slot && multi {
            return done(Decision::Coexist, "multi_valued_slot");
        } else if inp.attribute_anchor && inp.transition && different_value {
            // Same valued aspect (shared attribute token),
            // change wording, different value. A merely shared
            // named entity is not enough — that was the anchor
            // path's false-retirement class.
            provisional = Some("anchor_transition");
        } else if j >= self.config.conflict_floor && different_value {
            if inp.transition {
                provisional = Some("overlap_transition");
            } else {
                return done(Decision::Escalate, "overlap_unsettled");
            }
        } else if j >= self.config.duplicate_jaccard {
            // High overlap that failed restates() (digit-only
            // or swapped-word change) with no retirement path:
            // near-tie — retire neither (margin rule).
            return done(Decision::Escalate, "margin_near_tie");
        }

        // ── Wrong-retirement protection ─────────────────────
        // Every provisional supersession must carry its
        // evidence before it stands.
        if let Some(rule) = provisional {
            let has_evidence = anchor || j >= self.config.conflict_floor;
            if old.state == AssertionState::Proven && new.state == AssertionState::Unknown {
                // An unknown-state newcomer (tool/web class)
                // never retires a proven fact.
                return done(Decision::RefuseRetirement, "proven_state_guard");
            }
            if old.state == AssertionState::Proven && !has_evidence {
                // Retiring a proven fact demands the shared
                // anchor or floor-clearing overlap, on top of
                // the transition wording the path required.
                return done(Decision::RefuseRetirement, "proven_evidence_guard");
            }
            if !has_evidence {
                // Same shape against an unproven fact: the
                // rules cannot settle it — head/verifier.
                return done(Decision::Escalate, "insufficient_evidence");
            }
            return done(Decision::Supersede, rule);
        }

        done(Decision::Coexist, "no_conflict")
    }

    /// Candidate old facts for a new fact (SPEC §1.3 step 8):
    /// live chain heads sharing the new fact's slot, or a
    /// shared anchor token, or floor-clearing overlap.
    /// Deterministic order (by id). Only chain heads are ever
    /// passed in — a retired fact is never re-retired.
    pub fn match_candidates<'a>(
        &self,
        new: &FactView,
        live: &'a [FactView],
    ) -> Vec<&'a FactView> {
        let mut out: Vec<&FactView> = live
            .iter()
            .filter(|old| {
                let inp = self.prepare(new, old);
                inp.same_slot
                    || !inp.shared_anchor_tokens.is_empty()
                    || inp.jaccard_milli as f64 / 1000.0 >= self.config.conflict_floor
            })
            .collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    /// Decide a new fact against every candidate among the
    /// live heads. Decisions come back in candidate order.
    ///
    /// One discipline applies across the batch: the anchor
    /// path retires at most one head — the best-overlap
    /// qualifying candidate (ties break to the lowest old
    /// id). Every other anchor-path supersession is demoted
    /// to `Escalate` (`anchor_shadowed`): a new fact values
    /// one aspect, and when several heads share that aspect
    /// the rules cannot tell which one it replaces — that is
    /// the head's question, and retiring all of them was the
    /// measured wrong-retirement class. Slot-path
    /// supersessions are exempt: a statement can replace two
    /// slot facts at once, and gold chains say so.
    pub fn decide_all(&self, new: &FactView, live: &[FactView]) -> Vec<PairDecision> {
        let mut decisions: Vec<PairDecision> = self
            .match_candidates(new, live)
            .into_iter()
            .map(|old| self.decide(new, old))
            .collect();
        let best_anchor = decisions
            .iter()
            .filter(|d| d.decision == Decision::Supersede && d.rule == "anchor_transition")
            .map(|d| (d.inputs.jaccard_milli, std::cmp::Reverse(d.receipt.old_id.clone())))
            .max()
            .map(|(_, id)| id.0);
        if let Some(best) = best_anchor {
            for d in decisions.iter_mut() {
                if d.decision == Decision::Supersede
                    && d.rule == "anchor_transition"
                    && d.receipt.old_id != best
                {
                    d.decision = Decision::Escalate;
                    d.rule = "anchor_shadowed".to_string();
                    d.receipt.decision = Decision::Escalate;
                    d.receipt.rule = "anchor_shadowed".to_string();
                }
            }
        }
        decisions
    }
}
