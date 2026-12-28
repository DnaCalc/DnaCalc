#!/usr/bin/env bash
# One part of the comparison between machines (README.md here), on the machine it runs on. What it finds goes to
# target/mac-numerics, which the workflow keeps. `run.sh PART [ARGUMENT]`, on Windows with Git's bash.
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
out=$root/target/mac-numerics
mkdir -p "$out"
rosetta=x86_64-apple-darwin
# A program for Intel on a Windows ARM machine. Its x87 keeps 53 bits, so DNA Calc must do without (`keeps_64_bits`).
emulated=x86_64-pc-windows-msvc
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
  failed=0
  if [[ ${2:-} == emulated ]]; then
    answers=100000
    seed=1
    rustup target add $emulated
    cargo build --release -p calc-func --example machine-probe --example processor-speed --target $emulated
    probe target/$emulated/release/examples/machine-probe.exe emulated || failed=1
    target/$emulated/release/examples/processor-speed.exe | tee "$out/emulated-speed.tsv"
    atlas emulated --target $emulated
    exit $failed
  fi
  answers=${2:-100000}
  seed=${3:-1}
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
  elif [[ ${2:-} == emulated ]]; then
    rustup target add $emulated
    arguments=(--target $emulated)
    # These run the x87 instructions themselves, which keep 53 bits there. Everything a cell can ask is tested.
    skipped=(-- --skip soft87::hardware --skip excel_numeric::x87::tests --skip software_x87_arithmetic_matches_the_x87_hardware
      --skip chains_on_the_hardware_backend_equal_the_x87_assembly --skip software_chains_against_the_hardware
      --skip gamma_seed_agrees_on_hardware_and_software_x87 --skip extended_bands_equal_on_the_software_x87
      --skip hybrid_backends_give_the_soft_backends_bits
      # These hold our copies of Windows' C runtime against the machine's own, which is another one on ARM.
      --skip equal_the_windows_runtime --skip equals_the_windows_runtime)
  fi
  cargo test -p calc-value -p calc-func --profile fuzz --no-fail-fast ${arguments[@]+"${arguments[@]}"} ${skipped[@]+"${skipped[@]}"} 2>&1 | tee "$out/tests.txt"
  ;;
vba)
  git clone --depth 1 https://github.com/DnaCalc/CalcVBA.git target/CalcVBA
  cd target/CalcVBA
  git log -1 --format='CalcVBA %H'
  if [[ ${2:-} == emulated ]]; then
    rustup target add $emulated
    cargo test --no-fail-fast --target $emulated -p calcvba-eval -p calcvba-lib -p calcvba-vm3 -p calcvba-jit \
      -- --skip real::x87::tests 2>&1 | tee "$out/vba.txt"
    exit
  fi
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
  # As AMD on every machine: Excel's answers were recorded on one, and GitHub gives now an AMD, now an Intel processor.
  cargo build --release -p xtask-harness --features calc-func/x87-amd
  # A run that finds a difference from Excel ends with a code of its own; the reports say which.
  "target/release/xtask-harness$exe" cells judge --report "$out/cells.json" >"$out/cells.txt" || true
  "target/release/xtask-harness$exe" witness judge --bank full --report "$out/bank.json" --trace "$out/bank.jsonl" >"$out/bank.txt" || true
  tail -n 1 "$out/cells.txt"
  tail -n 5 "$out/bank.txt"
  cksum "$out"/*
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
excel-for-mac)
  # What a setting "like Excel for Mac" would give (like-excel-for-mac/README.md): this system's library asked aimed
  # questions, and a changed COPY of DNA Calc asked what Excel for Mac answered.
  python3 -m venv target/python
  target/python/bin/pip install --quiet gmpy2==2.3.2
  target/python/bin/python tools/mac-numerics/aimed.py questions "$out/aimed-questions.tsv"
  cksum "$out/aimed-questions.tsv"
  copy=${RUNNER_TEMP:-/tmp}/like-excel-for-mac
  rm -rf "$copy"
  mkdir "$copy"
  git archive HEAD | tar -x -C "$copy"
  python3 tools/mac-numerics/like-excel-for-mac/apply.py "$copy"
  builds=("own=")
  if [[ $apple == yes ]]; then
    with_rosetta
    builds+=("rosetta=$rosetta")
  fi
  for build in "${builds[@]}"; do
    name=${build%%=*}
    target=${build#*=}
    column=mac_rosetta
    [[ $apple == yes && $name == own ]] && column=mac_arm
    cargo build --release -p calc-func --example machine-probe ${target:+--target $target}
    "target/${target:+$target/}release/examples/machine-probe" library "$out/aimed-questions.tsv" | gzip >"$out/$name-aimed.tsv.gz"
    (cd "$copy" && cargo build --release -p xtask-harness ${target:+--target $target} --target-dir "$root/target/trial")
    program=target/trial/${target:+$target/}release/xtask-harness
    python3 tools/mac-numerics/like-excel-for-mac/ask.py "$program" tools/mac-batch/excel-for-mac.tsv \
      "$out/$name-recorded.tsv" $column | tee "$out/$name-recorded.txt"
    python3 tools/mac-numerics/like-excel-for-mac/ask.py "$program" tools/mac-batch/questions.tsv "$out/$name-questions.tsv"
  done
  sysctl -n machdep.cpu.brand_string 2>/dev/null || true
  sw_vers 2>/dev/null || true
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
