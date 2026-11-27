//! Tokenization, shared with the bench baselines so arms are
//! comparable: lowercase, split on non-alphanumerics.

pub fn tokenize(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_string())
        .collect()
}

/// English function words. A token on this list is never a
/// "specific" (trusted-lexical / decider) signal. Deliberately
/// small: specificity is mostly carried by document
/// frequency; this list only removes the words that are
/// frequent in questions but meaningless as topic evidence.
pub const STOPWORDS: &[&str] = &[
    "a", "an", "the", "i", "me", "my", "we", "our", "you", "your", "he", "she", "it", "its",
    "they", "them", "their", "is", "am", "are", "was", "were", "be", "been", "being", "do",
    "does", "did", "have", "has", "had", "having", "what", "which", "who", "whom", "when",
    "where", "why", "how", "this", "that", "these", "those", "there", "here", "and", "or",
    "but", "if", "then", "else", "of", "at", "by", "for", "with", "about", "to", "from",
    "in", "on", "into", "over", "under", "after", "before", "between", "through", "during",
    "each", "other", "some", "any", "no", "not", "only", "so", "than", "too", "very", "can",
    "will", "just", "now", "still", "also", "as",
];

pub fn is_stopword(t: &str) -> bool {
    STOPWORDS.contains(&t)
}

/// A token that can carry topic evidence: not a stopword, and
/// either at least two characters or a bare number (numbers
/// are facts in this corpus — "8:15", "iphone 12").
pub fn is_content(t: &str) -> bool {
    !is_stopword(t) && (t.chars().count() >= 2 || t.bytes().all(|b| b.is_ascii_digit()))
}
