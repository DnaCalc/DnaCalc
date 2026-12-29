#!/usr/bin/env bash
# Replace B1 by D1 and A1 by C1, changing 2+5 into 40+8.
set -eu
export AGENT_BROWSER_SESSION="argpick-$$"
trap 'agent-browser close >/dev/null 2>&1 || true' EXIT
agent-browser open "${1:?Pass the Classic preview URL}"
agent-browser set viewport 1500 880 2
agent-browser wait '[data-cell=A1]'
agent-browser click '[data-cell=A1]'
agent-browser batch --bail 'keyboard type 2' 'press Tab' 'keyboard type 5' 'press Tab' \
    'keyboard type 40' 'press Tab' 'keyboard type 8' 'press Enter' >/dev/null
agent-browser eval 'window.read = () => [document.querySelector(".dna-book-formula").value,
    document.querySelector("[data-cell=A3]").textContent];
    window.arg = () => document.querySelector("[data-field=\"function-arguments.0\"]");
    window.selected = () => arg().value.slice(arg().selectionStart, arg().selectionEnd); true'
agent-browser wait --fn '[..."ABCD"].map(c => document.querySelector(`[data-cell=${c}1]`).textContent).join() === "2,5,40,8"'
agent-browser click '[data-cell=A3]'
agent-browser fill .dna-book-formula '=SUM(A1+B1)'
agent-browser press Enter
agent-browser wait --fn 'read()[1] === "7"'
agent-browser click '[data-cell=A3]'
agent-browser wait --fn 'read()[0] === "=SUM(A1+B1)"'

field='[data-field="function-arguments.0"]'
open_box() {
    agent-browser press Shift+F3
    agent-browser wait '[data-dialog=function-arguments][data-dialog-ready=true]'
    agent-browser click "$field"
}
right() {
    agent-browser batch --bail 'press End' 'press Shift+ArrowLeft' 'press Shift+ArrowLeft' >/dev/null
    agent-browser wait --fn 'selected() === "B1"'
    agent-browser click '[data-cell=D1]'
    agent-browser wait --fn 'arg().value === "A1+D1"'
}
left() {
    agent-browser batch --bail 'press Home' 'press Shift+ArrowRight' 'press Shift+ArrowRight' >/dev/null
    agent-browser wait --fn 'selected() === "A1"'
    agent-browser eval '[arg().value, selected()]'
    agent-browser click '[data-cell=C1]'
}
accept() {
    agent-browser click '[data-dnacalc=dialog-ok]'
    agent-browser wait --fn '!arg() && __dnaProbe().stamp.calc === __dnaProbe().stamp.model'
}
undo() {
    agent-browser press Control+z
    agent-browser wait --fn "read()[1] === '$1'"
}
open_box
agent-browser fill "$field" 'C1+D1'
accept
agent-browser wait --fn 'read()[1] === "48"'
agent-browser eval 'window.typed = read(); ["typed", ...typed]'
undo 7

open_box
agent-browser press F2
right
accept
agent-browser wait --fn 'read()[1] === "10"'
open_box
agent-browser press F2
left
accept
agent-browser wait --fn 'JSON.stringify(read()) === JSON.stringify(typed)'
agent-browser eval '["separate", ...read()]'
undo 10
undo 7

# Without a new highlight, pointing again should replace the previous pick.
open_box
agent-browser press F2
right
agent-browser wait --fn 'selected() === "" && arg().selectionEnd === 5'
agent-browser click '[data-cell=C1]'
accept
agent-browser wait --fn 'read()[0] === "=SUM(A1+C1)" && read()[1] === "42"'
agent-browser eval '["same caret", ...read()]'
undo 7

open_box
agent-browser press F2
right
left
accept
agent-browser wait --fn 'read()[1] !== "7"'
agent-browser eval 'window.picked = read(); ["together", ...picked]'
undo 7
agent-browser press Control+y
agent-browser wait --fn 'JSON.stringify(read()) === JSON.stringify(picked)'
agent-browser eval '(() => { if (JSON.stringify(read()) !== JSON.stringify(typed)) throw Error("The two selections changed the wrong amount"); return read() })()'
