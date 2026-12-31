set -eu
run_check() {
  local log=$1
  shift
  echo "$log"
  result=0
  dnacalc "$@" --addin FirstAddIn.xll --macro-level unguarded --json >"$log.json" 2>"$log.err" || result=$?
  echo "$result" >"$log.status"
}
for mode in direct fallback plain; do
 case $mode in
 direct) f='=SLOW_TWICE(B1)';;
 fallback) f='=IFERROR(SLOW_TWICE(B1),B1)';;
 plain) f='=B1*2';;
 esac
 run_check "$mode-set" set book.xlsx B2 "$f" --out "$mode.xlsx" --wait 5
 for wait in 5 0; do
   prefix=$mode-$wait
   run_check "$prefix-get" get "$mode.xlsx" B2 B4 --wait "$wait"
   run_check "$prefix-diff" diff "$mode.xlsx" --wait "$wait"
   run_check "$prefix-print" print "$mode.xlsx" --out "$prefix.pdf" --wait "$wait"
   run_check "$prefix-recalc" recalc "$mode.xlsx" --out "$prefix.xlsx" --wait "$wait"
 done
done
