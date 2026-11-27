//! WO-M07 rerank stage (SPEC §1.4 step 6): a caller-
//! supplied reranker reorders the fused top-N candidates
//! before the pipeline's final cut. The stage sits behind
//! a seam — [`Reranker`] — so a real cross-encoder model
//! (local or a pinned org-035 lane) drops in later without
//! pipeline changes. The scorer shipped in this unit is
//! [`ProxyReranker`]: a deterministic, offline PROXY for a
//! cross-encoder, built from query–candidate interaction
//! features. It is not a cross-encoder model and is never
//! described as one; it exists because the bench forbids
//! live model calls, and because a measured proxy delta is
//! the honest v1 answer to whether interaction features
//! earn the stage its place.
//!
//! What a reranker may see is the security boundary
//! (Amendment §A5.5, WO-A02): a reranker reads candidates
//! only through [`CandidateView`], and the estate's read
//! paths implement that view on exactly two types —
//! [`FusedCandidate`], constructed inside this crate's
//! pipeline from candidates the pool/view filter already
//! admitted, and `ProjectedHit` in mneme-perspective,
//! whose payload is band-shaped by a grant-scoped
//! projection. There is no constructor by which a caller
//! can hand the reranker arbitrary store text: if it was
//! not admitted by the fused pipeline or by a projection,
//! it cannot be reranked, because it cannot be presented.
//!
//! Degradation (SPEC §1.4 step 6): a reranker that returns
//! anything other than a true permutation of its input is
//! treated as down — the fused order stands, unchanged.
//! [`validate_order`] is the check both read paths apply.

use crate::text;
use std::collections::HashSet;

/// The only surface a reranker can read. Implemented by
/// the pipeline's own candidate type and by the
/// projection layer's hit type — see the module docs.
pub trait CandidateView {
    fn key(&self) -> &str;
    /// The candidate's text as admitted by the stage that
    /// produced it (full text from the pipeline; full or
    /// card form from a projection, per its band).
    fn text(&self) -> &str;
    /// The fused pipeline score that ordered this
    /// candidate before reranking.
    fn fused_score(&self) -> f64;
}

/// A pipeline candidate, built only inside this crate's
/// read path from documents the pool (and, on a projected
/// read, the view) already admitted. The fields are
/// private and there is no public constructor: provenance
/// is the type.
pub struct FusedCandidate {
    key: String,
    assertion_id: String,
    text: String,
    fused_score: f64,
}

impl FusedCandidate {
    pub(crate) fn new(key: String, assertion_id: String, text: String, fused_score: f64) -> Self {
        FusedCandidate {
            key,
            assertion_id,
            text,
            fused_score,
        }
    }

    pub fn assertion_id(&self) -> &str {
        &self.assertion_id
    }
}

impl CandidateView for FusedCandidate {
    fn key(&self) -> &str {
        &self.key
    }
    fn text(&self) -> &str {
        &self.text
    }
    fn fused_score(&self) -> f64 {
        self.fused_score
    }
}

/// The rerank seam. `order` receives the candidates in
/// fused order (slice position is the fused rank) and
/// returns a permutation of slice indices, best first.
/// Anything else — wrong length, duplicates, out of
/// range — is a down reranker; callers fall back to the
/// fused order via [`validate_order`].
pub trait Reranker {
    fn order(&self, query: &str, candidates: &[&dyn CandidateView]) -> Vec<usize>;
}

/// Check that `order` is a true permutation of `0..n`;
/// return it owned when it is, `None` when the reranker
/// is to be treated as down.
pub fn validate_order(order: &[usize], n: usize) -> Option<Vec<usize>> {
    if order.len() != n {
        return None;
    }
    let mut seen = vec![false; n];
    for &k in order {
        if k >= n || seen[k] {
            return None;
        }
        seen[k] = true;
    }
    Some(order.to_vec())
}

// ── deterministic cross-encoder proxy ───────────────────────────────────────

/// Feature weights for [`ProxyReranker`]. Caller data,
/// like every policy in this crate: no `Default` impl
/// exists, and the crate ships no thresholds of its own.
/// The bench's frozen values are calibrated on the donor
/// dev split only (see the WO-M07 receipt).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProxyConfig {
    /// Longest shared contiguous run of query content
    /// tokens inside the candidate's content sequence,
    /// as a fraction of the query's content length.
    pub w_phrase: f64,
    /// Idf-weighted coverage of the query's content
    /// tokens (idf computed over the candidate slice
    /// itself — the pool the reranker was handed).
    pub w_coverage: f64,
    /// Dice coefficient over content-token sets.
    pub w_dice: f64,
    /// Coverage of the query's content-token bigrams.
    pub w_bigram: f64,
    /// Agreement on temporal tokens (digit tokens and
    /// month names): fraction of the query's temporal
    /// tokens present in the candidate.
    pub w_temporal: f64,
    /// Penalty when both sides carry temporal tokens and
    /// share none (a confidently different number/date).
    pub w_conflict: f64,
    /// Penalty when exactly one side carries a negation
    /// marker while the two share topic tokens.
    pub w_negation: f64,
    /// The fused score, min-max normalized over the
    /// slice, kept as a prior so interaction evidence
    /// reorders the fused list rather than replacing it.
    pub w_fused: f64,
}

const MONTHS: &[&str] = &[
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

const NEGATION: &[&str] = &[
    "not",
    "no",
    "never",
    "anymore",
    "stopped",
    "quit",
    "without",
    "none",
    "nothing",
    "nor",
    "cannot",
    "dropped",
    "deleted",
];

fn is_temporal(t: &str) -> bool {
    t.bytes().any(|b| b.is_ascii_digit()) || MONTHS.contains(&t)
}

fn has_negation(tokens: &HashSet<String>) -> bool {
    NEGATION.iter().any(|m| tokens.contains(*m))
}

struct Analyzed {
    content_seq: Vec<String>,
    content: HashSet<String>,
    temporal: HashSet<String>,
    negated: bool,
}

fn analyze(text: &str) -> Analyzed {
    let tokens = text::tokenize(text);
    let content_seq: Vec<String> = tokens
        .iter()
        .filter(|t| text::is_content(t))
        .cloned()
        .collect();
    let content: HashSet<String> = content_seq.iter().cloned().collect();
    let temporal: HashSet<String> = tokens.iter().filter(|t| is_temporal(t)).cloned().collect();
    let all: HashSet<String> = tokens.into_iter().collect();
    Analyzed {
        content_seq,
        content,
        temporal,
        negated: has_negation(&all),
    }
}

/// Longest contiguous run of `needle` appearing as a
/// contiguous run inside `hay` (token sequences).
fn longest_run(needle: &[String], hay: &[String]) -> usize {
    if needle.is_empty() || hay.is_empty() {
        return 0;
    }
    let mut best = 0usize;
    let mut prev = vec![0usize; needle.len() + 1];
    for h in hay {
        let mut cur = vec![0usize; needle.len() + 1];
        for (j, n) in needle.iter().enumerate() {
            if *n == *h {
                cur[j + 1] = prev[j] + 1;
                best = best.max(cur[j + 1]);
            }
        }
        prev = cur;
    }
    best
}

fn bigrams(seq: &[String]) -> HashSet<(&str, &str)> {
    seq.windows(2).map(|w| (w[0].as_str(), w[1].as_str())).collect()
}

/// The deterministic cross-encoder proxy: interaction
/// features only, computed from the query, the candidate
/// text, and statistics of the candidate slice itself.
/// Same inputs → same scores → same order, always.
pub struct ProxyReranker {
    config: ProxyConfig,
}

impl ProxyReranker {
    pub fn new(config: ProxyConfig) -> Self {
        ProxyReranker { config }
    }

    pub fn config(&self) -> ProxyConfig {
        self.config
    }

    /// Proxy score per candidate, in slice order. Exposed
    /// for tests and receipts; [`Reranker::order`] is the
    /// pipeline-facing surface.
    pub fn scores(&self, query: &str, candidates: &[&dyn CandidateView]) -> Vec<f64> {
        let q = analyze(query);
        let cands: Vec<Analyzed> = candidates.iter().map(|c| analyze(c.text())).collect();
        let n = candidates.len() as f64;

        // Idf over the candidate slice (the pool handed to
        // the reranker — no wider corpus is consulted).
        let idf = |t: &str| -> f64 {
            let df = cands.iter().filter(|c| c.content.contains(t)).count() as f64;
            1.0 + (n - df + 0.5) / (df + 0.5)
        };
        let q_idf_total: f64 = q.content.iter().map(|t| idf(t)).sum();
        let q_bigrams = bigrams(&q.content_seq);

        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for c in candidates {
            lo = lo.min(c.fused_score());
            hi = hi.max(c.fused_score());
        }
        let span = hi - lo;

        let cfg = self.config;
        candidates
            .iter()
            .zip(cands.iter())
            .map(|(c, a)| {
                let shared: Vec<&String> = q.content.intersection(&a.content).collect();
                let phrase = if q.content_seq.is_empty() {
                    0.0
                } else {
                    longest_run(&q.content_seq, &a.content_seq) as f64 / q.content_seq.len() as f64
                };
                let coverage = if q_idf_total > 0.0 {
                    shared.iter().map(|t| idf(t)).sum::<f64>() / q_idf_total
                } else {
                    0.0
                };
                let dice = if q.content.is_empty() && a.content.is_empty() {
                    0.0
                } else {
                    2.0 * shared.len() as f64 / (q.content.len() + a.content.len()) as f64
                };
                let bigram = if q_bigrams.is_empty() {
                    0.0
                } else {
                    let cb = bigrams(&a.content_seq);
                    q_bigrams.intersection(&cb).count() as f64 / q_bigrams.len() as f64
                };
                let (temporal, conflict) = if q.temporal.is_empty() {
                    (0.0, 0.0)
                } else {
                    let agree =
                        q.temporal.intersection(&a.temporal).count() as f64 / q.temporal.len() as f64;
                    let conflict =
                        if agree == 0.0 && !a.temporal.is_empty() {
                            1.0
                        } else {
                            0.0
                        };
                    (agree, conflict)
                };
                let negation = if q.negated != a.negated && !shared.is_empty() {
                    1.0
                } else {
                    0.0
                };
                let fused_norm = if span > 0.0 {
                    (c.fused_score() - lo) / span
                } else {
                    0.0
                };
                cfg.w_phrase * phrase
                    + cfg.w_coverage * coverage
                    + cfg.w_dice * dice
                    + cfg.w_bigram * bigram
                    + cfg.w_temporal * temporal
                    + cfg.w_fused * fused_norm
                    - cfg.w_conflict * conflict
                    - cfg.w_negation * negation
            })
            .collect()
    }
}

impl Reranker for ProxyReranker {
    fn order(&self, query: &str, candidates: &[&dyn CandidateView]) -> Vec<usize> {
        let scores = self.scores(query, candidates);
        let mut idx: Vec<usize> = (0..candidates.len()).collect();
        // Best first; ties keep fused order (slice index).
        idx.sort_by(|&a, &b| {
            scores[b]
                .partial_cmp(&scores[a])
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.cmp(&b))
        });
        idx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> ProxyConfig {
        ProxyConfig {
            w_phrase: 1.0,
            w_coverage: 1.5,
            w_dice: 0.5,
            w_bigram: 0.75,
            w_temporal: 1.0,
            w_conflict: 1.0,
            w_negation: 0.75,
            w_fused: 0.5,
        }
    }

    fn cand(key: &str, text: &str, fused: f64) -> FusedCandidate {
        FusedCandidate::new(key.into(), format!("asrt:{key}"), text.into(), fused)
    }

    fn views(cands: &[FusedCandidate]) -> Vec<&dyn CandidateView> {
        cands.iter().map(|c| c as &dyn CandidateView).collect()
    }

    #[test]
    fn validate_order_accepts_only_permutations() {
        assert_eq!(validate_order(&[2, 0, 1], 3), Some(vec![2, 0, 1]));
        assert_eq!(validate_order(&[0, 0, 1], 3), None);
        assert_eq!(validate_order(&[0, 1], 3), None);
        assert_eq!(validate_order(&[0, 1, 3], 3), None);
        assert_eq!(validate_order(&[], 0), Some(vec![]));
    }

    #[test]
    fn phrase_and_coverage_beat_loose_overlap() {
        let cands = vec![
            cand("loose", "Shellfish appears in many dishes at the market", 0.90),
            cand("exact", "Zack is allergic to shellfish", 0.10),
        ];
        let r = ProxyReranker::new(cfg());
        let order = r.order("What is Zack allergic to?", &views(&cands));
        assert_eq!(order[0], 1, "the exact-phrase candidate must win over fused order");
    }

    #[test]
    fn temporal_conflict_is_penalized() {
        // The query names 8:15; candidate b names a
        // different time with a higher fused score.
        let cands = vec![
            cand("wrong-time", "The train station cafe opens at 9:30 on Sundays", 0.95),
            cand("right-time", "Always take the 8:15 train to work", 0.20),
        ];
        let r = ProxyReranker::new(cfg());
        let order = r.order("Which train do I take at 8:15?", &views(&cands));
        assert_eq!(order[0], 1);
    }

    #[test]
    fn negation_mismatch_is_penalized() {
        let cands = vec![
            cand("habit", "I drink coffee every morning before work", 0.95),
            cand("quit", "I don't drink coffee anymore, switched to tea", 0.20),
        ];
        let r = ProxyReranker::new(cfg());
        let order = r.order("What don't I drink anymore?", &views(&cands));
        assert_eq!(order[0], 1);
    }

    #[test]
    fn deterministic_and_ties_keep_fused_order() {
        let cands = vec![
            cand("a", "The rent for the studio is due monthly", 0.5),
            cand("b", "The rent for the studio is due monthly", 0.5),
        ];
        let r = ProxyReranker::new(cfg());
        let v = views(&cands);
        let o1 = r.order("What is the rent for the studio?", &v);
        let o2 = r.order("What is the rent for the studio?", &v);
        assert_eq!(o1, o2);
        assert_eq!(o1, vec![0, 1], "identical candidates keep fused order");
    }
}
