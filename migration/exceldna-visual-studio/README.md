# Excel-DNA adds DNA Calc to Visual Studio's Run button

`dna-calc-launch-profile.patch` is a change for [Excel-DNA](https://github.com/Excel-DNA/ExcelDna), made on its commit 9f4798e4 (Govert,
29 December 2026: "I agree we should tweak Excel-DNA to do this"). Apply it there with `git am`.

When Visual Studio builds an SDK-style project, Excel-DNA writes the launch profile `Excel` into `launchSettings.json`. With the change it
also adds the profile `DNA Calc` when DNA Calc is installed for the current user. That is the entry that the Workshop's button writes too
(`apps/dna-calc-desktop/src/visual_studio.rs`).

- It finds DNA Calc by `HKCU\Software\DNA Calc\DNA Calc`, value `InstallDir`, which our installer writes.
- A profile `DNA Calc` that is there already stays as it is, so a developer can add `--open` with a workbook.
- `DNACALC_DEBUGGING=1` in the profile does what `--debugging` does. A DNA Calc from before that option ignores the variable.
- Without Excel and with DNA Calc there is no warning about a missing Excel. With neither, all is as before.
- The project property `ExcelDnaDnaCalcExePath` names another `dna-calc-desktop.exe`. `%none%` turns the profile off.

The workflow `visual-studio` builds Excel-DNA with the change, runs its tests of launch profiles and debugs an add-in with it (parts
`excel-dna` and `excel-dna-net48`).
