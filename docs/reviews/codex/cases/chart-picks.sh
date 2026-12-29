#!/usr/bin/env bash
# A series with two points. Compare the same change by typing and by pointing.
set -eu
export AGENT_BROWSER_SESSION="chart-pick-$$"
trap 'agent-browser close >/dev/null 2>&1 || true' EXIT
agent-browser open "${1:?Pass the Classic preview URL}"
agent-browser set viewport 1500 880 2
agent-browser wait '[data-cell=A1]'
agent-browser click '[data-cell=A1]'
keys=()
for row in 'Month Sales Week New' 'Jan 4 11 9' 'Feb 8 12 3'; do
    for item in $row; do
        keys+=("keyboard type $item")
        if [[ $item == "${row##* }" ]]; then keys+=('press Enter'); else keys+=('press Tab'); fi
    done
done
agent-browser batch --bail "${keys[@]}" >/dev/null
agent-browser wait --fn 'document.querySelector("[data-cell=D3]").textContent === "3"'
agent-browser click '[data-cell=A1]'
agent-browser drag '[data-cell=A1]' '[data-cell=B3]'
agent-browser press Alt+F1
mark='[data-dnacalc=chart-parts] [data-series="0"][data-point="0"]'
agent-browser wait "$mark"
agent-browser click "$mark"
agent-browser eval 'window.bar = document.querySelector(".dna-book-formula");
    window.chart = () => [bar.value, ...Array.from(document.querySelectorAll("[data-dnacalc=chart-parts] [data-series][data-point]"), e => Number(e.getAttribute("height")))];
    window.selected = () => bar.value.slice(bar.selectionStart, bar.selectionEnd);
    window.initial = "=SERIES(Sheet1!$B$1,Sheet1!$A$2:$A$3,Sheet1!$B$2:$B$3,1)";
    window.targetFormula = "=SERIES(Sheet1!$B$1,Sheet1!$C$2:$C$3,Sheet1!$D$2:$D$3,1)";
    window.version = () => __dnaProbe().stamp.model; true'
agent-browser wait --fn 'bar.value === initial'
agent-browser eval 'window.start = version(); chart()'
agent-browser fill .dna-book-formula '=SERIES(Sheet1!$B$1,Sheet1!$C$2:$C$3,Sheet1!$D$2:$D$3,1)'
agent-browser press Enter
agent-browser wait --fn 'version() > start && bar.value === targetFormula && chart()[1] > chart()[2]'
agent-browser eval 'window.control = chart(); ["typed", ...control]'
agent-browser press Control+z
agent-browser wait --fn 'bar.value === initial && chart()[1] < chart()[2]'

# Highlight a range including the sheet name. The caret ends just after each pick.
highlight() {
    local keys=()
    for ((i=0; i<$1; ++i)); do keys+=('press ArrowLeft'); done
    for ((i=0; i<16; ++i)); do keys+=('press Shift+ArrowLeft'); done
    agent-browser batch --bail "${keys[@]}" >/dev/null
    agent-browser eval 'selected()'
}
agent-browser click .dna-book-formula
agent-browser press End
highlight 3
agent-browser wait --fn 'selected() === "Sheet1!$B$2:$B$3"'
agent-browser drag '[data-cell=D2]' '[data-cell=D3]'
agent-browser wait --fn 'bar.value === initial.replace("$B$2:$B$3", "$D$2:$D$3")'
highlight 17
agent-browser wait --fn 'selected() === "Sheet1!$A$2:$A$3"'
agent-browser drag '[data-cell=C2]' '[data-cell=C3]'
agent-browser eval 'window.beforeEnter = version(); bar.value'
agent-browser press Enter
agent-browser wait --fn 'version() > beforeEnter && !bar.value.includes("$B$2:$B$3")'
agent-browser eval 'window.picked = chart(); ["picked", ...picked]'
agent-browser press Control+z
agent-browser wait --fn 'bar.value === initial && chart()[1] < chart()[2]'
agent-browser press Control+y
agent-browser wait --fn 'JSON.stringify(chart()) === JSON.stringify(picked)'
agent-browser eval '(() => { if (JSON.stringify(chart()) !== JSON.stringify(control)) throw Error("The series differs after two selections"); return chart() })()'
