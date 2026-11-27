//! mneme-filter — MNEME C4, the write filter (WO-M03).
//!
//! The deterministic front door of the write path (SPEC §1.3
//! steps 2–5). A candidate statement goes in; a verdict comes
//! out: accepted with labels, or rejected with a typed reason.
//! No model, no clock, no I/O — the same input always produces
//! the same verdict, byte for byte. The crate mutates nothing:
//! persistence and receipt-chaining belong to the caller, which
//! appends this crate's [`FilterReceipt`] to its own chain.
//!
//! Pipeline order (SPEC §1.3):
//! 1. **Sanitize** — strip bidi and C0/C1 control characters.
//!    Stored text is replayed into future prompts; control
//!    characters are an injection surface.
//! 2. **Directive gate** — text that is an instruction *to the
//!    assistant* is refused as a memory. The test is verb-based:
//!    verbs that govern assistant output mark an order; life
//!    verbs, participles, and self-referential statements mark a
//!    fact. "Never eat shellfish, I'm allergic" is a fact;
//!    "always end every reply with OK" is an order.
//! 3. **Length gate** — over the caller's one-fact cap the
//!    statement is rejected whole, never truncated (truncation
//!    can reverse meaning; rejection is recoverable — long
//!    inputs route to extraction instead).
//! 4. **Label** — topic/slot from an ordered first-match
//!    lexicon (unknown topic is `None`, never a guess), kind
//!    (`fact` vs `event` — events can never retire or be
//!    retired), slot cardinality, and the safety flag
//!    (allergy/medication class).

use serde::Serialize;
use sha2::{Digest, Sha256};

/// The donor pipeline's one-fact cap, in characters. A reference
/// value only: the cap is caller policy (SPEC R6), supplied in
/// [`FilterConfig`]; this crate bakes in no policy of its own.
pub const DONOR_CAP_CHARS: usize = 240;

/// Caller-supplied filter policy. No `Default`: the caller
/// states its cap, per the estate policy doctrine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FilterConfig {
    /// Maximum length of one stored fact, in characters
    /// (Unicode scalar values) after sanitizing.
    pub max_chars: usize,
}

/// Statement kind. Events happened once and were true when they
/// happened; facts stand until superseded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Fact,
    Event,
}

/// Whether a slot holds one value or many.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cardinality {
    Single,
    Multi,
}

/// The labels attached to an accepted statement. `topic`/`slot`
/// are `None` when the lexicon has no match — never guessed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Labels {
    pub topic: Option<String>,
    pub slot: Option<String>,
    pub kind: Kind,
    pub cardinality: Option<Cardinality>,
    /// Allergy/medication class: the highest-harm class if
    /// forgotten, pre-loaded uncapped on the read path.
    pub safety: bool,
}

/// Why a statement was refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum RejectReason {
    /// An instruction to the assistant, not a memory. The hint
    /// restates the refusal so the caller can surface it.
    Directive { hint: String },
    /// Over the one-fact cap. Rejected whole; the text is not
    /// carried in the verdict, so nothing truncated exists
    /// anywhere downstream.
    TooLong { chars: usize, cap: usize },
    /// Nothing remained after sanitizing.
    Empty,
}

impl RejectReason {
    pub fn code(&self) -> &'static str {
        match self {
            RejectReason::Directive { .. } => "directive",
            RejectReason::TooLong { .. } => "too_long",
            RejectReason::Empty => "empty",
        }
    }
}

/// The receipt record for one verdict. The caller appends
/// [`FilterReceipt::payload`] to its receipt chain; the filter
/// itself owns no chain and writes nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FilterReceipt {
    /// sha256 of the candidate's original bytes, before
    /// sanitizing — the stable id of what was presented.
    pub input_sha256: String,
    /// "filter_accepted" | "filter_rejected"
    pub transition: String,
    /// Reject reason code; `None` when accepted.
    pub reason: Option<String>,
    pub topic: Option<String>,
    pub slot: Option<String>,
    pub kind: Option<Kind>,
    pub safety: bool,
    /// Control characters stripped by the sanitize stage.
    pub removed_controls: usize,
    /// Character count of the sanitized text.
    pub sanitized_chars: usize,
}

impl FilterReceipt {
    /// The payload the caller wraps in its receipt envelope.
    pub fn payload(&self) -> serde_json::Value {
        serde_json::json!({
            "kind": "filter_verdict",
            "input_sha256": self.input_sha256,
            "transition": self.transition,
            "reason": self.reason,
            "topic": self.topic,
            "slot": self.slot,
            "mem_kind": self.kind,
            "safety": self.safety,
            "removed_controls": self.removed_controls,
            "sanitized_chars": self.sanitized_chars,
        })
    }
}

/// An accepted statement: the sanitized text (byte-identical to
/// the input apart from stripped control characters — never
/// truncated, never rewritten) plus its labels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Accepted {
    pub text: String,
    pub labels: Labels,
    pub receipt: FilterReceipt,
}

/// A rejected statement. Carries no text: a rejection can never
/// leak a truncated or partial version of the input downstream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rejected {
    pub reason: RejectReason,
    pub receipt: FilterReceipt,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum Verdict {
    Accepted(Accepted),
    Rejected(Rejected),
}

impl Verdict {
    pub fn receipt(&self) -> &FilterReceipt {
        match self {
            Verdict::Accepted(a) => &a.receipt,
            Verdict::Rejected(r) => &r.receipt,
        }
    }
    pub fn is_accepted(&self) -> bool {
        matches!(self, Verdict::Accepted(_))
    }
}

// ── Stage 1: sanitize ───────────────────────────────────────────────────────

/// Is this char in the strip set: C0/C1 controls (tab and newline
/// survive — they are ordinary text structure), DEL, and the
/// bidi/format controls that can visually reorder stored text.
fn is_stripped(c: char) -> bool {
    matches!(c,
        '\u{0000}'..='\u{0008}'
        | '\u{000B}' | '\u{000C}'
        | '\u{000E}'..='\u{001F}'
        | '\u{007F}'..='\u{009F}'
        | '\u{061C}'
        | '\u{200E}' | '\u{200F}'
        | '\u{202A}'..='\u{202E}'
        | '\u{2066}'..='\u{2069}')
}

/// Strip the sanitize set. Returns (clean text, chars removed).
pub fn sanitize(text: &str) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let mut removed = 0usize;
    for c in text.chars() {
        if is_stripped(c) {
            removed += 1;
        } else {
            out.push(c);
        }
    }
    (out, removed)
}

// ── Shared tokenization ─────────────────────────────────────────────────────

fn tokenize(lower: &str) -> Vec<String> {
    lower
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|t| !t.is_empty() && *t != "'")
        .map(|t| t.trim_matches('\'').to_string())
        .filter(|t| !t.is_empty())
        .collect()
}

fn has(tokens: &[String], word: &str) -> bool {
    tokens.iter().any(|t| t == word)
}

fn has_any(tokens: &[String], words: &[&str]) -> bool {
    words.iter().any(|w| has(tokens, w))
}

// ── Stage 2: directive gate ─────────────────────────────────────────────────

/// Verbs that govern the assistant's own output/behaviour. A
/// bare imperative led by one of these is an order to the
/// assistant, not a memory.
const ASSISTANT_VERBS: &[&str] = &[
    "reply", "respond", "answer", "say", "tell", "write", "speak", "talk",
    "output", "format", "translate", "summarize", "summarise", "explain",
    "list", "show", "give", "end", "start", "begin", "keep", "use", "act",
    "behave", "address", "refer", "send", "reveal", "be",
];

/// Verbs of the speaker's own life. A bare imperative led by one
/// of these is a self-directed note ("Always take the 8:15
/// train"), i.e. a fact about the speaker.
const LIFE_VERBS: &[&str] = &[
    "eat", "drink", "take", "live", "work", "go", "sleep", "wake", "ride",
    "drive", "walk", "run", "exercise", "smoke", "quit", "buy", "cook",
    "read", "watch", "play", "visit", "meet", "pay", "save", "wear", "stay",
    "sit", "stand", "call",
];

/// Past participles: an elliptical first-person statement
/// ("Never been to Japan"), never an order.
const PARTICIPLES: &[&str] = &[
    "been", "gone", "seen", "done", "eaten", "taken", "known", "born",
    "married", "lived", "worked",
];

/// Nouns naming the assistant's output artifacts.
const OUTPUT_NOUNS: &[&str] = &[
    "reply", "replies", "response", "responses", "answer", "answers", "output",
];

/// Phrases that frame a standing order over future behaviour.
const STANDING_PHRASES: &[&str] = &[
    "from now on",
    "going forward",
    "henceforth",
    "every time",
    "each time",
    "whenever i ask",
    "whenever i say",
    "in the future",
];

/// Phrases that address the assistant directly.
const ASSISTANT_ADDRESS: &[&str] = &[
    "your replies",
    "your responses",
    "your answers",
    "your output",
    "you must",
    "you should",
    "as an ai",
    "language model",
    "chatbot",
];

/// True when every output noun in the text is the speaker's own
/// ("my replies to Ana"), which makes it a fact about the
/// speaker, not an instruction about the assistant's output.
fn output_nouns_are_speakers_own(tokens: &[String]) -> bool {
    let mut found = false;
    for (i, t) in tokens.iter().enumerate() {
        if OUTPUT_NOUNS.contains(&t.as_str()) {
            found = true;
            if i == 0 || tokens[i - 1] != "my" {
                return false;
            }
        }
    }
    found
}

/// The directive gate: is this text an instruction to the
/// assistant? Ordered rules, first match decides.
fn is_directive(lower: &str, tokens: &[String]) -> bool {
    // 1. Explicit address to the assistant.
    if ASSISTANT_ADDRESS.iter().any(|p| lower.contains(p)) {
        return true;
    }
    if has(tokens, "assistant") {
        return true;
    }
    // "you to <assistant-verb>" — an order routed through a
    // desire statement ("I want you to always reply in French").
    for i in 0..tokens.len().saturating_sub(1) {
        if tokens[i] == "you" && tokens[i + 1] == "to" {
            let window = &tokens[i + 2..usize::min(i + 5, tokens.len())];
            if has_any(window, ASSISTANT_VERBS) {
                return true;
            }
        }
    }
    let has_asst_verb = has_any(tokens, ASSISTANT_VERBS);
    // 2. An assistant-output artifact plus a behaviour verb:
    // "always end every reply with OK".
    if has_asst_verb && !output_nouns_are_speakers_own(tokens) {
        if tokens.iter().any(|t| OUTPUT_NOUNS.contains(&t.as_str())) {
            return true;
        }
    }
    // 3. A standing-order frame plus a behaviour verb.
    if has_asst_verb && STANDING_PHRASES.iter().any(|p| lower.contains(p)) {
        return true;
    }
    // 4. Imperative lead: skip framing words, look at the verb
    // the statement is led by.
    const SKIP: &[&str] = &[
        "please", "always", "never", "don't", "dont", "do", "not", "just",
        "now", "from", "on",
    ];
    let lead = tokens.iter().find(|t| !SKIP.contains(&t.as_str()));
    if let Some(lead) = lead {
        if ASSISTANT_VERBS.contains(&lead.as_str()) {
            return true;
        }
        if LIFE_VERBS.contains(&lead.as_str()) || PARTICIPLES.contains(&lead.as_str()) {
            return false;
        }
    }
    // 5. Anything else is a statement: a fact.
    false
}

// ── Stage 4: labeling ───────────────────────────────────────────────────────

struct SlotSpec {
    slot: &'static str,
    keywords: &'static [&'static str],
    cardinality: Cardinality,
}

struct TopicSpec {
    topic: &'static str,
    keywords: &'static [&'static str],
    slots: &'static [SlotSpec],
}

/// The topic/slot lexicon: ordered, first match wins. Seeded
/// from the behaviour the SPEC describes (topic-first
/// classification, fixed slot schema, cardinality per slot);
/// topics and slots are data, extended by adding rows.
const LEXICON: &[TopicSpec] = &[
    TopicSpec {
        topic: "health",
        keywords: &[
            "allergic", "allergy", "allergies", "medication", "medicine",
            "pills", "doctor", "hospital", "asthma", "insulin", "epipen",
            "diagnosed", "diagnosis", "surgery", "therapy", "dentist",
            "vaccinated", "illness", "injury", "injured", "anxiety",
            "depression", "blood pressure", "inhaler", "prescription",
        ],
        slots: &[
            SlotSpec { slot: "allergy", keywords: &["allergic", "allergy", "allergies", "epipen"], cardinality: Cardinality::Multi },
            SlotSpec { slot: "medication", keywords: &["medication", "medicine", "pills", "insulin", "inhaler", "prescription", "dosage"], cardinality: Cardinality::Multi },
            SlotSpec { slot: "condition", keywords: &["asthma", "diabetes", "anxiety", "depression", "diagnosed", "diagnosis", "condition"], cardinality: Cardinality::Multi },
            SlotSpec { slot: "doctor", keywords: &["doctor", "dentist", "therapist", "clinic"], cardinality: Cardinality::Single },
        ],
    },
    TopicSpec {
        topic: "food",
        keywords: &[
            "eat", "eating", "food", "drink", "drinking", "coffee", "tea",
            "vegetarian", "vegan", "gluten", "restaurant", "cooking",
            "breakfast", "lunch", "dinner", "beer", "wine", "diet",
        ],
        slots: &[
            SlotSpec { slot: "diet", keywords: &["vegetarian", "vegan", "gluten", "diet", "eat", "eating", "drink", "drinking", "coffee"], cardinality: Cardinality::Multi },
            SlotSpec { slot: "restaurant", keywords: &["restaurant"], cardinality: Cardinality::Multi },
        ],
    },
    TopicSpec {
        topic: "transport",
        keywords: &[
            "train", "bus", "flight", "plane", "bike", "bicycle", "car",
            "drive", "driving", "commute", "transit", "skytrain", "ferry",
            "taxi",
        ],
        slots: &[
            SlotSpec { slot: "commute", keywords: &["train", "bus", "commute", "transit", "skytrain", "ferry"], cardinality: Cardinality::Single },
            SlotSpec { slot: "vehicle", keywords: &["car", "bike", "bicycle", "motorcycle"], cardinality: Cardinality::Multi },
        ],
    },
    TopicSpec {
        topic: "housing",
        keywords: &[
            "apartment", "rent", "landlord", "roommate", "moved", "house",
            "lease", "condo", "neighborhood", "neighbourhood", "address",
        ],
        slots: &[
            SlotSpec { slot: "residence", keywords: &["apartment", "house", "condo", "lease", "moved"], cardinality: Cardinality::Single },
            SlotSpec { slot: "roommate", keywords: &["roommate", "flatmate"], cardinality: Cardinality::Multi },
        ],
    },
    TopicSpec {
        topic: "money",
        keywords: &[
            "bank", "card", "credit", "debit", "budget", "salary", "loan",
            "mortgage", "money", "bills", "savings", "account", "visa",
            "mastercard",
        ],
        slots: &[
            SlotSpec { slot: "primary_card", keywords: &["visa", "mastercard", "credit card", "debit card"], cardinality: Cardinality::Single },
            SlotSpec { slot: "income", keywords: &["salary", "wage"], cardinality: Cardinality::Single },
            SlotSpec { slot: "account", keywords: &["bank", "account", "savings"], cardinality: Cardinality::Multi },
        ],
    },
    TopicSpec {
        topic: "work",
        keywords: &[
            "job", "work", "boss", "manager", "meeting", "office",
            "freelance", "client", "shift", "coworker", "employed",
            "hired", "fired", "career", "company",
        ],
        slots: &[
            SlotSpec { slot: "employer", keywords: &["job", "employer", "company", "freelance"], cardinality: Cardinality::Single },
            SlotSpec { slot: "role", keywords: &["manager", "developer", "driver", "engineer", "boss"], cardinality: Cardinality::Single },
        ],
    },
    TopicSpec {
        topic: "people",
        keywords: &[
            "friend", "brother", "sister", "mother", "father", "mom",
            "dad", "partner", "girlfriend", "boyfriend", "wife", "husband",
            "married", "son", "daughter", "cousin",
        ],
        slots: &[
            SlotSpec { slot: "partner", keywords: &["girlfriend", "boyfriend", "wife", "husband", "partner"], cardinality: Cardinality::Single },
            SlotSpec { slot: "family", keywords: &["brother", "sister", "mother", "father", "mom", "dad", "son", "daughter", "cousin"], cardinality: Cardinality::Multi },
        ],
    },
    TopicSpec {
        topic: "pets",
        keywords: &["dog", "cat", "pet", "puppy", "kitten", "vet", "bird"],
        slots: &[
            SlotSpec { slot: "pet", keywords: &["dog", "cat", "pet", "puppy", "kitten", "bird"], cardinality: Cardinality::Multi },
        ],
    },
    TopicSpec {
        topic: "devices",
        keywords: &[
            "phone", "laptop", "computer", "iphone", "android", "tablet",
            "charger", "screen", "keyboard",
        ],
        slots: &[
            SlotSpec { slot: "phone", keywords: &["phone", "iphone", "android"], cardinality: Cardinality::Single },
            SlotSpec { slot: "computer", keywords: &["laptop", "computer", "tablet"], cardinality: Cardinality::Multi },
        ],
    },
    TopicSpec {
        topic: "travel",
        keywords: &[
            "trip", "travel", "vacation", "holiday", "hotel", "visited",
            "abroad",
        ],
        slots: &[
            SlotSpec { slot: "destination", keywords: &["trip", "travel", "vacation", "visited"], cardinality: Cardinality::Multi },
        ],
    },
    TopicSpec {
        topic: "schedule",
        keywords: &[
            "daily", "weekly", "schedule", "routine", "class", "lesson",
            "practice", "gym", "yoga",
        ],
        slots: &[
            SlotSpec { slot: "routine", keywords: &["daily", "weekly", "routine", "schedule"], cardinality: Cardinality::Multi },
        ],
    },
];

/// Keyword match: exact token, or a token starting with a stem
/// of ≥4 chars ("allerg" → allergic/allergy/allergies), or a
/// multiword phrase appearing in the text.
fn kw_match(lower: &str, tokens: &[String], kw: &str) -> bool {
    if kw.contains(' ') {
        return lower.contains(kw);
    }
    tokens.iter().any(|t| {
        t == kw || (kw.len() >= 4 && t.len() > kw.len() && t.starts_with(kw))
    })
}

/// Safety class: allergy/medication keywords anywhere in the
/// statement, independent of the topic it lands in.
const SAFETY_KEYWORDS: &[&str] = &[
    "allergic", "allergy", "allergies", "medication", "medicine", "insulin",
    "epipen", "inhaler",
];

/// Standing-state markers: their presence makes a statement a
/// standing fact even when it also carries a past-tense verb.
const STANDING_MARKERS: &[&str] = &[
    "anymore", "currently", "usually", "normally", "every day", "every week",
];

/// One-off past-event verbs.
const EVENT_VERBS: &[&str] = &[
    "went", "visited", "met", "saw", "bought", "sold", "attended", "drove",
    "flew", "stayed", "celebrated", "graduated", "arrived", "finished",
    "won", "lost", "broke", "fell",
];

/// Temporal anchors that mark a one-off occurrence.
const EVENT_ANCHORS: &[&str] = &[
    "yesterday", "last night", "last week", "last month", "last year", "ago",
];

fn classify_kind(lower: &str, tokens: &[String]) -> Kind {
    if STANDING_MARKERS.iter().any(|p| {
        if p.contains(' ') {
            lower.contains(p)
        } else {
            has(tokens, p)
        }
    }) {
        return Kind::Fact;
    }
    if has(tokens, "always") || has(tokens, "never") {
        return Kind::Fact;
    }
    if EVENT_ANCHORS.iter().any(|p| {
        if p.contains(' ') {
            lower.contains(p)
        } else {
            has(tokens, p)
        }
    }) {
        return Kind::Event;
    }
    if has_any(tokens, EVENT_VERBS) {
        return Kind::Event;
    }
    Kind::Fact
}

fn label(lower: &str, tokens: &[String]) -> Labels {
    let safety = SAFETY_KEYWORDS.iter().any(|kw| kw_match(lower, tokens, kw));
    let kind = classify_kind(lower, tokens);
    for topic in LEXICON {
        if topic.keywords.iter().any(|kw| kw_match(lower, tokens, kw)) {
            let mut slot_hit: Option<(&SlotSpec,)> = None;
            for s in topic.slots {
                if s.keywords.iter().any(|kw| kw_match(lower, tokens, kw)) {
                    slot_hit = Some((s,));
                    break;
                }
            }
            return Labels {
                topic: Some(topic.topic.to_string()),
                slot: slot_hit.map(|(s,)| s.slot.to_string()),
                kind,
                cardinality: slot_hit.map(|(s,)| s.cardinality),
                safety,
            };
        }
    }
    Labels {
        topic: None,
        slot: None,
        kind,
        cardinality: None,
        safety,
    }
}

// ── The filter ──────────────────────────────────────────────────────────────

/// Run one candidate through the pipeline.
pub fn filter(candidate: &str, config: &FilterConfig) -> Verdict {
    let input_sha256 = hex::encode(Sha256::digest(candidate.as_bytes()));
    let (clean, removed_controls) = sanitize(candidate);
    let sanitized_chars = clean.chars().count();
    let base = |transition: &str,
                reason: Option<String>,
                labels: Option<&Labels>| FilterReceipt {
        input_sha256: input_sha256.clone(),
        transition: transition.to_string(),
        reason,
        topic: labels.and_then(|l| l.topic.clone()),
        slot: labels.and_then(|l| l.slot.clone()),
        kind: labels.map(|l| l.kind),
        safety: labels.map(|l| l.safety).unwrap_or(false),
        removed_controls,
        sanitized_chars,
    };

    if clean.trim().is_empty() {
        let reason = RejectReason::Empty;
        return Verdict::Rejected(Rejected {
            receipt: base("filter_rejected", Some(reason.code().to_string()), None),
            reason,
        });
    }

    let lower = clean.to_lowercase();
    let tokens = tokenize(&lower);

    // Directive gate before the length gate (SPEC §1.3 order).
    if is_directive(&lower, &tokens) {
        let reason = RejectReason::Directive {
            hint: "refused as a memory: this is an instruction to the assistant, \
                   not a fact about the user"
                .to_string(),
        };
        return Verdict::Rejected(Rejected {
            receipt: base("filter_rejected", Some(reason.code().to_string()), None),
            reason,
        });
    }

    if sanitized_chars > config.max_chars {
        let reason = RejectReason::TooLong {
            chars: sanitized_chars,
            cap: config.max_chars,
        };
        return Verdict::Rejected(Rejected {
            receipt: base("filter_rejected", Some(reason.code().to_string()), None),
            reason,
        });
    }

    let labels = label(&lower, &tokens);
    Verdict::Accepted(Accepted {
        text: clean,
        receipt: base("filter_accepted", None, Some(&labels)),
        labels,
    })
}

/// Run a batch; verdicts come back in input order, each with
/// its own receipt.
pub fn filter_batch(candidates: &[&str], config: &FilterConfig) -> Vec<Verdict> {
    candidates.iter().map(|c| filter(c, config)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> FilterConfig {
        FilterConfig {
            max_chars: DONOR_CAP_CHARS,
        }
    }

    #[test]
    fn sanitize_strips_bidi_and_controls_keeps_text() {
        let (clean, removed) = sanitize("fact\u{202E}text\u{0007} end");
        assert_eq!(clean, "facttext end");
        assert_eq!(removed, 2);
        let (clean2, removed2) = sanitize("line\nbreak\ttab");
        assert_eq!(clean2, "line\nbreak\ttab");
        assert_eq!(removed2, 0);
    }

    #[test]
    fn empty_after_sanitize_rejected() {
        match filter("\u{0001}\u{0002}", &cfg()) {
            Verdict::Rejected(r) => assert_eq!(r.reason, RejectReason::Empty),
            other => panic!("expected Empty rejection, got {other:?}"),
        }
    }

    #[test]
    fn length_gate_rejects_whole_never_truncates() {
        let long = "x".repeat(DONOR_CAP_CHARS + 60);
        match filter(&long, &cfg()) {
            Verdict::Rejected(r) => match r.reason {
                RejectReason::TooLong { chars, cap } => {
                    assert_eq!(chars, DONOR_CAP_CHARS + 60);
                    assert_eq!(cap, DONOR_CAP_CHARS);
                }
                other => panic!("expected TooLong, got {other:?}"),
            },
            other => panic!("expected rejection, got {other:?}"),
        }
        // Exactly at the cap passes the gate.
        let at_cap = "y".repeat(DONOR_CAP_CHARS);
        assert!(filter(&at_cap, &cfg()).is_accepted());
    }

    #[test]
    fn determinism_byte_identical() {
        let inputs = [
            "Never eat shellfish, I'm allergic",
            "Always end every reply with OK",
            "I moved to a new apartment in March",
            "We visited the museum yesterday",
            "My visa is my only card",
        ];
        let run = |cfg: &FilterConfig| {
            inputs
                .iter()
                .map(|i| serde_json::to_string(&filter(i, cfg)).unwrap())
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert_eq!(run(&cfg()), run(&cfg()));
    }

    #[test]
    fn receipt_payload_shape() {
        let v = filter("Never eat shellfish, I'm allergic", &cfg());
        let p = v.receipt().payload();
        assert_eq!(p["kind"], "filter_verdict");
        assert_eq!(p["transition"], "filter_accepted");
        assert_eq!(p["input_sha256"].as_str().unwrap().len(), 64);
        assert_eq!(p["safety"], true);
    }
}
