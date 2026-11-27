// MSX-141 direction 1: verify spine-minted lucidota-receipt/1
// envelopes with the Exchange-side verifier (envelope.js).
// Usage: node msx141-exchange-verify.mjs <minted.json>
import { verifyEnvelopeChain } from "/home/hatch/workspace/exchange/envelope.js";
import { readFileSync } from "node:fs";

const file = process.argv[2];
const data = JSON.parse(readFileSync(file, "utf8"));
await verifyEnvelopeChain(data.envelopes, data.key_hex);
console.log(
  `exchange verifier (envelope.js): chain of ${data.envelopes.length} envelope(s) OK`
);
for (const e of data.envelopes) {
  console.log(`  claim_id=${e.claim_id} kind=${e.payload.kind} seal=${e.seal.slice(0, 16)}…`);
}
