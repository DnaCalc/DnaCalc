#!/usr/bin/env bash
# Search for s: only West (12) matches. The speed of the keys must not sort the data.
set -eu
export AGENT_BROWSER_SESSION="filter-$$"
trap 'agent-browser close >/dev/null 2>&1 || true' EXIT
ab() { agent-browser "$@" >/dev/null; }
ab open "${1:?Pass the Classic preview URL}"
ab set viewport 1490 930 2
ab wait '[data-cell=B3]'
ab wait --fn 'window.__dnaProbe?.().mode === "Ready" && document.querySelector("[data-cell=A1]")?.ariaSelected === "true"'
ab eval 'window.textAt = cell => document.querySelector(`[data-cell=${cell}]`)?.textContent;
    window.rows = () => [2,3].map(n => document.querySelector(`[data-cell=A${n}]`)?.getBoundingClientRect().height ? textAt("A"+n) : "-").join();
    window.read = () => [textAt("A1"), rows(), textAt("B2"), textAt("D1")].join("/"); true'
ab click '[data-cell=A1]'
ab batch --bail 'keyboard type Region' 'press Enter' 'keyboard type West' 'press Enter' 'keyboard type North' 'press Enter'
ab wait --fn 'rows() === "West,North"'
ab click '[data-cell=B1]'
ab batch --bail 'keyboard type Sales' 'press Enter' 'keyboard type 12' 'press Enter' 'keyboard type 17' 'press Enter'
ab wait --fn 'textAt("B3") === "17"'
ab click '[data-cell=D1]'
ab fill .dna-book-formula '=SUBTOTAL(109,B2:B3)'
ab press Enter
ab wait --fn 'textAt("D1") === "29"'
ab click '[data-cell=A1]'
ab press Control+Shift+l
ab wait '[data-cell=A1][data-filter-header=true]'
ab eval 'window.eventsSeen = [];
    for (const kind of ["focusin", "keydown", "click"]) document.addEventListener(kind, event => {
        const el = event.target;
        eventsSeen.push([performance.now().toFixed(1), kind, event.key, el.dataset.filterEntry ?? el.dataset.dnacalc ?? el.tagName, el.value, event.isTrusted]);
    }, true); true'

# Let the browser deliver each key. Only the control waits between opening and searching.
for ((n=0; n<=32; n++)); do
    ab click '[data-cell=A1]'
    ab wait --fn '__dnaProbe().mode === "Ready" && document.activeElement.dataset.dnacalc === "grid" && document.querySelector("[data-cell=A1]").ariaSelected === "true" && read() === "Region/West,North/12/29"'
    ab eval 'eventsSeen.length = 0; true'
    if (( n == 0 )); then
        ab press Alt+ArrowDown
        ab wait --fn 'document.activeElement.dataset.dnacalc === "column-entry-list"'
        ab press e
        ab wait --fn 'document.activeElement.tagName === "INPUT"'
        ab press s
    else
        ab batch --bail 'press Alt+ArrowDown' 'press e' 'press s'
    fi
    ab wait --fn 'document.activeElement.tagName === "INPUT" || document.activeElement.tagName === "TEXTAREA"'
    ab press Enter
    ab wait --fn '__dnaProbe().mode === "Ready" && document.activeElement.dataset.dnacalc === "grid" && (read() === "Region/West,-/12/12" || read() === "e/North,West/17/29")' || {
        agent-browser eval '[read(), eventsSeen]'; exit 2;
    }
    if (( n == 0 )); then
        ab wait --fn 'read() === "Region/West,-/12/12"'
        agent-browser eval '["paced", read()]'
    elif [[ $(agent-browser eval 'textAt("A1") === "e"') == true ]]; then
        agent-browser eval "['quick trial $n', read(), eventsSeen]"
        ab press Control+z
        ab wait --fn 'read() === "Region/North,West/17/29"'
        ab press Control+z
        ab wait --fn 'read() === "Region/West,North/12/29"'
        ab press Control+y
        ab wait --fn 'read() === "Region/North,West/17/29"'
        ab press Control+y
        ab wait --fn 'read() === "e/North,West/17/29"'
        agent-browser eval '["redo", read()]'
        echo 'Search sorted both rows and changed the header.' >&2
        exit 1
    fi
    ab press Control+z
    ab wait --fn 'read() === "Region/West,North/12/29"'
done
echo 'No wrong sort in 32 trials. The order of key delivery depends on timing.'
