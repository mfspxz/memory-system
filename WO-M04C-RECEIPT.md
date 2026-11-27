# WO-M04C RECEIPT — the real-encoder run (NIM nemotron-3.5-embed-1b behind the Encoder seam)

Unit: `crates/mneme-index/src/encoder.rs` (seam + `NimEncoder`) + `crates/mneme-bench/src/systems.rs`
(`hybrid-nim`) + `crates/mneme-bench/examples/warm_nim_cache.rs` (batch cache warmer).
Verdict: **measured, positive on every headline metric, not significant on any** — the deltas are
inside the McNemar CI; the one solid structural win is recall depth, which WO-M07 proved is a
candidate-generation problem, and which a real encoder measurably improves.

## 1. The comparison (Blind-Estate v1, question mode, frozen WO-M04 config)

Freeze verified by the harness before both scored runs (sha256
`d84c6314b5dd799bdd9f8731b8ab425f1c4ebe0dfaa753184ab19989a25da00a`). Answerable n=167,
current n=84, gold pairs 154. Everything identical except the encoder; the decider constants
were deliberately NOT recalibrated for the NIM cosine distribution.

| metric | hybrid (hashed-ngram-v1) | hybrid-nim (NIM nemotron-3.5-embed-1b) | delta |
|---|---|---|---|
| top-1 | 61.1 (102/167) | **63.5 (106/167)** | +2.4 pts |
| top-3 | 78.4 (131/167) | **81.4 (136/167)** | +3.0 pts |
| mean recall@10 | 78.9 | **82.8** | +3.9 pts |
| hit@10 | — | 87.4 (146/167) | — |
| stale-first | 6.0 (5/84) | 6.0 (5/84) | 0.0 |
| change recall | 61.7 (95/154) | 61.0 (94/154) | −0.7 pts |
| change precision | 52.8 (95/180) | 51.9 (94/181) | −0.9 pts |
| wrong retirements | 54 | 56 | +2 |
| absent empty-result | 0/25 | 0/25 | parity |

Per-type top-1: current 57.1 → **63.1** (48 → 53/84); past 72.3 → 70.2 (34 → 33/47);
multi 55.6 → 55.6 (20 → 20/36). The whole top-1 gain is the current-type gain; past and
multi are parity.

McNemar (bench `mcnemar`, hashed row A vs NIM row B, top-1):

| comparison | only-hashed | only-NIM | p |
|---|---|---|---|
| answerable | 3 | 7 | 0.3437 |
| current | 1 | 6 | 0.1250 |
| past | 1 | 0 | 1.0000 |
| multi | 1 | 1 | 1.0000 |

Against the M01 floors: NIM top-1 63.5 still beats both (sim 35.3, bm25 37.7); NIM
mean recall@10 82.8 now beats the sim floor (79.9) but still trails the bm25 floor (86.3).
WO-M07's verdict stands: reranking cannot fix recall depth, but a real encoder's better
candidates can — partially.

Result JSONs: `results/estate-v1_hybrid-nim_question.json` and
`results/estate-v1_hybrid-nim_question.cacheonly.json`.

## 2. Reproducibility — proven, not asserted

- Scored run 1 (Live mode): `results/estate-v1_hybrid-nim_question.json`,
  sha256 `712cc3ee57f9df572e96eae9bf506fe3f11a5d30c8acf7c0265e24346a24875b`.
- Scored run 2 (`MNEME_NIM_CACHE_ONLY=1`, zero network — the encoder does not even open
  the authd socket in cache-only mode): `results/estate-v1_hybrid-nim_question.cacheonly.json`,
  sha256 `712cc3ee57f9df572e96eae9bf506fe3f11a5d30c8acf7c0265e24346a24875b`.
- `cmp` reports **BYTE-IDENTICAL**. The cache-only run re-read exactly the vectors the
  live run fetched, f32-for-f32 through the JSON cache.

## 3. What was built

**The seam** (`mneme-index::encoder`): `trait Encoder` — `tag()`, `dim()`,
`embed_batch(texts, kind)`, default `embed_one`. `EmbedKind::{Passage, Query}` is part
of the seam: the nemotron family is asymmetric and its API refuses a request without
`input_type`. `Index` now holds an `Arc<dyn Encoder>` (`open` keeps its signature and
defaults to the hashed encoder; `open_with_encoder` takes any encoder). Ingest embeds
as `Passage`; the read path embeds the query as `Query`. A query-embed failure on the
read path records itself on the index (`take_embed_error`) and the dense arm degrades
to empty for that search — `hybrid-nim` treats a recorded failure as a failed run and
aborts, so no scored run can silently go dense-less.

**`HashedNgramEncoder`**: WO-M04's arm re-expressed through the trait (byte-identical
vectors to `embed::embed` — a unit test asserts equality), tag `hashed-ngram-v1`, 2048 dims.

**`NimEncoder`** (tag `nim-nemotron-3.5-embed-1b-v1`, 2048 dims): the estate's proven
embedding path, re-implemented in Rust over org-026 (ureq 3, platform verifier — the
same trust decision curl/urllib make behind this box's TLS-intercepting proxy). Direct
OpenAI-shaped POST to `https://integrate.api.nvidia.com/v1/embeddings`
(model `nvidia/nemotron-3.5-embed-1b`, `encoding_format: float`, `input_type` per kind).
It does **not** route through ai-router: the router's pin contract is for chat lanes;
embeddings are not a chat lane, and the estate's existing embedding path (`nv_embed.py`,
the running drain lane) is direct-to-NIM with the dynamic credential. Auth: the
`custom.nvidia-nim` surrogate fetched from authd over its unix socket
(`$JARVIS_AUTHD_SOCK`, default `/run/hatch/auth/authd.sock`), exactly as org-035's
live-NIM test does — the `hsurr:*` value is asserted as a surrogate, held in memory
only, never written anywhere, and sent as `Authorization: Bearer <surrogate>` to
`integrate.api.nvidia.com` only, where the egress proxy substitutes the real key.
A 401 refreshes the surrogate once and retries the batch once.

**Disk cache** (`store/embedding-cache/<tag>/`): key = sha256(input_type ‖ NUL ‖ text);
entry JSON `{tag, model, input_type, dims, vector}`; written via a staging sibling +
rename, so a reader never sees a half-written entry. A wrong-model or wrong-kind entry
is refused (unit test), never served. The fetch log (`fetch-log.jsonl`, append-only,
beside the cache) records every batch: 17 batch lines, 535 texts, 535 fetched, zero
rejects. The cache holds 535 entry files (21 MB) — the whole corpus.

**API discipline, as run**: the bench protocol ingests one statement at a time, so the
fetch does not happen inside the scored run per-call (that would be 535 single-text
requests). It happens in the `warm_nim_cache` example (a Rust binary in the bench
crate, not a driver script): distinct corpus texts — 343 statements as passage, 192
questions as query — in batches of 32, paced to ≥7 s between request starts (≤8.6 RPM,
under this unit's ≤10 RPM promise, itself well under the estate's ~36 RPM aggregate cap
shared with the concurrent drain lane). Wall time 113 s. **17 requests, 0 retries,
0 HTTP 422s, 0 429s.** A 422, had one occurred, is isolated by bisection exactly as the
drain does (single-text 422 → recorded reject, zero vector substituted — no dense
representation, honestly, never a fabricated one).

## 4. Tests and boundary compliance

- New encoder tests 3/3: hashed encoder byte-equals the embed module; cache round-trip
  is f32-exact and kind is part of the key (query form of a cached passage is a typed
  miss, not a fallback); a wrong-model entry on disk is refused.
- Full workspace final run: `cargo test -j 1 --offline` → **184 passed / 0 failed**
  (181 at WO-M07 + 3), workspace guard 2/2 green in the same run. RAM at start ≈1,197 MB
  available (gate ≥800 MB); TMPDIR on real disk throughout; cargo `--offline` for builds,
  network only for the embedding calls themselves. No delete-class operation exists in
  the new code; the only writes are the encoder's own cache directory.
- The bench's `hybrid-nim` system is strict: ingest errors and recorded embed failures
  panic the run rather than score around them.

## 5. Honest limits and open follow-ups

- **The frozen decider was calibrated for the hashed arm.** NIM cosines run high
  (probe: two unrelated statements cosine 0.44; a relevant query/statement pair 0.47),
  so `min_cosine 0.12` passes almost everything and the BM25-ratio + trusted-token bars
  do the discriminating. Change detection is therefore essentially unchanged (94 vs 95
  correct, 56 vs 54 wrong) — the encoder changed ranking, not retirement decisions.
  Recalibrating the decider for NIM cosines is a separate, dev-split-only decision;
  this unit was ordered to keep the frozen config as the control.
- **No significance claim.** +2.4 top-1 / +3.9 R@10 on n=167 with p=0.34 is a
  direction, not a verdict. A larger or fresher frozen set would be needed to call it.
- The `hybrid` (hashed) system remains the pipeline of record for reproducibility
  under zero network: the NIM row is a measured variant, not a replacement default.
  The cache makes the NIM row re-runnable offline, but a first run on a new corpus
  needs the endpoint.
- Cache files are keyed by content hash, so a corpus edit fetches only its own texts;
  there is no cache invalidation problem to have — but also no expiry: a provider
  model-version change would need a new tag (the tag carries the model id for exactly
  this reason).
