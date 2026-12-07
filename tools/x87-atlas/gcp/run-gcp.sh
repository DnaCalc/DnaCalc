#!/usr/bin/env bash
# Runs the x87 atlas on six Google Cloud CPU families (bead dc-gj1cr.12). Probes only: the tool runs x87
# instructions from its own program and reads cpuinfo; nothing is extracted, dumped or unlocked.
# Creates only the spot VMs (and their boot disks) labelled dnacalc-job=x87; deletes them on every exit.
# usage: run-gcp.sh [family...]   (default: n2 n2d c3 c3d c4 c4d)
set -u
PROJECT=dnacalc-hw
ZONES=(us-central1-a us-central1-b)
FAMILIES=(n2 n2d c3 c3d c4 c4d)
REPO=$(cd "$(dirname "$0")/../../.." && pwd)
OUT=$REPO/docs/x87-atlas/hosts
LOG=${LOG:-$HOME/codex-runs/gcp1/run.log}
BIN=$REPO/tools/x87-atlas/target/x86_64-unknown-linux-musl/release/x87-atlas
STAMP=$(date +%Y%m%d%H%M%S)
IMAGE_FAMILY=debian-12
IMAGE_PROJECT=debian-cloud
[ $# -gt 0 ] && FAMILIES=("$@")

cleanup() {
  local names n
  trap - EXIT
  for n in 1 2 3; do
    names=$(gcloud compute instances list --project $PROJECT --filter="labels.dnacalc-job=x87" --format="value(name,zone.basename())" 2>/dev/null)
    [ -z "$names" ] && break
    echo "$names" | while read -r name zone; do
      gcloud compute instances delete "$name" --zone "$zone" --project $PROJECT --quiet >>"$LOG" 2>&1
    done
  done
  echo "remaining instances:" | tee -a "$LOG"
  gcloud compute instances list --project $PROJECT 2>&1 | tee -a "$LOG"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

( cd "$REPO/tools/x87-atlas" && cargo build --release --target x86_64-unknown-linux-musl ) || exit 1

disk_type() { case $1 in n2|n2d) echo pd-balanced;; *) echo hyperdisk-balanced;; esac; }

run_family() {
  local fam=$1 name=x87-$1-$STAMP zone created=0 dest=$OUT/gcp-$1
  for zone in "${ZONES[@]}"; do
    if gcloud compute instances create "$name" --project $PROJECT --zone "$zone" \
        --machine-type "$fam-standard-4" --provisioning-model=SPOT --max-run-duration=2h \
        --instance-termination-action=DELETE --labels dnacalc-job=x87 \
        --image-family $IMAGE_FAMILY --image-project $IMAGE_PROJECT \
        --boot-disk-type "$(disk_type "$fam")" --boot-disk-size 20GB >>"$LOG.$fam" 2>&1; then
      created=1; break
    fi
    echo "$fam: create failed in $zone" >>"$LOG.$fam"
  done
  mkdir -p "$dest"
  if [ $created = 0 ]; then
    echo "SKIPPED: no spot capacity or create failed in ${ZONES[*]} (see run log)" > "$dest/run-notes.md"
    echo "$fam SKIPPED"; return
  fi
  local ok=0 i
  for i in $(seq 1 30); do
    gcloud compute ssh "$name" --zone "$zone" --project $PROJECT --quiet --command true >>"$LOG.$fam" 2>&1 && { ok=1; break; }
    sleep 10
  done
  if [ $ok = 0 ]; then
    echo "SKIPPED: ssh never came up in $zone" > "$dest/run-notes.md"; echo "$fam ssh FAILED"
    gcloud compute instances delete "$name" --zone "$zone" --project $PROJECT --quiet >>"$LOG.$fam" 2>&1; return
  fi
  gcloud compute scp "$BIN" "$name:x87-atlas" --zone "$zone" --project $PROJECT --quiet >>"$LOG.$fam" 2>&1
  gcloud compute ssh "$name" --zone "$zone" --project $PROJECT --quiet --command '
    chmod +x x87-atlas && mkdir -p r && cd r &&
    ../x87-atlas cpu > cpu.txt 2>&1;
    ../x87-atlas selftest > selftest.txt 2>&1;
    ../x87-atlas settle > settle.txt 2>&1;
    ../x87-atlas canary > canary.tsv 2>canary.err;
    ../x87-atlas deep > deep.tsv 2>deep.err;
    ../x87-atlas bench > bench.txt 2>&1;
    { grep -m1 "model name" /proc/cpuinfo; grep -m1 microcode /proc/cpuinfo; . /etc/os-release; echo "os: $PRETTY_NAME"; uname -r; } > sys.txt' >>"$LOG.$fam" 2>&1
  gcloud compute scp --recurse "$name:r/*" "$dest/" --zone "$zone" --project $PROJECT --quiet >>"$LOG.$fam" 2>&1
  {
    echo "# gcp-$fam run notes"
    echo "- machine type: $fam-standard-4, spot, zone $zone, project $PROJECT"
    echo "- image: family $IMAGE_FAMILY ($(gcloud compute images describe-from-family $IMAGE_FAMILY --project $IMAGE_PROJECT --format='value(name)' 2>/dev/null))"
    echo "- run: $(date -u +%FT%TZ), tool built --release --target x86_64-unknown-linux-musl at commit $(git -C "$REPO" rev-parse --short HEAD)"
    echo "- cpu and microcode as the guest's /proc/cpuinfo reports them under the hypervisor:"
    sed 's/^/    /' "$dest/sys.txt" 2>/dev/null
    echo "- files: cpu.txt selftest.txt settle.txt canary.tsv deep.tsv bench.txt (probes only; no microcode extraction, dumps, debug modes or side channels)"
  } > "$dest/run-notes.md"
  rm -f "$dest/canary.err" "$dest/deep.err" "$dest/sys.txt" 2>/dev/null
  gcloud compute instances delete "$name" --zone "$zone" --project $PROJECT --quiet >>"$LOG.$fam" 2>&1
  echo "$fam done in $zone"
}

for f in "${FAMILIES[@]}"; do run_family "$f" & done
wait
echo "all families finished"
