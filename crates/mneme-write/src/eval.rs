//! Fact-level F1 measurement for extraction lanes.
//!
//! The donor's extraction numbers (whole messages 0.11 →
//! rule-split 0.51 → model-extracted 0.78) are fact-level
//! F1: predicted facts matched against gold facts. The
//! matcher here is deterministic: two facts match when the
//! Jaccard similarity of their lowercase token sets is at
//! least the caller's threshold; matching is greedy,
//! best-first, one gold fact consumed per prediction.
//! Micro-averaged over cases.

use std::collections::HashSet;

fn token_set(text: &str) -> HashSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|t| !t.is_empty() && *t != "'")
        .map(|t| t.trim_matches('\'').to_string())
        .filter(|t| !t.is_empty())
        .collect()
}

fn jaccard(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count() as f64;
    let union = a.union(b).count() as f64;
    inter / union
}

/// Counts from one scored run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct F1Counts {
    pub tp: usize,
    pub fp: usize,
    pub fn_: usize,
}

impl F1Counts {
    pub fn precision(&self) -> f64 {
        if self.tp + self.fp == 0 {
            0.0
        } else {
            self.tp as f64 / (self.tp + self.fp) as f64
        }
    }
    pub fn recall(&self) -> f64 {
        if self.tp + self.fn_ == 0 {
            0.0
        } else {
            self.tp as f64 / (self.tp + self.fn_) as f64
        }
    }
    pub fn f1(&self) -> f64 {
        let (p, r) = (self.precision(), self.recall());
        if p + r == 0.0 {
            0.0
        } else {
            2.0 * p * r / (p + r)
        }
    }
}

/// Score predicted facts against gold facts for one message.
pub fn score_case(gold: &[String], predicted: &[String], threshold: f64) -> F1Counts {
    let gold_sets: Vec<HashSet<String>> = gold.iter().map(|g| token_set(g)).collect();
    let pred_sets: Vec<HashSet<String>> = predicted.iter().map(|p| token_set(p)).collect();
    // All candidate pairs, best similarity first.
    let mut pairs: Vec<(usize, usize, f64)> = Vec::new();
    for (pi, ps) in pred_sets.iter().enumerate() {
        for (gi, gs) in gold_sets.iter().enumerate() {
            let sim = jaccard(ps, gs);
            if sim >= threshold {
                pairs.push((pi, gi, sim));
            }
        }
    }
    pairs.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
    let mut used_pred = vec![false; predicted.len()];
    let mut used_gold = vec![false; gold.len()];
    let mut tp = 0usize;
    for (pi, gi, _) in pairs {
        if !used_pred[pi] && !used_gold[gi] {
            used_pred[pi] = true;
            used_gold[gi] = true;
            tp += 1;
        }
    }
    F1Counts {
        tp,
        fp: predicted.len() - tp,
        fn_: gold.len() - tp,
    }
}

/// Micro-averaged counts over many (gold, predicted) cases.
pub fn score_cases(cases: &[(Vec<String>, Vec<String>)], threshold: f64) -> F1Counts {
    let mut total = F1Counts {
        tp: 0,
        fp: 0,
        fn_: 0,
    };
    for (gold, pred) in cases {
        let c = score_case(gold, pred, threshold);
        total.tp += c.tp;
        total.fp += c.fp;
        total.fn_ += c.fn_;
    }
    total
}

/// The seeded splitter eval: chat messages with the facts a
/// careful human would list from them, stated close to the
/// message's own words (the donor's rule-split F1 was
/// computed against statement-shaped gold facts). Used by
/// the acceptance tests to state the fallback lane's
/// measured F1 on this set — a local measurement, not the
/// donor's LongMemEval number.
pub fn seeded_splitter_cases() -> Vec<(String, Vec<String>)> {
    let case = |msg: &str, gold: &[&str]| {
        (
            msg.to_string(),
            gold.iter().map(|g| g.to_string()).collect::<Vec<_>>(),
        )
    };
    vec![
        case(
            "Can you suggest a stretching routine? Oh and I finally switched to the night shift last month.",
            &["I finally switched to the night shift last month"],
        ),
        case(
            "I moved to a new apartment in March. My landlord is a guy named Doug.",
            &[
                "I moved to a new apartment in March",
                "My landlord is a guy named Doug",
            ],
        ),
        case(
            "Thanks for the help yesterday! I am allergic to shellfish and I take my insulin every morning.",
            &[
                "I am allergic to shellfish",
                "I take my insulin every morning",
            ],
        ),
        case(
            "What time does the pharmacy close? I need to pick up my prescription on Friday.",
            &["I need to pick up my prescription on Friday"],
        ),
        case(
            "We are adopting a dog in June. My partner and I live near Commercial Drive.",
            &[
                "We are adopting a dog in June",
                "My partner and I live near Commercial Drive",
            ],
        ),
        case(
            "I sold my car last week and now I ride my bike to work every day.",
            &["I sold my car last week and now I ride my bike to work every day"],
        ),
        case(
            "Please remind me to call the dentist. My dentist is Dr. Patel and my next cleaning is in October.",
            &[
                "My dentist is Dr. Patel",
                "My next cleaning is in October",
            ],
        ),
        case(
            "How do I reset my router? Also I changed my phone number to the new one last week.",
            &["I changed my phone number to the new one last week"],
        ),
        case(
            "I work as a pedicab driver downtown. I usually start my shift at six in the evening.",
            &[
                "I work as a pedicab driver downtown",
                "I usually start my shift at six in the evening",
            ],
        ),
        case(
            "My brother lives in Calgary now. He says the winters there are brutal this year.",
            &["My brother lives in Calgary now"],
        ),
        case(
            "I quit drinking coffee last month and I feel much better in the mornings.",
            &["I quit drinking coffee last month and I feel much better in the mornings"],
        ),
        case(
            "Can you help me write an email? I need to tell my boss that I am taking Friday off.",
            &["I am taking Friday off"],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_facts_match() {
        let c = score_case(
            &["I live in Vancouver".to_string()],
            &["I live in Vancouver".to_string()],
            0.5,
        );
        assert_eq!((c.tp, c.fp, c.fn_), (1, 0, 0));
        assert_eq!(c.f1(), 1.0);
    }

    #[test]
    fn unrelated_facts_do_not_match() {
        let c = score_case(
            &["I live in Vancouver".to_string()],
            &["My cat is named Beans".to_string()],
            0.5,
        );
        assert_eq!((c.tp, c.fp, c.fn_), (0, 1, 1));
    }
}
