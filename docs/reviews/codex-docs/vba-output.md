# The Linux VBA example saves a file literally named C:\Temp\made.xlsx

**Confusion when collecting the output.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, CLI v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `09ef964092a49686e6350d52587d5b7d400c2697`.

1. In a fresh folder unpack the Linux x64 C release as in `docs/guide/libraries/c.md`. Put the CLI on PATH. Create two empty folders called demo and run. Put the package's `lib/libdnacalc.so`, [guide.xlsm](cases/vba53/guide.xlsm) and [linux.xlsm](cases/vba53/linux.xlsm) in demo.
2. Change to run. Inspect both files with `dnacalc text ../demo/guide.xlsm` and `dnacalc text ../demo/linux.xlsm`. They contain the supplied DnaCalc module and the first example in `guide/vba.md` inside Examples.Demo. The second uses just `made.xlsx` for the save. Only run inspected files and a verified library here. Declare requires Unguarded.
3. Run the following commands in Bash.

   ```sh
   dnacalc run ../demo/guide.xlsm --macro Examples.Demo --macro-level unguarded --json
   ls -1
   dnacalc text 'C:\Temp\made.xlsx'
   dnacalc run ../demo/linux.xlsm --macro Examples.Demo --macro-level unguarded --json
   cmp 'C:\Temp\made.xlsx' made.xlsx
   ```

4. Repeat in another empty folder beside demo, adding `--windows-compatibility` to both run commands as suggested for Windows paths by section 3 of the Linux guide.

**Observed** — Both calls succeed and print 2289.66708460395 and 10 on standard error. The first creates one file in run. Its name includes the colon and both backslashes. There is no made.xlsx in demo or a Temp subdirectory. The second creates made.xlsx in run. The files are byte-identical with A1 equal to 5 and B1 equal to 10. Windows compatibility leaves the names unchanged.

**Expected** — The first example explicitly covers Linux. Readers need to know that DnaWorkbookSave passes the string to the native library, which treats it as a Linux path. Give a Linux filename and say that a relative name starts in the process's working directory. The Windows path is easy to mistake for a location on the mapped C drive described in `docs/user/macros.md`. The native library's behaviour may be intentional.

**Reproduction** — 2/2 fresh directories and archive extractions, four independent CLI processes per directory. Also reproduced with both JIT and VM3 on the same example in a workbook containing additional procedures.
