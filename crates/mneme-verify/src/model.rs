//! The model verdict lane: a pinned org-035
//! `ref-model-call-live` caller asked one typed question —
//! does this span support this claim? The lane PROPOSES a
//! verdict for the semantic residue the deterministic
//! checks could not decide. It is never consulted on a
//! deterministic `verified` or `contradicted` outcome, its
//! verdict is receipted `claimed` (never `established`),
//! and org-035's honesty fields (requested / sent / served
//! / substituted) ride the receipt, so a substituted model
//! can never silently author a verdict.

use std::cell::RefCell;

use ref_model_call_live::{ChatMessage, ChatRequest, ModelCaller};
use serde::Deserialize;

use crate::{ClaimView, ModelCallInfo, ModelProposal, Verdict, VerdictLane};

const SYSTEM_PROMPT: &str = "You verify one memory assertion against the exact source \
span it cites. Reply with ONLY a JSON object, no prose: {\"verdict\": one of \
\"verified\" (the span supports the claim), \"contradicted\" (the span affirmatively \
disagrees with the claim), \"unverifiable\" (the span cannot decide), \"reason\": \
\"one sentence naming the evidence\"}. Judge ONLY from the span. If the span does \
not decide the claim, answer unverifiable — never guess.";

/// A verdict lane backed by a pinned org-035 caller.
/// Generic over the caller's transport / credentials /
/// guard / sink seams, exactly as org-035 composes them.
pub struct ModelVerdictLane<T, C, G, S> {
    caller: ModelCaller<T, C, G, S>,
    /// The pin: `"<lane>/<model-id>"`. A pin is a contract —
    /// org-035 attempts exactly that lane and model.
    pin: String,
    max_tokens: u32,
    last_call: RefCell<Option<ModelCallInfo>>,
}

impl<T, C, G, S> ModelVerdictLane<T, C, G, S> {
    pub fn new(caller: ModelCaller<T, C, G, S>, pin: impl Into<String>, max_tokens: u32) -> Self {
        ModelVerdictLane {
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

#[derive(Debug, Deserialize)]
struct ModelVerdict {
    verdict: String,
    reason: String,
}

impl<T, C, G, S> VerdictLane for ModelVerdictLane<T, C, G, S>
where
    T: ref_https_transport::HttpsTransport + Send + Sync,
    C: ref_model_call_live::CredentialResolver,
    G: ref_model_call_live::CallGuard,
    S: ref_model_call_live::ReceiptSink<ref_model_call_live::CallReceipt>,
{
    fn propose(&self, span_text: &str, claim: &ClaimView) -> Result<Option<ModelProposal>, String> {
        let user = format!(
            "SPAN:\n{span_text}\n\nCLAIM: {} — {} — {}",
            claim.subject, claim.predicate, claim.object
        );
        let req = ChatRequest::new(vec![
            ChatMessage::text("system", SYSTEM_PROMPT),
            ChatMessage::text("user", user),
        ])
        .model(self.pin.clone())
        .max_tokens(self.max_tokens)
        .purpose("mneme-verification");
        let resp = self
            .caller
            .chat(&req)
            .map_err(|e| format!("model call: {e}"))?;
        let call = ModelCallInfo {
            lane: resp.lane.clone(),
            model_requested: resp.model_requested.clone(),
            model_sent: resp.model_sent.clone(),
            model_served: resp.model_served.clone(),
            substituted: resp.substituted,
        };
        *self.last_call.borrow_mut() = Some(call.clone());
        let parsed = parse_model_verdict(&resp.content)?;
        Ok(Some(ModelProposal {
            verdict: parsed.0,
            reason: parsed.1,
            call: Some(call),
        }))
    }
}

/// Parse the lane's JSON verdict object. Anything else is
/// an error the caller records — an unparseable answer is
/// never laundered into a verdict.
fn parse_model_verdict(content: &str) -> Result<(Verdict, String), String> {
    let start = content
        .find('{')
        .ok_or_else(|| "no JSON object in model output".to_string())?;
    let end = content
        .rfind('}')
        .ok_or_else(|| "unterminated JSON object in model output".to_string())?;
    let v: ModelVerdict = serde_json::from_str(&content[start..=end])
        .map_err(|e| format!("parse model verdict: {e}"))?;
    let verdict = match v.verdict.as_str() {
        "verified" => Verdict::Verified,
        "contradicted" => Verdict::Contradicted,
        "unverifiable" => Verdict::Unverifiable,
        other => return Err(format!("unknown verdict {other:?} in model output")),
    };
    Ok((verdict, v.reason))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_verdict_objects() {
        let (v, r) = parse_model_verdict(
            "here: {\"verdict\":\"contradicted\",\"reason\":\"span says 450, claim says 500\"} done",
        )
        .unwrap();
        assert_eq!(v, Verdict::Contradicted);
        assert!(r.contains("450"));
    }

    #[test]
    fn broken_output_is_an_error_not_a_verdict() {
        assert!(parse_model_verdict("no object here").is_err());
        assert!(parse_model_verdict("{\"verdict\":\"sure\",\"reason\":\"x\"}").is_err());
    }
}
