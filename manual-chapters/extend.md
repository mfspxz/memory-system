# 1 Lucidota manual — extend

# 2 Adding a crate
A new component is a new crate under `crates/` in the
memory-system workspace, added as a workspace member in the
workspace `Cargo.toml`, and composed — never embedded — by the
units that use it. The composition pattern is the one the
existing crates follow:

- `mneme-perspective` (WO-A02) is a new crate composed by the
  surface; it calls no gate itself — `build_projection` accepts
  the gate's `trace_sha256` as request data (WO-A02-RECEIPT.md §1).
- `mneme-boot` depends on the `ManualResolver` trait only;
  `mneme-boot-manual` is the adapter crate that binds it to
  `mneme-manual`; `mneme-manual` knows nothing of boot
  (WO-BOOT-WIRE receipt).
- A new crate ships with its acceptance tests in the same change,
  and the workspace run (`cargo test --workspace -j 1`) must stay
  green including the `mneme-spine` workspace guard, which
  statically scans all workspace production code for delete-class
  tokens.

# 3 Adding a perspective layer
Layers are data, not code: the layer registry is caller-supplied
data (Amendment §A2.2 seed layers; WO-A02 implements Semantic,
Temporal, Entity over the spine). Adding a layer means adding a
registry entry plus the generator that produces its edges over
the assertion store.

## 3.1 Fail-closed unregistered-layer behaviour (WO-A02 receipt)
Verbatim from `WO-A02-RECEIPT.md` §1, item 1:

> Selecting an unregistered layer **fails
> closed** with a typed error rather than silently contributing no
> edges.

The full receipt context: the seed registry implements Semantic
(shared specific token), Temporal (`supersedes` links), and
Entity (shared-token co-mention). The §A2.2 layers Causal /
Ownership / Task have no generator — the store exposes neither
cause/effect predicates nor writer edges to generate those layers
from — so selecting one of them, or any layer name the registry
does not carry, is refused with a typed error. A layer is never
silently treated as an empty edge set: an empty-looking
projection caused by a misspelled or unregistered layer would be
indistinguishable from a true empty result, so the failure is
loud and typed instead.

## 3.2 What a new layer must prove
Before a registered layer ships: determinism (same
ProjectionRequest → byte-identical projection manifest, Amendment
§A2.3), the layer's edges derive only from store data the reader's
grant covers, and the strong-form negative test still passes —
0 assertions outside the granted scope set in any projection.
