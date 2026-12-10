# Guarded macro workbook parity

The 65 original VBA entries cover seven groups. The group modules and the starting data in
`make-inputs.py` are the full fixture source. The Results sheet names every entry and reserves
one row for its readbacks. The runner opens a fresh copy of the group's workbook for each entry.
Each case saves under its own output directory, including incomplete saves when a macro errors.

The clipboard, chart, path, file and Dictionary cases were selected using mac1's
`tables/c1a4cc63f/pt1/corpus-features.tsv` and `corpus-com-classes.tsv`. Those tables count 81 clean
projects using the clipboard, 20 using chart features, 30 using workbook paths, 16 using Dir and
7 using Scripting.Dictionary. The member TSV contains only its header. The repository's
[member census](../../../docs/plan/macro-host-member-census.md) and
[refusal ranking](../../../docs/plan/macro-host-corpus-ranking.tsv) supplied additional leads for
the shape, chart, filtering, protection and Range cases. These entries are coverage probes.
Their match rate describes this packet.

Build the workbook writer and the headless application from the repository root.

```sh
CARGO_BUILD_JOBS=4 CARGO_PROFILE_DEV_DEBUG=0 cargo build --locked -p dnacalc --bin dnacalc --example macro_parity_inputs
python3 tools/excel-session/macro-parity/make-inputs.py target/debug/examples/macro_parity_inputs /path/to/packet
python3 tools/excel-session/macro-parity/run-dna.py target/debug/dnacalc /path/to/packet /path/to/guarded
```

The DNA runner requires Linux with the CLI's Landlock sandbox. It pins the binary, records its
SHA-256 and explicitly selects VM3 and JIT for the Guarded file project. Each invocation gets its
own mounted folder and the authored stock text input.

Use the Windows Excel session host on a private desktop for the packet's `excel-job.ps1`,
with JSON parameters `Packet` and `Answers` set to the absolute packet and fresh answer paths.
Keep the session receipt and private-desktop guard. Run under the installation's existing macro
policy. The job writes input and output hashes and the Excel version, build and culture per case.
It also saves one no-macro control for each group. DNA Calc saves the same controls.

```sh
python3 tools/excel-session/macro-parity/compare.py /path/to/packet /path/to/guarded /path/to/windows-answers /path/to/report
```

`status.tsv` has one line per entry, with a combined verdict and both backend details.
`differences.json` retains full property differences. A match needs successful runs, an Excel
readback, and equal final saved values for the Results row and every compared property that
changed relative to either host's no-macro control. The comparison covers stored values and
formulas, resolved style components, dimensions, names, protection options and password presence,
sheet visibility and order, filters, validation, conditional-format rules and drawings. Chart
and shape geometry is compared structurally. Formula numbers are the saved values. Missing
Excel evidence is recorded as a failed comparison with the capture still pending.
