# WO-BOOT receipt — `mneme-boot` bootstrap assembler

Crate: `crates/mneme-boot` (workspace member). Deps: mneme-gate,
ref-credential-broker, ref-replay-registry, serde/serde_json/sha2/hex.
No store access of any kind; no clock reads (now_ms rides the gate request).

## What boot assembles — the whole bundle, four slots, nothing else

| Slot | Source | Contents |
| --- | --- | --- |
| identity | mneme-gate `decide()` verdict | Granted: handle id, gate trace_sha256 (64 hex), first-presentation record, identity chain. Refused: the gate's `DenyReason`, verbatim |
| manual | `ManualResolver` trait (defined here; mneme-manual implements it later) | `ManualHowTo` (format ref + address scheme + 3 reading rules) on every bundle; job sections, or `NoManual`, or a typed refusal |
| position | boot, from caller-stated position data | `ProjectionRequest` in Amendment §A2.1 shape (handle, chain, task, anchors, layers, depth, as_of_ms, state ceiling, hot/warm hops as caller knobs) + sha256 `request_hash` |
| recall | boot, derived from the grant | 3 handles (`by_anchor`, `by_query`, `successors`), each = sha256(grant handle \| gate trace \| channel), carrying scope + max_state. Handles carry no content |

Position and recall exist only post-gate: a refused identity refuses
both slots with the gate's reason named (`identity refused: unknown_grant`, etc.).

## Proofs — `cargo test -j 1 -p mneme-boot`, 3/3 pass

- `boot_complete_and_bounded`: sample agent + sample job → all four
  slots filled from their real sources. **Bundle serialized size:
  2,783 bytes** (asserted ≤ 16,384 ceiling and < 8,192). Marker scan
  over the serialized bundle: no raw-corpus marker, no unscoped-
  assertion marker, no `raw_record` / `assertions` / `records` field
  shapes — the bundle types have no field that can hold memory content.
- `boot_no_manual_no_grant_typed_refusals`: never-issued handle +
  manual-less job → identity `Refused(UnknownGrant)`, manual
  `NoManual` (how-to present, zero sections invented), position and
  recall `Refused` naming the reason. Refused bundle also ≤ ceiling.
- `boot_oversized_manual_section_refused_not_truncated`: resolver
  returns a 64 KiB section against a 2,048-byte caller cap → manual
  slot refuses whole; identity stays granted; the section body is
  nowhere in the bundle.

Bounds are `BootLimits` — caller-supplied, no `Default`: max sections,
max section bytes, max bundle bytes. Over-ceiling assembly degrades
only the manual slot to a typed refusal; sections are never truncated.

## Gaps

- `ManualResolver` has no production implementor yet — boot was built
  and proven against the trait with test resolvers, per the brief.
  mneme-manual wires the real corpus behind the same trait.
- Boot stakes the projection *request* and its hash; building the
  projection (and its §A2.3 manifest over assertion ids) is the
  perspective engine's unit (WO-A02), not boot's.
- Recall handles are issued, bound, and verifiable by recomputation;
  executing a recall against them is the read path's unit, not boot's.
