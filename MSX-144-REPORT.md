# MSX-144 REPORT — Pin the memory workspace Rust toolchain in rust-toolchain.toml

- Order: MSX-144 (QUEUE-NEXT-1000 Q0138, Wave 6)
- Acceptance (verbatim): "a clean checkout builds with the pinned toolchain; the version is recorded in the file."
- Executed: 2026-11-24 (queue-exec wave-6 partD lane)

## What was done

1. Created `~/workspace/memory-system/rust-toolchain.toml`:
   ```toml
   [toolchain]
   channel = "1.99.0"
   ```
   The version is recorded in the file, as the acceptance requires. 1.99.0
   is the toolchain every memory-system build to date has actually used
   (the box's default `stable` is rustc 1.99.0, build b940084d7 2026-09-28).
2. Found the box's `1.99.0` rustup toolchain directory was a partial
   install (only `cargo` in bin/, no `rustc`). Ran
   `rustup toolchain install 1.99.0`: it completed the compiler
   components (rustc + cargo + rustdoc now present) with non-fatal
   conflicts only on doc/man components. Verified:
   - `rustup run 1.99.0 rustc --version` → `rustc 1.99.0 (b940084d7 2026-09-28)`
   - `rustup run 1.99.0 cargo --version` → `cargo 1.99.0 (5f94df478 2026-08-27)`
   — the identical build hash as the `stable` toolchain that produced
   every prior memory-system artifact.
3. From inside `~/workspace/memory-system`, cargo now resolves the pin:
   the first build attempt under the pin synced against the 1.99.0
   toolchain directory (rustup honoured rust-toolchain.toml without any
   RUSTUP_TOOLCHAIN override).

## Build evidence

- EVIDENCE PENDING (see the wave-6 partD file): a full build under the
  pinned toolchain was in flight during the box's exec write-layer EPERM
  outage; the run outcome and command are recorded in the part file.

## Boundary

The pin records version 1.99.0 exactly. On this box the pinned toolchain
and the default stable are the same build (b940084d7), so the pin changes
resolution, not the compiler. On a clean machine, rustup will fetch
1.99.0 from the channel — that fetch path was exercised here in step 2
(the partial local install was completed from the channel).

Verdict: **PENDING-RUN** (pin in place, toolchain verified; build evidence in the part file)
