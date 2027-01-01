# Long runs

Works with DNA Calc on Windows for minutes or hours, as a person and as another program do, and finds what grows with each
round: memory, handles, drawing objects, threads, the page's own objects, files left behind, and the time a round takes.

It knows nothing of DNA Calc's code. It starts the program with data folders of its own, works it by COM, and by keys and
the mouse through the page's DevTools port, and asks Windows about the program and the browser processes below it. So it can
look at a published version too. It builds on every system, and works on Windows.

```powershell
cargo build -p long-run
target\debug\long-run.exe work --program target\debug\dna-calc-desktop.exe --assets <page folder> --out target\long-run `
  --xll <an XLL without .NET> --dotnet-xll <LongRun.xll of addin/> --minutes 4 --only sheets,charts
target\debug\long-run.exe list        # the scenarios
target\debug\long-run.exe planted --out target\planted
```

DNA Calc's window shows while it works. On somebody's own machine start it with `tools/excel-session/on-private-desktop.ps1`.

## At GitHub

The workflow `long-run` builds the program, runs all scenarios in five shares and writes one report on the run's page.
`page` is the number of a run of the workflow `program`, which built the page. With four minutes each it takes about an hour.

```sh
gh api -X POST repos/DnaCalc/DnaCalc/actions/workflows/long-run.yml/dispatches -f ref=master -f 'inputs[page]=<run>' -f 'inputs[minutes]=4'
```

`program` takes the built program of an earlier run of `long-run`, to look at one scenario again and for longer without a build.
GitHub's machines have no graphics card. What only a card's driver does shows on a real PC.

## How it judges

Every scenario has a fresh program, does one kind of thing again and again, and puts everything back as it was. About 25
times in its span it lets the program rest, asks the page to collect its garbage, and counts; each count is the lowest of four looks.
`src/trend.rs` leaves out the first 30 percent, when caches fill, and then calls a count

- **grows**: it rises from round to round to the end, by more than the smallest amount in `src/limits.rs`;
- **levels off**: it rose and nearly stopped;
- **steady**: neither.

The run fails when a count grows that `known.tsv` does not accept, when a step fails or takes longer than 150 seconds, when
the program ends by itself, or when a process is left after Quit. `known.tsv` holds growth that is looked into or accepted,
with the most it may be for each round and the reason or bead.

`planted` is the proof of the runner: it starts itself as a program that leaves an event, a brush, a menu, a thread or memory
behind in each round, and must find each, and nothing in a program that leaves nothing.

## What a run leaves

| File | What |
|---|---|
| `report.md` | What grows, what levels off, every scenario |
| `report.html` | The curve of every count |
| `findings.tsv`, `samples.tsv`, `endings.tsv` | The same as tables. `long-run report <out> <folder>…` makes the reports again from them, or one from several runs |
| `<scenario>.png`, `<scenario>.log` | The window at the end, and what the program wrote |

A count is given for each role: `program`, the browser's own `browser`, `renderer`, `gpu-process` and `utility`, and `page` for the
page's objects. When handles grow, the report names their kinds (`handle:Event` and the like in `samples.tsv`).

## A new scenario

Add a line to `SCENARIOS` in `src/rounds.rs` with its round, which has to leave everything as it found it and should check
one value, so that a round that does nothing is no proof.
