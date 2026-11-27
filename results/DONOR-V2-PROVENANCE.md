# Provenance of results/test_donor_v2.json

The donor's combined blind v2 file (`~/workspace/city/memory-system/scripts/blind_memory/v2/test.json`)
FAILS its own freeze check: `sha256sum -c FROZEN.sha256` in that directory reports
`test.json: FAILED` (likewise the v1 combined `test.json`, `test_para1.json`, `test_para2.json`
in the parent directory; the `parts/` files and `dev.json` pass).

Diagnosis, verified 2026-11-23: the combined v2 file is **semantically identical, in order**,
to the concatenation of `v2/parts/test_a.json` + `v2/parts/test_b.json`, and both parts files
PASS `sha256sum -c`. The combined file was re-serialized after the freeze (formatting-only
drift: this directory's `test_donor_v2.json`, produced by a plain `json.dump(indent=1)` merge
of the two verified parts, is byte-identical to the donor's current combined file —
sha256 edbf8faee254bc5b2d7bb4ae47e756cce977ae17d0cf8a0db1c26925232c8c94).

So the frozen *content* is intact and hash-verified through the parts; the donor's freeze
*manifest* does not cover the file it names. WO-M01 scores the parts-derived file
(`test_donor_v2.json`, frozen under `results/FREEZE.json`) and treats the episode as the
standing lesson behind the freeze-integrity gate on Blind-Estate v1: a freeze whose
manifest fails `sha256sum -c` is not a freeze.
