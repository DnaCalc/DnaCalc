#!/usr/bin/env bash
set -eu
cp "$1/apps/dna-calc-preview/tests/fixtures/macro-callbacks.xlsm" book.xlsm
dnacalc set book.xlsm C4 '=TODAY()' D4 '=IF(B4=C4,"Today",IF(B4>C4,"Future","Past"))' --out check.xlsm --json > prepared.json
for zone in UTC Etc/GMT-12 Etc/GMT+12; do
    export TZ="$zone"
    date '+%Z %F'
    date -u '+UTC %F'
    dnacalc run check.xlsm --macro Module1.Ring --macro-level guarded --out result.xlsm --json > invocation.json
    dnacalc text result.xlsm | grep '^Sheet1!'
done
