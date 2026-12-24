# UI explorer

A page that shows pictures of the running application. Pick any part and it says what the part is called, what it is for, how it is declared, which command it runs and what the page really sends to the host. The names and levels are those of [the UI model](../../design/front-end/UI_MODEL.md).

## Make it again

Serve a page bundle (for example `cargo xtask app bundle classic-preview`, then any static file server on the bundle folder) and run:

```
node docs/guide/ui-explorer/capture.mjs http://127.0.0.1:8099/
```

It needs Node and Playwright with Chromium (`NODE_PATH` must reach `playwright`), takes about a minute and writes `target/ui-explorer/`: `index.html`, `data.json` and one picture for each screen. Look at it through a file server, not as a file.

## Where its facts come from

| Fact | Source |
|---|---|
| Names and purposes of the parts of the screen | `parts.json`, written by hand |
| Commands, keys, Office ids, blocks | `docs/guide/skinning/catalogue.json` |
| Places on the ribbon and in Retro | `docs/guide/skinning/examples/starters/` |
| Where each part is on a picture | the live page |
| What a button sends | recorded while the capture presses it |
| What a message means | the doc comments in `crates/calc-skin` |

`parts.json` names a line of source for each part. When that line is gone the capture stops and says so. A scene or a button that cannot be captured also stops it.

Add a scene in `lanes` in `capture.mjs`. Add a part in `parts.json`: `select` finds it in the page, `level` is `region`, `block`, `view` or `arrangement`.

## Press everything

`press-everything.mjs` is a check, not a part of the explorer. It opens every tab of Classic's ribbon and presses every button and menu entry, each on the same cell of the same workbook, and lists the ones that stop the page, report a fault or cannot be reached. It also lists the places that have no command yet.

```
node docs/guide/ui-explorer/press-everything.mjs http://127.0.0.1:8099/
```

All tabs take about ten minutes. Name tab ids to press only those, for example `r w` for Review and View.
