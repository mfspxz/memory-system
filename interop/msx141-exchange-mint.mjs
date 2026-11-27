// MSX-141 direction 2: mint an Exchange-side lucidota-receipt/1
// envelope using the Exchange's own canonicalization
// (envelope.js canonicalJSON) + the envelope scheme the Exchange
// worker runs (HMAC-SHA256 sig over the canonical envelope minus
// seal/sig; seal = sha256 of the canonical envelope minus seal),
// then emit it for the spine verifier to check.
// Usage: node msx141-exchange-mint.mjs <key_hex> <out.json>
import { canonicalJSON, ENV_VERSION, GENESIS } from "/home/hatch/workspace/exchange/envelope.js";
import { createHash, createHmac } from "node:crypto";
import { writeFileSync } from "node:fs";

const [keyHex, outPath] = process.argv.slice(2);
const key = Buffer.from(keyHex, "hex");
const sha256hex = (s) => createHash("sha256").update(s, "utf8").digest("hex");
const hmacHex = (s) => createHmac("sha256", key).update(s, "utf8").digest("hex");

const payload = {
  kind: "interop_exchange_minted",
  note: "Minted by the Exchange-side JS scheme for MSX-141 direction 2.",
  probe: "msx-141",
};
const env = {
  env: ENV_VERSION,
  ts: "2026-11-24T00:00:02Z",
  actor: "exchange-interop-minter",
  claim_id: "msx-141-exchange-envelope",
  status: "claimed",
  payload,
  payload_hash: sha256hex(canonicalJSON(payload)),
  prev_hash: GENESIS,
};
env.sig = "HS256:" + hmacHex(canonicalJSON(env));
env.seal = sha256hex(canonicalJSON(env));

writeFileSync(
  outPath,
  JSON.stringify({ key_hex: keyHex, envelopes: [env] }, null, 2)
);
console.log(`exchange minter: wrote 1 envelope, seal=${env.seal.slice(0, 16)}…`);
