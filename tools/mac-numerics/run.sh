#!/usr/bin/env bash
# One part of the comparison between machines (README.md here), on the machine it runs on. What it finds goes to
# target/mac-numerics, which the workflow keeps. `run.sh PART [ARGUMENT]`, on Windows with Git's bash.
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
out=$root/target/mac-numerics
mkdir -p "$out"
rosetta=x86_64-apple-darwin
exe=
[[ ${OS:-} == Windows_NT ]] && exe=.exe
apple=no
[[ $(uname -s) == Darwin && $(uname -m) == arm64 ]] && apple=yes

with_rosetta() {
  arch -x86_64 /usr/bin/true 2>/dev/null || softwareupdate --install-rosetta --agree-to-license
  rustup target add $rosetta
}

# Named and sorted, so that `diff` of two machines shows the blocks that differ.
probe() { # program, name
  local wrong=0
  "$1" same "$answers" "$seed" | sort >"$out/$2-same.tsv" || wrong=1
  "$1" system | gzip >"$out/$2-system.tsv.gz"
  "$1" excel-for-mac tools/mac-batch/excel-for-mac.tsv >"$out/$2-excel-for-mac.tsv"
  grep '^WRONG' "$out/$2-same.tsv" || true
  echo "$2: $(wc -l <"$out/$2-same.tsv") blocks, all together $(cut -f1-3 "$out/$2-same.tsv" | cksum)"
  return $wrong
}

atlas() { # name, arguments for cargo
  local name=$1
  shift
  cargo build --release --manifest-path tools/x87-atlas/Cargo.toml --target-dir target/atlas "$@"
  local program
  program=$(find target/atlas -name "x87-atlas$exe" -path "*${2:-release}*" -not -path '*/deps/*' | head -1)
  "$program" cpu | tee "$out/$name-cpu.txt"
  "$program" canary --listed "$out/$name-canary-rows" >"$out/$name-canary.tsv"
  "$program" deep >"$out/$name-deep.tsv"
}

part=$1
case $part in
probe)
  answers=${2:-100000}
  seed=${3:-1}
  failed=0
  cargo build --release -p calc-func --example machine-probe --example processor-speed
  probe "target/release/examples/machine-probe$exe" own || failed=1
  "target/release/examples/processor-speed$exe" | tee "$out/own-speed.tsv"
  if [[ $apple == yes ]]; then
    with_rosetta
    cargo build --release -p calc-func --example machine-probe --example processor-speed --target $rosetta
    probe target/$rosetta/release/examples/machine-probe rosetta || failed=1
    target/$rosetta/release/examples/processor-speed | tee "$out/rosetta-speed.tsv"
    atlas rosetta --target $rosetta
  elif [[ $(uname -m) == x86_64 ]] && ! [[ ${RUNNER_ARCH:-} == ARM64 ]]; then
    atlas own
  fi
  exit $failed
  ;;
tests)
  # Under Rosetta with the AMD model, and without the three tests that hold the machine's own x87 against Intel's and
  # AMD's: Rosetta calls itself an Intel processor and answers the four open instructions its own way.
  arguments=()
  skipped=()
  if [[ ${2:-} == rosetta ]]; then
    with_rosetta
    arguments=(--target $rosetta --features calc-func/x87-amd)
    skipped=(-- --skip models_against_this_processor --skip exp_and_ln_against_live_excel)
  fi
  cargo test -p calc-value -p calc-func --profile fuzz --no-fail-fast ${arguments[@]+"${arguments[@]}"} ${skipped[@]+"${skipped[@]}"} 2>&1 | tee "$out/tests.txt"
  ;;
vba)
  git clone --depth 1 https://github.com/DnaCalc/CalcVBA.git target/CalcVBA
  cd target/CalcVBA
  git log -1 --format='CalcVBA %H'
  cargo test --no-fail-fast -p calcvba-runtime -p calcvba-eval -p calcvba-lib -p calcvba-jit -p calcvba-vm3 -p calcvba-differential 2>&1 | tee "$out/vba.txt"
  ;;
questions)
  cargo build --release -p xtask-harness
  cp target/release/xtask-harness "$out/"
  strip "$out/xtask-harness"
  seeds=${2:-4}
  for ((seed = 1; seed <= seeds; seed++)); do echo "$seed"; done |
    xargs -P 4 -I{} target/release/xtask-harness fuzz smart questions --seed {} --out "$out/questions-{}.jsonl"
  gzip "$out"/questions-*.jsonl
  ;;
answers)
  # The questions are in target/questions.
  cargo build --release -p xtask-harness
  programs=("own=target/release/xtask-harness$exe")
  if [[ $apple == yes ]]; then
    with_rosetta
    cargo build --release -p xtask-harness --target $rosetta
    programs+=("rosetta=target/$rosetta/release/xtask-harness")
  fi
  for program in "${programs[@]}"; do
    for file in target/questions/questions-*.jsonl.gz; do
      echo "${program%%=*} ${program#*=} $file"
    done
  done | xargs -P 4 -L 1 bash -c \
    'gzip -dc "$2" | "$1" fuzz smart answer | gzip >"'"$out"'/$0-$(basename "$2" | sed s/questions/answers/)"'
  ;;
bank)
  git clone --depth 1 https://github.com/DnaCalc/CalcFunc-Evidence.git ../CalcFunc-Evidence
  cargo build --release -p xtask-harness
  # A run that finds a difference from Excel ends with a code of its own; the reports say which.
  "target/release/xtask-harness$exe" cells judge --report "$out/cells.json" >"$out/cells.txt" || true
  "target/release/xtask-harness$exe" witness judge --bank full --report "$out/bank.json" --trace "$out/bank.jsonl" >"$out/bank.txt" || true
  tail -5 "$out/cells.txt" "$out/bank.txt"
  gzip "$out"/*.json*
  ;;
compare)
  # Each folder of target/answers holds one machine's answers, target/questions the questions and the program.
  program=target/questions/xtask-harness
  chmod +x $program
  failed=0
  gzip -d target/questions/*.gz target/answers/*/*.gz
  first=$(ls -d target/answers/*ubuntu-24.04 | head -1)
  for file in target/answers/*/*-answers-*.jsonl; do
    number=${file##*-}
    [[ $file == "$first"/* ]] && continue
    name=$(basename "$(dirname "$file")")-$(basename "$file" .jsonl)
    $program fuzz smart same "target/questions/questions-$number" "$first/own-answers-$number" "$file" >"$out/$name.tsv" || failed=1
    echo "$name: $(tail -3 "$out/$name.tsv" | tr '\n' ';')"
  done
  exit $failed
  ;;
hunt)
  # The fuzzer looks for a question to which the ARM build and the Intel build under Rosetta answer otherwise, both as Intel.
  with_rosetta
  cargo build --release -p xtask-harness --target $rosetta --features calc-func/x87-intel
  cargo xtask fuzz smart run --against target/$rosetta/release/xtask-harness --folder "$out/hunt" \
    --minutes "${2:-60}" --excel-seconds 100000 | tee "$out/hunt.txt"
  ;;
*)
  echo "unknown part $part" >&2
  exit 2
  ;;
esac
