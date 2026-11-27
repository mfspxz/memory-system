//! The model extraction lane (C5 primary): a pinned model
//! call over org-035 `ref-model-call-live`. The model
//! PROPOSES; it never files. Its answer is parsed as a JSON
//! array of fact objects, each carrying a verbatim quote
//! (`span_text`) of the source — the deterministic validator
//! in the parent module then decides whether the quote is
//! real. A substituted model is reported on the outcome,
//! never silently accepted as the pinned one (org-035
//! doctrine, carried through).

use std::cell::RefCell;

use ref_model_call_live::{ChatMessage, ChatRequest, ModelCaller};
use serde::Deserialize;

use crate::{ExtractError, Extractor, LaneKind, RawProposal};

const SYSTEM_PROMPT: &str = "You extract atomic facts about the user from one message. \
Reply with ONLY a JSON array, no prose. Each element is an object with fields: \
\"text\" (the fact, one sentence, in the user's own words where possible), \
\"subject\" (who the fact is about), \"predicate\" (a short snake_case relation), \
\"object\" (the fact's value), and \"span_text\" (a VERBATIM substring of the message \
that the fact comes from — copy it exactly, character for character). \
If the message contains no facts about the user, reply with [].";

/// What the last model call actually did, in org-035's own
/// honesty fields.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelCallInfo {
    pub lane: String,
    pub model_requested: Option<String>,
    pub model_sent: String,
    pub model_served: Option<String>,
    pub substituted: bool,
}

#[derive(Debug, Deserialize)]
struct ModelFact {
    text: String,
    subject: String,
    predicate: String,
    object: String,
    span_text: String,
}

/// An extractor backed by a pinned org-035 caller. Generic
/// over the caller's transport / credentials / guard / sink
/// seams, exactly as org-035 composes them.
pub struct ModelExtractor<T, C, G, S> {
    caller: ModelCaller<T, C, G, S>,
    /// The pin: `"<lane>/<model-id>"`. A pin is a contract —
    /// org-035 attempts exactly that lane and model.
    pin: String,
    max_tokens: u32,
    last_call: RefCell<Option<ModelCallInfo>>,
}

impl<T, C, G, S> ModelExtractor<T, C, G, S> {
    pub fn new(caller: ModelCaller<T, C, G, S>, pin: impl Into<String>, max_tokens: u32) -> Self {
        ModelExtractor {
            caller,
            pin: pin.into(),
            max_tokens,
            last_call: RefCell::new(None),
        }
    }

    /// The org-035 caller, for receipt inspection by the owner.
    pub fn caller(&self) -> &ModelCaller<T, C, G, S> {
        &self.caller
    }

    /// Honesty fields of the most recent call, if one ran.
    pub fn last_call(&self) -> Option<ModelCallInfo> {
        self.last_call.borrow().clone()
    }
}

impl<T, C, G, S> Extractor for ModelExtractor<T, C, G, S>
where
    T: ref_https_transport::HttpsTransport + Send + Sync,
    C: ref_model_call_live::CredentialResolver,
    G: ref_model_call_live::CallGuard,
    S: ref_model_call_live::ReceiptSink<ref_model_call_live::CallReceipt>,
{
    fn lane(&self) -> LaneKind {
        LaneKind::Model
    }

    fn extract(&self, text: &str, _speaker: &str) -> Result<Vec<RawProposal>, ExtractError> {
        let req = ChatRequest::new(vec![
            ChatMessage::text("system", SYSTEM_PROMPT),
            ChatMessage::text("user", text),
        ])
        .model(self.pin.clone())
        .max_tokens(self.max_tokens)
        .purpose("mneme-extraction");
        let resp = self
            .caller
            .chat(&req)
            .map_err(|e| ExtractError::Lane(format!("model call: {e}")))?;
        *self.last_call.borrow_mut() = Some(ModelCallInfo {
            lane: resp.lane.clone(),
            model_requested: resp.model_requested.clone(),
            model_sent: resp.model_sent.clone(),
            model_served: resp.model_served.clone(),
            substituted: resp.substituted,
        });
        parse_model_facts(&resp.content, text)
    }
}

/// Parse the model's JSON array and locate each fact's
/// claimed quote in the source text. A fact whose quote is
/// not found verbatim is still returned — with the span it
/// would need — and the validator rejects it: parsing never
/// launders a fabricated citation into a plausible one.
fn parse_model_facts(content: &str, source: &str) -> Result<Vec<RawProposal>, ExtractError> {
    let start = content
        .find('[')
        .ok_or_else(|| ExtractError::BadModelOutput("no JSON array in model output".into()))?;
    let end = content
        .rfind(']')
        .ok_or_else(|| ExtractError::BadModelOutput("unterminated JSON array".into()))?;
    let facts: Vec<ModelFact> = serde_json::from_str(&content[start..=end])
        .map_err(|e| ExtractError::BadModelOutput(format!("parse: {e}")))?;
    let mut out = Vec::new();
    let mut cursor = 0usize;
    for f in facts {
        // Locate the claimed quote verbatim, in order.
        let span = match source[cursor..].find(&f.span_text) {
            Some(off) => {
                let s = cursor + off;
                cursor = s + f.span_text.len();
                (s, s + f.span_text.len())
            }
            None => match source.find(&f.span_text) {
                Some(s) => (s, s + f.span_text.len()),
                // Not present at all: a zero-width span at the
                // end — out of bounds for the quote by
                // construction, so validation rejects it.
                None => (source.len(), source.len()),
            },
        };
        out.push(RawProposal {
            text: f.text,
            subject: f.subject,
            predicate: Some(f.predicate),
            object_text: f.object,
            span_text: f.span_text,
            span,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_facts_and_locates_quotes() {
        let source = "I live in Vancouver and I am allergic to shellfish.";
        let content = r#"[{"text":"User lives in Vancouver","subject":"user","predicate":"lives_in","object":"Vancouver","span_text":"I live in Vancouver"}]"#;
        let props = parse_model_facts(content, source).unwrap();
        assert_eq!(props.len(), 1);
        assert_eq!(&source[props[0].span.0..props[0].span.1], "I live in Vancouver");
        assert_eq!(props[0].object_text, "Vancouver");
    }

    #[test]
    fn fabricated_quote_gets_an_unmatchable_span() {
        let source = "I live in Vancouver.";
        let content = r#"[{"text":"User lives in Toronto","subject":"user","predicate":"lives_in","object":"Toronto","span_text":"I live in Toronto"}]"#;
        let props = parse_model_facts(content, source).unwrap();
        assert_eq!(props[0].span, (source.len(), source.len()));
    }

    #[test]
    fn prose_around_json_is_tolerated_broken_json_is_not() {
        let ok = parse_model_facts("here you go: [] done", "anything").unwrap();
        assert!(ok.is_empty());
        assert!(parse_model_facts("no array here", "x").is_err());
    }
}
