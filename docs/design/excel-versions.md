# Matching each Excel version

DNA Calc answers as a chosen version of Excel, as it calculates as a chosen processor ([x87 in CalcFunc](x87-in-calc-func.md)).
The newest version we know is the default. The owner decided this on 26 December 2026.

The promise is "as far as we know": a person chooses Excel 2611 on Intel, for example, and gets that Excel's answers to the
last bit wherever we have evidence. All versions are in the same program. A version's rule stays once it is in, and its tests
run with all the others.

## The versions

A version has Microsoft's name for it, year and month, and a build. People choose by the name.

| Version | Build | Our answers |
|---|---|---|
| 2612 (default) | 20729 | yes, since 25 December 2026 |
| 2611 | 20625 | many |
| 2610 | 20527 | many |
| 2609 | 20430 | many |
| 2608 | 20326 | very few |
| 2607 | 20228 | some |
| 2606 | 20131 | some |

Several versions are in use at the same time: Microsoft supports 2609 to 2611 on its enterprise channels into 2027, and 2608
on Windows 10 to October 2028.

## The changes

| Function | Older rule | Newer rule | Last seen, first seen | Evidence |
|---|---|---|---|---|
| DATE | A year from 10000 on counts as 10000, so that a month below 1 brings it back into the calendar. Of a negative year the low 16 bits are kept. `=DATE(10000,0,31)` is 2958465 | `#NUM!` for a year from 10000 on or below -32768 | 2609, 2610 | 5,042 inputs asked in both; the older rule also gives all 21,406 answers of 20430 in the date runs of the evidence repository |
| FIELDVALUE | The value is never read: an error given as the value is `#FIELD!` | That error is the answer | 2611, 2612 | The same formula asked in both, the older answer by two routes, the newer in three runs. Seen on one PC |

FORECAST.ETS with missing arguments was once reported as a change and withdrawn: the older Excel had only been asked similar
formulas.

## How a function follows a version

- The version comes in with the calculation: `CalcEnvironment::excel_version`. A caller that names none gets the newest.
- All changes stand in one list, `Change` in `crates/calc-func/src/excel_version.rs`: the last build seen with the older rule and
  the first seen with the newer. When we learn more exactly when a change came, only the list is corrected.
- A function asks `version.has(Change::...)`. It never compares versions or builds itself.
- It declares `ContextFacility::ExcelVersion` in the catalogue. A build with debug assertions stops a function that asks
  without declaring it (`declared.rs`).
- A version between the last older and the first newer build takes the older rule, and that is not measured.
- A change is a rule about Excel, never a table of answers. Changes in how arguments or formulas are read go in the same list.
- Each change keeps formulas with both answers, and `crates/calc-func/tests/excel_versions.rs` checks both.
- Microsoft can repair an older version after a newer one is out. When that first matters, a change can name the full build
  within a version; today's list has no such case.

Version and processor are two choices. Excel's workbook setting `CompatibilityVersion` (1 or 2) is something else again.

## Where it is chosen

It stands beside the processor's setting, and no file keeps it.

- The C libraries: `dna_settings.excel_version`, 0 for the newest, and `dna_excel_version`. The wrappers have it too.
- A program that drives DNA Calc through COM: `Application.DnaCalcExcelVersion`.
- A page: `Operation::SetExcelVersion` and `WorkbookSummary.excel_version`. In DNA Calc: File, Options, Processor and Excel
  Version.

`Application.Build` gives the build of the chosen version, so a macro that looks at it agrees with the functions.

## When a difference is a version change

All of these must hold. Until then the difference is *suspected*: it is listed with both answers and gets no switch.

1. The very same formula text and cell contents were asked in both versions, and Excel read back the same inputs. A similar
   formula is not enough.
2. Region, separators, date system, compatibility version, calculation mode and processor were the same.
3. The older answer was recorded with its build and seen on more than one occasion.
4. The newer answer was asked twice, the second time in a freshly started Excel and by another route.
5. One rule explains the whole group, and it predicted fresh answers correctly.
6. A second installation agrees, or the list says "seen on one PC". Our one Excel is the PC's.

Microsoft can turn a feature on for some people within one version. The build does not explain such a difference, so it stays
suspected.

## Evidence

- Every answer keeps its full build, such as 16.0.20625.20232, with its processor and region. New answers are added beside
  older ones and never replace them.
- Comparing as 2611 uses the answers of 2611. Another version's answer counts as "assumed unchanged", and not at all where a
  known change lies between. `cargo xtask corpus` answers as the version its capture names. `witness judge` does not do this yet: it takes the newest build's answer.
- A set of answers that names no build proves nothing about versions.

## When Excel is updated

Excel on the PC updates as usual and is never held.

1. Soon after a new version arrives it answers a fixed set of questions under the same settings: formulas for every function,
   every known change and every suspected one.
2. The answers are compared with those of the version before, and are then the older side for the next update.
3. A difference is checked as above. The older version cannot be asked again, so a difference outside the set stays suspected
   unless the very same formula was on record.
4. The new version is added to the list and becomes the default, and the release text names every changed answer.

When someone brings a version of their own, it is asked the fixed set first, then the smart fuzzer runs against it with DNA Calc
set to that version. Each difference is a fault of ours in every version, a known change whose dates we can narrow, or a new
change. The next build has what was learned, for everyone.
