# WO-BOOT-WIRE receipt — production ManualResolver for mneme-boot

Shape: new adapter crate `crates/mneme-boot-manual` (workspace member). mneme-boot still depends on the trait only; mneme-manual knows nothing of boot; the adapter depends on both and is the only place they meet.

## What it does
- `CatalogManualResolver { catalog, excerpt_bytes, max_refs }` — caller-supplied bounds, no defaults. Holds a loaded mneme-manual `Catalog`; read-only, writes nothing anywhere.
- resolve(job) → mneme-manual `Catalog::resolve` (re-reads the source file, verifies sha256 against the catalog before serving anything) → delivery **by reference + bounded excerpt**: the manual's level-1 sections in file order, at most `max_refs`, each as real §address + real title + body = reference line (manual id, source sha256, full section byte count) + excerpt of the real body capped at `excerpt_bytes` (char-boundary safe, end marker when bounded).
- No match → boot's `ManualOutcome::NoManual`. Catalog failure (incl. `StaleCatalog`) → boot `ManualError` → boot refuses the manual slot naming the cause; stale sections never served.

## Proofs — `cargo test -j 1 -p mneme-boot-manual`: 5/5 pass (2 unit + 3 e2e)
- `boot_mem0_manual_from_real_catalog`: real gate grant + real production catalog → bundle complete; manual slot Ready with mem0-manual's five level-1 sections (§1 Overview, §2 Why we use it, §3 How we use it, §4 Compatibility notes and version pin, §5 References); every body carries `mem0-manual` + the source sha256 recomputed from disk in the test; §1 excerpt contains the real opening ("Mem0 is a memory layer…"); every section body ≤ 1,024 B (test BootLimits cap). **Bundle serialized size: 5,405 bytes** under the 16,384 ceiling — the full manual is 105 sections / ~71 KB and does not ride the bundle.
- `boot_manual_less_job_still_honest_no_manual`: nonsense job → `ManualSlot::NoManual`, how-to present, identity granted, bundle complete and under ceiling.
- `boot_stale_catalog_refuses_manual_slot`: catalog hash tampered → manual slot `Refused` naming "stale catalog"; identity unaffected.
- Unit: excerpt cap + char boundary; delivery is level-1 only, capped, referenced.

## Regression — same run
- mneme-boot 3/3, mneme-manual 5/5, mneme-spine 6/6, workspace guard 2/2 (new crate's src scanned, clean). RAM gate checked pre-run (~4,969 MB available), `-j 1`, TMPDIR on real disk.

## Caller note
Size the adapter to the BootLimits it will feed: body ≈ reference line (~150 B) + `excerpt_bytes` + marker; sections delivered = min(level-1 count, `max_refs`). Boot's own limits remain the enforcement of record.
