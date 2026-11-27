//! `mneme-boot-blocks` — core blocks in an agent's starting
//! context.
//!
//! `mneme-boot` assembles the four-slot bundle and knows
//! nothing of blocks; `mneme-blocks` versions and renders
//! blocks and knows nothing of boot. This adapter is the
//! only crate that depends on both: it attaches block
//! renders to a finished [`BootBundle`] as a block slot,
//! producing the [`StartingContext`] an agent actually
//! starts from.
//!
//! The slot follows boot's own discipline exactly:
//!
//! - blocks arrive **by reference + excerpt** under caller
//!   caps (the block store's render decides fit; an over-cap
//!   block is a typed refusal there, and refuses the slot
//!   here — partial text exists nowhere);
//! - the **combined** context (bundle + blocks) must fit a
//!   caller-stated ceiling; if it would not, the block slot
//!   degrades to a typed refusal and the bundle is returned
//!   untouched — identity, manual, position, and recall are
//!   never shrunk to make room;
//! - a block the store does not hold refuses the slot by
//!   name. Nothing is fabricated and nothing is silently
//!   dropped.
//!
//! The adapter is read-only: it renders from the caller's
//! block store and writes nothing, anywhere.

use serde::Serialize;

use mneme_blocks::{BlockError, BlockRender, BlockStore, RenderCaps};
use mneme_boot::BootBundle;

/// Caller-supplied bounds for the block slot and the whole
/// starting context. No `Default`: the caller states both
/// numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockCaps {
    /// Per-block render cap, handed to the block store.
    pub max_excerpt_bytes: usize,
    /// Ceiling for the serialized starting context
    /// (bundle + block slot together).
    pub max_context_bytes: usize,
}

/// The block slot of a starting context: every requested
/// block rendered, or a typed refusal naming why not.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "slot", rename_all = "snake_case")]
pub enum BlockSlot {
    Ready { blocks: Vec<BlockRender> },
    Refused { detail: String },
}

/// An agent's starting context: the boot bundle plus its
/// core blocks. The bundle is boot's, unchanged; the block
/// slot is this adapter's.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StartingContext {
    pub bundle: BootBundle,
    pub blocks: BlockSlot,
}

impl StartingContext {
    /// True when the bundle is complete and every requested
    /// block rendered.
    pub fn is_complete(&self) -> bool {
        self.bundle.is_complete() && matches!(self.blocks, BlockSlot::Ready { .. })
    }

    /// The context's size as it would cross a wire:
    /// canonical JSON bytes. Ceiling assertions use this.
    pub fn serialized_size(&self) -> usize {
        serde_json::to_vec(self).map(|v| v.len()).unwrap_or(usize::MAX)
    }
}

/// Attach the named blocks to a finished bundle. Rendering
/// is the block store's; the combined ceiling is enforced
/// here, against the serialized context.
pub fn attach_blocks(
    bundle: BootBundle,
    store: &BlockStore,
    block_ids: &[&str],
    caps: &BlockCaps,
) -> StartingContext {
    let render_caps = RenderCaps {
        max_excerpt_bytes: caps.max_excerpt_bytes,
    };
    let mut renders = Vec::with_capacity(block_ids.len());
    for id in block_ids {
        match store.render(id, &render_caps) {
            Ok(r @ BlockRender::Ready { .. }) => renders.push(r),
            Ok(BlockRender::Refused { reference, detail }) => {
                return StartingContext {
                    bundle,
                    blocks: BlockSlot::Refused {
                        detail: format!(
                            "block {} ({}): {detail}",
                            reference.block_id, reference.name
                        ),
                    },
                };
            }
            Err(e) => return refused(bundle, e),
        }
    }
    let mut context = StartingContext {
        bundle,
        blocks: BlockSlot::Ready { blocks: renders },
    };
    // The combined bound: if bundle + blocks exceed the
    // caller's stated ceiling, the block slot — the only
    // slot this adapter owns — degrades to a typed refusal.
    // The bundle is never touched.
    if context.serialized_size() > caps.max_context_bytes {
        context.blocks = BlockSlot::Refused {
            detail: format!(
                "starting context would exceed the stated ceiling of {} bytes",
                caps.max_context_bytes
            ),
        };
    }
    context
}

fn refused(bundle: BootBundle, e: BlockError) -> StartingContext {
    StartingContext {
        bundle,
        blocks: BlockSlot::Refused {
            detail: format!("block slot refused: {e}"),
        },
    }
}
