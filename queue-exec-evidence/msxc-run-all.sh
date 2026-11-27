#!/usr/bin/env bash
# MSX-127..138 part-C execution script. Waits out the write
# EPERM outage (content-verified probes), then builds and
# runs every remaining order's evidence, logging per-step
# exit codes to msxc-summary.txt. Steps are independent:
# a failed step never stops the later ones.
cd ~/workspace/memory-system || exit 1
export PATH="$HOME/.cargo/bin:$PATH"
export RUSTUP_TOOLCHAIN=stable
export CARGO_NET_OFFLINE=true
export CARGO_TARGET_DIR=$HOME/workspace/memory-system/.tmp/msxc-target
export TMPDIR=$PWD/.tmp
EV=queue-exec-evidence
mkdir -p $EV/msx128 $EV/msx130 $EV/msx132 $EV/msx133 $EV/msx135 $EV/msx136 $EV/msx138
SUM=$EV/msxc-summary.txt
: > $SUM
log(){ echo "$*" >> $SUM; }

# --- wait for content-verified writability (probe rule:
# big new-file write AND append to an existing file, on
# the same filesystem as the work, read back + compared)
probe(){
  python3 - <<'PY'
import os,sys
d='.tmp/msxc-target'
os.makedirs(d,exist_ok=True)
p=os.path.join(d,'probe.bin')
try:
    with open(p,'wb') as f: f.write(b'x'*200000)
    with open(p,'ab') as f: f.write(b'y'*200000)
    data=open(p,'rb').read()
    ok = len(data)==400000 and data[:1]==b'x' and data[-1:]==b'y'
except OSError:
    ok=False
sys.exit(0 if ok else 1)
PY
}
passes=0; tries=0
while [ $passes -lt 3 ] && [ $tries -lt 40 ]; do
  if probe; then passes=$((passes+1)); else passes=0; fi
  tries=$((tries+1))
  [ $passes -lt 3 ] && sleep 60
done
log "write-probe: passes=$passes tries=$tries"
if [ $passes -lt 3 ]; then log "ABORT: write layer still EPERM after $tries probes"; exit 1; fi

# --- build (retry: EPERM can recur per-file)
ok=0
for i in 1 2 3 4 5 6 7 8; do
  if cargo build -p mneme-spine -p mneme-bench --bins --examples -j 1 --offline > $EV/msxc-build.log 2>&1; then ok=1; break; fi
  sleep 20
done
log "build: ok=$ok"
[ $ok -eq 0 ] && { log "ABORT: build never succeeded"; exit 1; }
TD=.tmp/msxc-target/debug
EX=$TD/examples

# --- MSX-136: export/import --verify round trip on the
# drill fixture store (key [0x2a;32] from drill_100k)
$EX/drill_100k $EV/msx136/fixture 25 > $EV/msx136/fixture.log 2>&1; log "msx136 fixture drill(25): exit=$?"
KEYHEX=$(printf '2a%.0s' $(seq 32))
$TD/mneme-store export --store $EV/msx136/fixture/src --archive $EV/msx136/store.mneme --manifest $EV/msx136/manifest.json > $EV/msx136/export.log 2>&1; log "msx136 export: exit=$?"
$TD/mneme-store import --verify --archive $EV/msx136/store.mneme --manifest $EV/msx136/manifest.json --dest $EV/msx136/imported --key-hex $KEYHEX > $EV/msx136/import.log 2>&1; log "msx136 import --verify: exit=$?"

# --- MSX-130: 60-second fuzz loop
$EX/fuzz_receipts 60 > $EV/msx130/fuzz.log 2>&1; log "msx130 fuzz 60s: exit=$?"

# --- MSX-128: full 100k drill
free -m | head -2 > $EV/msx128/ram-gate.txt
$EX/drill_100k $EV/msx128/drill 100000 > $EV/msx128/drill.log 2>&1; log "msx128 drill 100000: exit=$?"

# --- MSX-132: paired bootstrap hybrid vs mem0
$TD/mneme-bench paired-bootstrap results/estate-v1_hybrid_question.json results/estate-v1_mem0_question.json --out $EV/msx132/paired-bootstrap.json > $EV/msx132/run.log 2>&1; log "msx132 paired-bootstrap: exit=$?"

# --- MSX-138: stratified reporting
$TD/mneme-bench stratified --set blind-estate/v1/test.json --results results/estate-v1_hybrid_question.json --out $EV/msx138/stratified.json > $EV/msx138/run.log 2>&1; log "msx138 stratified: exit=$?"

# --- MSX-135: contradiction curve
$EX/contradiction_curve --set blind-estate/v1/test.json > $EV/msx135/run.log 2>&1; log "msx135 contradiction curve: exit=$?"

# --- MSX-133: leakage audit over a COPY of a real
# bench-run spine store (never the live backfill store)
SRC=$(ls -d .tmp/bench-runs/hybrid-*/ 2>/dev/null | head -1)
log "msx133 audit target source: $SRC"
if [ -n "$SRC" ]; then
  cp -r "$SRC" $EV/msx133/store-copy
  $EX/leakage_audit --store-dir $EV/msx133/store-copy --set blind-estate/v1/test.json --set blind-estate/v2/test.json --out $EV/msx133/report.json > $EV/msx133/run.log 2>&1; log "msx133 leakage audit: exit=$?"
else
  log "msx133 leakage audit: exit=NOT-RUN (no bench-run store found)"
fi

# --- MSX-134: adversarial set authoring + freeze
$EX/author_adversarial --out-dir blind-estate/adversarial-v1 > $EV/msx134-run.log 2>&1; log "msx134 author adversarial: exit=$?"

# --- MSX-137: reproduce.sh (uses the private target dir)
CARGO_TARGET_DIR=$CARGO_TARGET_DIR bash reproduce.sh > $EV/msx137-run.log 2>&1; log "msx137 reproduce.sh: exit=$?"

log "ALL STEPS DONE"
