# The Intel batch

A few functions use instructions whose last bit differs between AMD and Intel processors, such as the processor's own
sine and logarithm. Every answer of Excel that we have comes from an AMD processor. This batch tells what the same Excel
answers on an Intel one.

`questions.tsv` holds 558 questions on 21 functions and never changes:

- 222 `last-bit` questions, where DNA Calc on an Intel processor gives another last bit than Excel on AMD did
  (`excel_on_amd`, `dna_calc_on_intel`). They were found by judging all recorded answers on an Intel machine.
- 336 `ordinary` ones, 16 for each function, with numbers people type.

## Running it

You need a Windows PC with an Intel processor, not in S mode, and desktop Excel of Microsoft 365. Nothing is installed or changed. The
script starts an Excel of its own and works in a new workbook, which it closes without saving.

1. Copy this folder to the PC, for example to `C:\intel-batch`.
2. Start Excel once by hand and close it, so that no welcome or sign-in window is in the way. Save and close any open workbooks.
3. Open PowerShell from the Start menu and run:

   ```
   powershell -ExecutionPolicy Bypass -File C:\intel-batch\ask.ps1
   ```

4. After a minute or two it prints three lines: the processor, how many of the 222 answers are as Excel's on AMD and
   how many as DNA Calc's on Intel, and where the answers are.
5. Send back the file `answers-....tsv` that it names. It holds the questions, the answers, the processor's name,
   Excel's version and the region. No names of people or folders are in it.

If it stops with an error, close Excel, start Excel once by hand, and run it again. Nothing is lost.

It was tried on an AMD PC on 24 December 2026, with Excel 16.0.20625 (`answers-amd.tsv`): all 222 answers were as Excel's on AMD
before. All 336 ordinary answers were the same as DNA Calc's on Intel, so with numbers people type the processors rarely differ.
If the Intel PC has a newer Excel, run it on an AMD PC with that version too, so that only the processor differs.

On a Mac, or where no script may run, ask with a workbook instead: `cargo xtask cells book`, see
[the ARM batch](../arm-batch/README.md).

## What the result means

- Nearly all 222 as DNA Calc on Intel: Excel follows the processor, as DNA Calc does. Nothing is to be done.
- Nearly all 222 as Excel on AMD: Excel doesn't use those instructions on Intel, and DNA Calc should always work as on AMD.
- Something else: the answers of that function on Intel are the start of its own study.

The ordinary questions show how often a person would meet it. Compare the answer file with `answers-amd.tsv` by `id`.
