# One accepted batch blocks Undo, including earlier steps

**Repaired in [7b845bb04](https://github.com/DnaCalc/DnaCalc/commit/7b845bb04f371de796e6b7da8dcb590050d599cc) · 2026-12-29 · DNA Calc**

On clean master `8404e2875` one Undo restored the visible worksheet, the name and history depths `(2, 1)`.

## Original failure

A client hides a worksheet and removes a workbook name referring to it in the same command. Both edits happen. Undo refuses the command, leaves the sheet hidden and the name missing, and stays on the same history entry. A second Undo fails again. A person using this client can no longer step back to earlier edits through Undo.

This is a public skin API case. I did not find a built-in menu that submits this exact combination. The Notebook's usual delete-sheet command restored the name, its reader, its anchors and its document correctly. Its unhide option leaves the names alone.

Checked on master `30e6bf97d41aaa4e0d9420bb22e4377b54a04c7a` with a fresh build. The combined operation was introduced in `868361101`.

## Reproduce from the repository root

The [case](cases/visibility.rs) starts with a blank workbook. It adds Away, defines Flights as `=Away!$A$1`, then removes Flights and hides Away in one batch. No cell content, view document or saved file is needed.

```sh
out=$(mktemp -d)
cargo build --locked --target-dir "$out" --config 'profile.dev.package."*".opt-level=0' -p calc-skin-host
deps="$out/debug/deps"
rustc --edition 2024 -L "dependency=$deps" \
  --extern calc_host=$(echo "$deps"/libcalc_host-*.rlib) \
  --extern calc_skin=$(echo "$deps"/libcalc_skin-*.rlib) \
  --extern calc_skin_host=$(echo "$deps"/libcalc_skin_host-*.rlib) \
  docs/reviews/codex/cases/visibility.rs -o "$out/visibility"
"$out/visibility"
```

**Actual** — Both Undo attempts return `Submit one worksheet operation per command`. The case prints `(false, 0, (3, 0))` twice and fails. Those fields are visibility, number of names, and undo and redo depth.

**Expected** — One Undo restores `(true, 1, (2, 1))`. The host accepted the operation as one undoable step. If this combination should be unsupported, it should be refused before committing. Each change alone undoes successfully. Reversing their order in the request or changing hide to unhide also reproduced the failure.

## Why

- `crates/calc-skin-host/src/batch.rs:104–109,1133–1135,1172–1174,3408–3413` explicitly permits name removals beside the worksheet operation and sorts the sheet edit last.
- `crates/calc-host/src/history.rs:613–619,904–909` builds the inverse in the opposite order. It appends the visibility change before restoring the names.
- `crates/calc-doc/src/edit.rs:491–499` accepts RestoreNames beside a visibility change only when the sheet operation is last. `crates/calc-host/src/command.rs:1449–1457` therefore rejects this inverse.

Check both visibility directions with and without a view edit. The existing `crates/calc-skin-host/tests/sheet_identity.rs:745–787` covers deletion, which takes a different history path. Neither dc-qwlhk nor the other tracker entries and prior reviews I found described this combination.
