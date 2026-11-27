//! The deterministic rule-splitter (C5 fallback lane).
//!
//! Behavior (SPEC §1.3.6, donor rule-splitter class): split a
//! message into its sentences — on end punctuation and line
//! breaks — and keep the sentences that speak about the user
//! in the first person, are not questions, and do not open
//! with a request to the assistant. If nothing survives and
//! the caller allows it, the whole text is the one statement
//! (degraded, but the raw truth still yields a candidate).
//! No model, no clock: the same input always yields the same
//! statements, each carrying its byte span in the input.

use crate::{ExtractError, Extractor, LaneKind, RawProposal};

/// Caller-supplied splitter knobs. No `Default`: the caller
/// states its minimum statement size and fallback posture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitterConfig {
    /// Minimum length of a kept statement, in characters.
    pub min_chars: usize,
    /// When no sentence survives the keep rules, emit the
    /// whole (trimmed) text as a single statement.
    pub keep_all_if_none: bool,
}

pub struct RuleSplitter {
    config: SplitterConfig,
}

impl RuleSplitter {
    pub fn new(config: SplitterConfig) -> Self {
        RuleSplitter { config }
    }

    /// Split `text` into kept statements with byte spans.
    pub fn statements(&self, text: &str) -> Vec<(String, usize, usize)> {
        let mut kept = Vec::new();
        for (seg, start) in sentence_segments(text) {
            let (stmt, s, _e) = trim_segment(seg, start);
            if stmt.chars().count() < self.config.min_chars {
                continue;
            }
            if stmt.ends_with('?') {
                continue;
            }
            let lower = stmt.to_lowercase();
            if opens_with_request(&lower) {
                continue;
            }
            if !has_first_person(&lower) {
                continue;
            }
            kept.push((stmt.to_string(), s, s + stmt.len()));
        }
        if kept.is_empty() && self.config.keep_all_if_none {
            let (whole, s, _e) = trim_segment(text, 0);
            if !whole.is_empty() {
                return vec![(whole.to_string(), s, s + whole.len())];
            }
        }
        kept
    }
}

impl Extractor for RuleSplitter {
    fn lane(&self) -> LaneKind {
        LaneKind::RuleSplitter
    }

    fn extract(&self, text: &str, speaker: &str) -> Result<Vec<RawProposal>, ExtractError> {
        Ok(self
            .statements(text)
            .into_iter()
            .map(|(stmt, s, e)| RawProposal {
                text: stmt.clone(),
                subject: speaker.to_string(),
                predicate: None,
                object_text: stmt.clone(),
                span_text: stmt,
                span: (s, e),
            })
            .collect())
    }
}

/// Sentence segments of `text`: a segment ends after one of
/// `. ! ?` followed by whitespace or end-of-text, or at a line
/// break. Returns (segment, byte offset of segment start).
/// The end punctuation stays inside its segment.
fn sentence_segments(text: &str) -> Vec<(&str, usize)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' {
            if i > start {
                out.push((&text[start..i], start));
            }
            // A run of line breaks is one boundary.
            while i < bytes.len() && bytes[i] == b'\n' {
                i += 1;
            }
            start = i;
            continue;
        }
        if b == b'.' || b == b'!' || b == b'?' {
            let next = i + 1;
            if next >= bytes.len() || bytes[next].is_ascii_whitespace() {
                out.push((&text[start..=i], start));
                i = next;
                while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t' || bytes[i] == b'\r') {
                    i += 1;
                }
                start = i;
                continue;
            }
        }
        i += 1;
    }
    if start < bytes.len() {
        out.push((&text[start..], start));
    }
    out.into_iter().filter(|(s, _)| !s.trim().is_empty()).collect()
}

/// Trim the donor's edge set (space, dash, en dash, bullet,
/// star, tab) from both ends of a segment. Returns the trimmed
/// text and its byte range within the original input.
fn trim_segment(seg: &str, base: usize) -> (&str, usize, usize) {
    fn trimmable(c: char) -> bool {
        matches!(c, ' ' | '-' | '\u{2013}' | '\u{2022}' | '*' | '\t' | '\r')
    }
    let mut start = 0usize;
    for (i, c) in seg.char_indices() {
        if trimmable(c) {
            start = i + c.len_utf8();
        } else {
            break;
        }
    }
    let mut end = seg.len();
    for (i, c) in seg.char_indices().rev() {
        if trimmable(c) {
            end = i;
        } else {
            break;
        }
    }
    if start > end {
        return ("", base, base);
    }
    (&seg[start..end], base + start, base + end)
}

/// First-person markers, matched as whole tokens.
const FIRST_PERSON: &[&str] = &[
    "i", "i'm", "im", "i've", "ive", "i'd", "i'll", "my", "me", "mine", "myself", "we", "we're",
    "we've", "our", "us",
];

/// Single words that, opening a statement, mark it as a
/// question, a request, or chatter rather than a fact.
const REQUEST_LEADS: &[&str] = &[
    "can", "could", "would", "will", "do", "does", "did", "is", "are", "what", "how", "which",
    "where", "when", "why", "who", "any", "please", "thanks", "thank", "that's", "that", "great",
    "ok", "okay", "sure", "yes", "no", "hi", "hello", "hey", "suggest", "recommend",
];

/// Phrases that, opening a statement, mark a request for help
/// or advice rather than a statement of fact.
const REQUEST_PHRASES: &[&str] = &[
    "also, can",
    "also, could",
    "also can",
    "also could",
    "i was wondering",
    "i wonder",
    "i'd like you",
    "i'd like some",
    "i'd love some",
    "i'd love help",
    "i'd love your",
    "i need help",
    "i need some help",
    "i need advice",
    "i need some advice",
    "i need tips",
    "i need ideas",
    "i want help",
    "i want some help",
    "i want advice",
    "i want some advice",
    "i want tips",
    "i want ideas",
    "let me know",
    "tell me",
    "give me",
    "help me",
];

fn tokens(lower: &str) -> Vec<String> {
    lower
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|t| !t.is_empty() && *t != "'")
        .map(|t| t.trim_matches('\'').to_string())
        .filter(|t| !t.is_empty())
        .collect()
}

fn has_first_person(lower: &str) -> bool {
    tokens(lower).iter().any(|t| FIRST_PERSON.contains(&t.as_str()))
}

fn opens_with_request(lower: &str) -> bool {
    if REQUEST_PHRASES.iter().any(|p| lower.starts_with(p)) {
        return true;
    }
    match tokens(lower).first() {
        Some(first) => REQUEST_LEADS.contains(&first.as_str()),
        None => false,
    }
}

/// First-person test shared with the validator: does this
/// text speak in the first person? Used to distinguish a
/// user-stated statement from an extractor inference.
pub(crate) fn speaks_first_person(text: &str) -> bool {
    has_first_person(&text.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn splitter() -> RuleSplitter {
        RuleSplitter::new(SplitterConfig {
            min_chars: 15,
            keep_all_if_none: true,
        })
    }

    #[test]
    fn splits_and_keeps_first_person_facts() {
        let text = "Can you suggest a stretching routine? Oh and I finally switched to the night shift last month. My knee still hurts when it rains.";
        let stmts = splitter().statements(text);
        assert_eq!(stmts.len(), 2);
        assert_eq!(stmts[0].0, "Oh and I finally switched to the night shift last month.");
        assert_eq!(stmts[1].0, "My knee still hurts when it rains.");
        for (stmt, s, e) in &stmts {
            assert_eq!(&text[*s..*e], stmt);
        }
    }

    #[test]
    fn questions_and_requests_dropped() {
        let text = "What time does the clinic open? Please remind me about the appointment. I moved to a new apartment in March.";
        let stmts = splitter().statements(text);
        assert_eq!(stmts.len(), 1);
        assert_eq!(stmts[0].0, "I moved to a new apartment in March.");
    }

    #[test]
    fn whole_text_fallback_when_nothing_first_person() {
        let text = "The meeting is moved to Friday afternoon.";
        let stmts = splitter().statements(text);
        assert_eq!(stmts.len(), 1);
        assert_eq!(stmts[0].0, text);
    }

    #[test]
    fn short_fragments_dropped() {
        let text = "I ate. My brother lives in Calgary now and works nights.";
        let stmts = splitter().statements(text);
        assert_eq!(stmts.len(), 1);
        assert!(stmts[0].0.starts_with("My brother"));
    }

    #[test]
    fn newline_boundaries() {
        let text = "I sold my car last week\nWe are adopting a dog in June";
        let stmts = splitter().statements(text);
        assert_eq!(stmts.len(), 2);
    }
}
