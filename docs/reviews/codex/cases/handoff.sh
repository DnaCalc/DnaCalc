#!/usr/bin/env bash
# Run from the checkout under test. Pass an output directory for the build and traces.
set -euo pipefail
cases=$(dirname "$(realpath "$0")")
out=$(realpath -m "${1:?give an output directory}")
mkdir -p "$out"
run=$(mktemp -d "$out/handoff.XXXXXX")
export HANDOFF_DUMP="$run/orders.dump" VIEWPORT_TURNS="$run/turns"
timeout 60 lean -DwarningAsError=true "$cases/WorkerSlots.lean" > "$VIEWPORT_TURNS" || { cat "$VIEWPORT_TURNS"; exit 1; }
export NAME_VISITS="$run/visits"
timeout 60 lean -DwarningAsError=true "$cases/NameVisits.lean" > "$NAME_VISITS" || { cat "$NAME_VISITS"; exit 1; }
timeout 60 lean -DwarningAsError=true "$cases/Revisions.lean"

# Keep TLC's counterexamples and the two native replay inputs out of the source tree.
cp "$cases/"{ArrayHandoff,Revisions}.{tla,cfg} "$run/"
tlc=(java -XX:+UseParallelGC -Xmx1g -cp "${TLA2TOOLS_JAR:-/usr/local/share/tla2tools.jar}" tlc2.TLC -workers 2)
timeout 60 "${tlc[@]}" -metadir "$run/meta" -dump "$run/orders" \
    -config "$run/ArrayHandoff.cfg" "$run/ArrayHandoff.tla"
export REVISION_DUMP="$run/revisions.dump"
timeout 60 "${tlc[@]}" -metadir "$run/meta-revisions" -dump "$run/revisions" \
    -config "$run/Revisions.cfg" "$run/Revisions.tla"
for fault in skip-next lost-wake reuse no-restart late lost cache stuck; do
    case "$fault" in
        late|lost|cache|stuck) model=Revisions ;;
        *) model=ArrayHandoff ;;
    esac
    sed "s/\"none\"/\"$fault\"/" "$cases/$model.cfg" > "$run/$fault.cfg"
    status=0
    timeout 60 "${tlc[@]}" -metadir "$run/meta-$fault" -config "$run/$fault.cfg" \
        "$run/$model.tla" > "$run/$fault.log" 2>&1 || status=$?
    case "$fault" in
        no-restart|stuck) expected=13; reason='Temporal properties were violated' ;;
        reuse|late) expected=12; reason='Invariant Fresh is violated' ;;
        cache) expected=12; reason='Invariant Snapshot is violated' ;;
        *) expected=12; reason='Invariant Complete is violated' ;;
    esac
    if [[ $status != "$expected" ]] || ! grep -Fq "$reason" "$run/$fault.log"; then
        cat "$run/$fault.log"
        exit 1
    fi
    echo "$fault: $reason (expected)"
done

unset RUST_MIN_STACK
timeout 900 bash "$cases/entry.sh" handoff::switched_source "$out"
timeout 180 "$out/entry" --exact handoff::arrays handoff::slots handoff::scroll handoff::nested --test-threads=1 --nocapture
timeout 180 "$out/entry" --exact handoff::name_visits --nocapture
timeout 900 "$out/entry" handoff::revisions:: --test-threads=3 --nocapture
