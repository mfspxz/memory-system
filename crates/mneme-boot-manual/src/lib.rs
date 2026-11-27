//! `mneme-boot-manual` — the production `ManualResolver` for
//! `mneme-boot`, backed by `mneme-manual`'s catalog.
//!
//! Dependency direction: `mneme-boot` defines the
//! [`ManualResolver`] trait and depends on nothing manual-side;
//! `mneme-manual` indexes and resolves the forged-manual corpus
//! and knows nothing of boot. This adapter is the only crate
//! that depends on both.
//!
//! Delivery shape — by reference, bounded excerpt. A real
//! manual is far larger than any boot bundle may be (the Mem0
//! manual is 105 sections, ~71 KB), so the adapter delivers the
//! manual's level-1 sections — its outline, in file order — and
//! each delivered section carries:
//!
//! - its real address (`§<address>`) and real title, exactly as
//!   parsed from the source file;
//! - a reference line naming the manual id and the source
//!   file's sha256, so the full text is one catalog resolve
//!   away and verifiable against that hash;
//! - a bounded excerpt of the section's real body, capped at
//!   the caller-supplied `excerpt_bytes`.
//!
//! Nothing is fabricated: resolution goes through
//! `Catalog::resolve`, which re-reads the source file and
//! verifies it against the catalog hash before any section is
//! served — a changed file surfaces as a typed resolver error
//! (boot renders it as a manual-slot refusal), never as stale
//! sections. A job with no matching manual is boot's honest
//! `NoManual`.
//!
//! The adapter is read-only: it holds a loaded catalog and
//! reads source files through `mneme-manual`. It writes
//! nothing, anywhere.
//!
//! Caller alignment: the caller sizes the adapter
//! (`excerpt_bytes`, `max_refs`) to sit inside the `BootLimits`
//! it hands boot — each delivered body is at most the reference
//! line plus `excerpt_bytes` plus the end marker, and at most
//! `max_refs` sections are delivered. Boot still enforces its
//! own limits on whatever it receives.

use mneme_boot::{ManualError as BootManualError, ManualOutcome, ManualQuery, ManualResolver, ManualSection};
use mneme_manual::{Catalog, ResolveOutcome, ResolvedManual};

/// The production resolver: a loaded `mneme-manual` catalog
/// plus the caller's delivery bounds. No defaults — the caller
/// states both numbers.
pub struct CatalogManualResolver {
    catalog: Catalog,
    excerpt_bytes: usize,
    max_refs: usize,
}

impl CatalogManualResolver {
    pub fn new(catalog: Catalog, excerpt_bytes: usize, max_refs: usize) -> Self {
        CatalogManualResolver { catalog, excerpt_bytes, max_refs }
    }

    /// The catalog this resolver serves from (ids, section
    /// maps, source hashes), for callers that need to account
    /// for what a bundle's references point at.
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }
}

/// The first `cap` bytes of `body`, cut on a char boundary.
/// Returns (excerpt, was_bounded).
fn bounded_excerpt(body: &str, cap: usize) -> (String, bool) {
    if body.len() <= cap {
        return (body.to_string(), false);
    }
    let mut end = cap;
    while end > 0 && !body.is_char_boundary(end) {
        end -= 1;
    }
    (body[..end].to_string(), true)
}

/// Convert a hash-verified resolved manual into boot sections,
/// by reference + bounded excerpt. Level-1 sections only (the
/// manual's outline), in file order, at most `max_refs`.
fn sections_by_reference(
    manual: &ResolvedManual,
    excerpt_bytes: usize,
    max_refs: usize,
) -> Vec<ManualSection> {
    manual
        .sections
        .iter()
        .filter(|s| s.level == 1)
        .take(max_refs)
        .map(|s| {
            let (excerpt, bounded) = bounded_excerpt(s.body.trim(), excerpt_bytes);
            let mut body = format!(
                "by reference: manual {} §{} · source sha256 {} · full section ({} bytes) via mneme-manual resolve\nexcerpt: {}",
                manual.id,
                s.id,
                manual.sha256,
                s.body.len(),
                excerpt
            );
            if bounded {
                body.push_str("\n[excerpt bounded — full section by reference]");
            }
            ManualSection {
                address: format!("§{}", s.id),
                title: s.title.clone(),
                body,
            }
        })
        .collect()
}

impl ManualResolver for CatalogManualResolver {
    fn resolve(&self, query: &ManualQuery) -> Result<ManualOutcome, BootManualError> {
        match self.catalog.resolve(&query.job) {
            Ok(ResolveOutcome::NoManual { .. }) => Ok(ManualOutcome::NoManual),
            Ok(ResolveOutcome::Found(manual)) => {
                let sections =
                    sections_by_reference(&manual, self.excerpt_bytes, self.max_refs);
                if sections.is_empty() {
                    // A cataloged manual always has a level-1
                    // section (its address `1` is the conformance
                    // gate), so this is unreachable in practice;
                    // if it ever happened, NoManual is the honest
                    // answer, not an empty Ready.
                    Ok(ManualOutcome::NoManual)
                } else {
                    Ok(ManualOutcome::Sections(sections))
                }
            }
            // Stale catalog, unreadable source, and every other
            // catalog failure surface as resolver errors — boot
            // refuses the manual slot and names the cause.
            Err(e) => Err(BootManualError(e.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mneme_manual::Section;

    fn section(id: &str, level: u8, body: &str) -> Section {
        Section {
            id: id.to_string(),
            title: format!("Title {id}"),
            level,
            body: body.to_string(),
            parent: None,
            children: vec![],
            xrefs: vec![],
        }
    }

    fn manual(sections: Vec<Section>) -> ResolvedManual {
        ResolvedManual {
            id: "sample-manual".to_string(),
            title: "Sample".to_string(),
            source_path: "/nonexistent/MANUAL.md".into(),
            sha256: "ab".repeat(32),
            score: 3,
            sections,
        }
    }

    #[test]
    fn excerpt_respects_cap_and_char_boundary() {
        let (ex, bounded) = bounded_excerpt("short", 384);
        assert_eq!(ex, "short");
        assert!(!bounded);
        // 'é' is two bytes; a cap of 3 lands mid-char.
        let (ex, bounded) = bounded_excerpt("aébcdef", 3);
        assert_eq!(ex, "aé");
        assert!(bounded);
    }

    #[test]
    fn delivery_is_level1_only_bounded_and_referenced() {
        let m = manual(vec![
            section("1", 1, "root body"),
            section("1.1", 2, "child body that must not be delivered"),
            section("2", 1, "second root"),
            section("3", 1, "third root"),
        ]);
        let out = sections_by_reference(&m, 384, 2);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].address, "§1");
        assert_eq!(out[0].title, "Title 1");
        assert!(out[0].body.contains("sample-manual"));
        assert!(out[0].body.contains(&"ab".repeat(32)));
        assert!(out[0].body.contains("root body"));
        assert!(!out.iter().any(|s| s.body.contains("child body")));
    }
}
