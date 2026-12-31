# C# and PowerShell readers cannot find the three promised examples

**Confusion when moving beyond the introductory snippets.** Guide and sample tree at `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`. The same description ships in `libraries-v0.3.1` at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. From a clean copy, open “For an agent or a script” in `docs/guide/libraries/README.md`. It promises mortgage, explain and loan in each language at the linked location.
2. Follow the link to `crates/calc-hosting-ffi/examples`. Look for C# and PowerShell source, including in subfolders. Try `find . -name '*.cs' -o -name '*.ps1'`.
3. Check the adjacent `../dotnet/examples` and the files under `expected`.

**Observed** — The only match in the linked directory is loan.ps1. The .cs.txt files contain output. C# source is under `../dotnet/examples/{Mortgage,Explain,Loan}/Program.cs`. There are no corresponding mortgage.ps1 or explain.ps1 samples in the linked folder. C, Python and JavaScript each have the three files.

**Expected** — Point C# readers at the projects and distinguish the single PowerShell workbook example from the three complete sets. This would let readers find the runnable programs directly.

**Reproduction** — 2/2 fresh copies of the linked examples directory, cross-checked against the tracked file list.
