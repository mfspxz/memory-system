//! End-to-end acceptance: a boot bundle with a block slot.
//!
//! - a granted boot + two real blocks (persona, user)
//!   assembles a starting context under the caller's
//!   ceiling, blocks by reference + full excerpt;
//! - an over-cap block degrades the block slot to a typed
//!   refusal and the bundle is untouched;
//! - a combined-ceiling breach degrades the block slot the
//!   same way — the bundle is never shrunk to make room.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use mneme_blocks::{BlockRender, BlockStore, NewBlock};
use mneme_boot::{
    boot, BootLimits, BootRequest, IdentitySlot, ManualError, ManualOutcome, ManualQuery,
    ManualResolver,
};
use mneme_boot_blocks::{attach_blocks, BlockCaps, BlockSlot};
use mneme_filter::{FilterConfig, DONOR_CAP_CHARS};
use mneme_gate::{
    chain_leaf, ChainLevel, ChainLink, GateRequest, GrantScope, IdentityChain, MemoryGate,
    ScopeAsk,
};
use ref_credential_broker::{CredentialRef, MemoryBackend, Placement};
use ref_replay_registry::Retention;

/// A resolver with no manuals: boot's honest NoManual path.
struct NoManuals;

impl ManualResolver for NoManuals {
    fn resolve(&self, _query: &ManualQuery) -> Result<ManualOutcome, ManualError> {
        Ok(ManualOutcome::NoManual)
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "mneme-boot-blocks-test-{}-{}",
        std::process::id(),
        tag
    ));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn cfg() -> FilterConfig {
    FilterConfig {
        max_chars: DONOR_CAP_CHARS,
    }
}

fn leaf_link(level: ChainLevel, subject: &str) -> ChainLink {
    ChainLink {
        level,
        subject: subject.to_string(),
        level_root: chain_leaf(level, subject),
        proof: vec![],
    }
}

fn human_chain() -> IdentityChain {
    IdentityChain {
        links: vec![
            leaf_link(ChainLevel::Org, "org-test"),
            leaf_link(ChainLevel::Human, "human-commitment-1"),
            leaf_link(ChainLevel::Software, "agent-sample"),
        ],
    }
}

fn grant_scope() -> GrantScope {
    GrantScope {
        scopes: vec!["scope-alpha".to_string()],
        layers: vec!["semantic".to_string(), "temporal".to_string()],
        ops: vec!["read".to_string(), "write".to_string()],
        max_state: "claimed".to_string(),
    }
}

fn gate_with_grant() -> (MemoryGate<MemoryBackend>, String) {
    let backend = MemoryBackend::new();
    let reference = CredentialRef::new("reader", "memory").unwrap();
    backend.insert(
        reference.clone(),
        "test-value-not-a-real-secret",
        Placement::BearerHeader,
    );
    let mut gate = MemoryGate::new(backend, Retention::new(Some(600_000), Some(1_000)).unwrap());
    let handle = gate
        .issue_grant(
            "test-caller",
            &reference,
            vec!["memory.local".to_string()],
            3_600_000,
            None,
            grant_scope(),
        )
        .unwrap();
    (gate, handle.id)
}

fn policy_a() -> Value {
    json!({
        "on_empty": "deny",
        "on_missing_input": "fail",
        "gates": [
            {"name": "CHAIN", "predicates": [
                {"input": "human_terminus_present", "op": "eq", "threshold": true}]},
            {"name": "EXPIRY", "predicates": [
                {"input": "grant_expired", "op": "eq", "threshold": false}]},
            {"name": "SCOPE", "predicates": [
                {"input": "scope_requested", "op": "eq", "threshold": "scope-alpha"},
                {"input": "grant_scopes", "op": "contains", "threshold": "scope-alpha"},
                {"input": "layer_requested", "op": "in", "threshold": ["semantic", "temporal"]},
                {"input": "op_requested", "op": "in", "threshold": ["read", "write"]}]}
        ]
    })
}

fn boot_request(handle_id: &str, nonce: &str) -> BootRequest {
    BootRequest {
        gate_request: GateRequest {
            handle_id: handle_id.to_string(),
            chain: human_chain(),
            ask: ScopeAsk {
                scope: "scope-alpha".to_string(),
                layer: "semantic".to_string(),
                op: "read".to_string(),
                state: "claimed".to_string(),
            },
            nonce: nonce.to_string(),
            now_ms: now_ms(),
        },
        policy_data: policy_a(),
        job: "sample-job".to_string(),
        manual_format_ref: "manualforge/law-of-root".to_string(),
        anchors: vec!["folder:sample-job".to_string()],
        layers: vec!["semantic".to_string()],
        depth: 2,
        as_of_ms: now_ms(),
        state_ceiling: "claimed".to_string(),
        hot_hops: 2,
        warm_hops: 4,
        limits: BootLimits {
            max_manual_sections: 8,
            max_section_bytes: 1_024,
            max_bundle_bytes: 16_384,
        },
    }
}

const PERSONA: &str = "You are Lucidota, a memory-native agent.\nBe terse. Receipts, not flattery.";
const USER: &str = "Zack prefers terse replies with full receipts.";

fn store_with_blocks(dir: &PathBuf) -> (BlockStore, String, String) {
    let mut store = BlockStore::open(dir).unwrap();
    let mk = |name: &str, class: &str| NewBlock {
        name: name.to_string(),
        class: class.to_string(),
        scope: "user".to_string(),
        editor: "test-editor".to_string(),
        note: None,
    };
    let persona = store.create(mk("persona", "persona"), PERSONA, 1_000, &cfg()).unwrap();
    let user = store.create(mk("user", "user"), USER, 1_000, &cfg()).unwrap();
    (store, persona.block_id, user.block_id)
}

#[test]
fn boot_bundle_with_block_slot_stays_under_ceiling() {
    let dir = tmpdir("under");
    let (store, persona_id, user_id) = store_with_blocks(&dir);
    let (mut gate, handle_id) = gate_with_grant();
    let bundle = boot(&mut gate, &NoManuals, boot_request(&handle_id, "blocks-1"));
    assert!(bundle.is_complete(), "bundle: {bundle:?}");

    let caps = BlockCaps {
        max_excerpt_bytes: 4_096,
        max_context_bytes: 32_768,
    };
    let context = attach_blocks(bundle, &store, &[&persona_id, &user_id], &caps);
    assert!(context.is_complete(), "context: {context:?}");
    assert!(matches!(context.bundle.identity, IdentitySlot::Granted { .. }));
    match &context.blocks {
        BlockSlot::Ready { blocks } => {
            assert_eq!(blocks.len(), 2);
            match &blocks[0] {
                BlockRender::Ready { reference, excerpt } => {
                    assert_eq!(reference.name, "persona");
                    assert_eq!(reference.class, "persona");
                    assert_eq!(reference.version, 1);
                    assert_eq!(excerpt, PERSONA);
                }
                other => panic!("expected Ready persona render, got {other:?}"),
            }
            match &blocks[1] {
                BlockRender::Ready { reference, excerpt } => {
                    assert_eq!(reference.name, "user");
                    assert_eq!(excerpt, USER);
                }
                other => panic!("expected Ready user render, got {other:?}"),
            }
        }
        other => panic!("expected Ready block slot, got {other:?}"),
    }
    let size = context.serialized_size();
    println!("starting context serialized size: {size} bytes");
    assert!(size <= caps.max_context_bytes, "context is {size} bytes");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn over_cap_block_refuses_slot_bundle_untouched() {
    let dir = tmpdir("overcap");
    let (store, persona_id, _user_id) = store_with_blocks(&dir);
    let (mut gate, handle_id) = gate_with_grant();
    let bundle = boot(&mut gate, &NoManuals, boot_request(&handle_id, "blocks-2"));
    let bundle_size = bundle.serialized_size();

    // The persona block is far over a 16-byte excerpt cap.
    let caps = BlockCaps {
        max_excerpt_bytes: 16,
        max_context_bytes: 32_768,
    };
    let context = attach_blocks(bundle, &store, &[&persona_id], &caps);
    assert!(!context.is_complete());
    match &context.blocks {
        BlockSlot::Refused { detail } => {
            assert!(detail.contains("persona"), "detail: {detail}");
            assert!(detail.contains("over the stated render cap"), "detail: {detail}");
        }
        other => panic!("expected Refused block slot, got {other:?}"),
    }
    // The bundle is exactly what boot made: granted, complete,
    // same serialized size.
    assert!(context.bundle.is_complete());
    assert_eq!(context.bundle.serialized_size(), bundle_size);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn combined_ceiling_breach_refuses_slot_only() {
    let dir = tmpdir("ceiling");
    let (store, persona_id, user_id) = store_with_blocks(&dir);
    let (mut gate, handle_id) = gate_with_grant();
    let bundle = boot(&mut gate, &NoManuals, boot_request(&handle_id, "blocks-3"));
    let bundle_size = bundle.serialized_size();

    // Excerpts fit individually, but bundle + blocks cannot
    // fit a ceiling barely above the bundle alone.
    let caps = BlockCaps {
        max_excerpt_bytes: 4_096,
        max_context_bytes: bundle_size + 8,
    };
    let context = attach_blocks(bundle, &store, &[&persona_id, &user_id], &caps);
    match &context.blocks {
        BlockSlot::Refused { detail } => {
            assert!(detail.contains("stated ceiling"), "detail: {detail}")
        }
        other => panic!("expected Refused block slot, got {other:?}"),
    }
    assert!(context.bundle.is_complete());
    assert_eq!(context.bundle.serialized_size(), bundle_size);
    let _ = std::fs::remove_dir_all(&dir);
}
