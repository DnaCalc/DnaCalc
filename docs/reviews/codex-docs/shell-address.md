# Pasting the first sheet address into a Linux terminal stops with “event not found”

**Dead end for interactive use.** Linux x64, Bash 5.3.9 and Zsh 5.9. Released CLI and README.txt from linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `c9239e7d044048ac07627ba47474ea29cbfec377`.

1. In an empty folder put the released CLI on PATH. Copy the Python guide's loan.xlsx to book.xlsx (Sheet1 holds Amount in A1 and 240 in B2). Also copy Loan.xlsx from `docs/guide/skinning/examples` under its own name.
2. In a terminal start a fresh interactive shell with `HISTFILE=/dev/null bash --noprofile --norc -i`. Paste the archive README's `dnacalc get    book.xlsx Sheet1!A1 B2`. This is also the read example in section 2 of `docs/guide/LINUX.md`.
3. Try the Linux troubleshooting instruction `dnacalc get book.xlsx Sheet1!A1 --json` and the skinning guide's `dnacalc skin bind Loan.xlsx Loan!B5 --out Loan-bound.xlsx`.
4. Repeat with single quotes around the whole address, including the sheet name. Check the readings and whether Loan-bound.xlsx was written. Exit. Repeat in a fresh folder with `HISTFILE=/dev/null zsh -f -i`. Also try the original read and bind commands in a shell script.

**Observed** — Bash reports `!A1: event not found` on both reads and `!B5: event not found` on bind. Zsh reports the same missing events. No workbook is created. With `'Sheet1!A1'` and `'Loan!B5'` both shells give Amount and 240 on the first read and create the bound workbook. The unquoted commands also work in scripts.

**Expected** — A reader trying the printed commands at a terminal should reach DNA Calc. The exclamation mark starts shell history expansion before DNA Calc runs. The Linux guide labels section 2 as script use, but the archive, troubleshooting table and skinning walkthrough leave interactive readers without this distinction. Explain when to single-quote an address containing the sheet name.

**Reproduction** — 2/2 fresh folders and shells for each of Bash and Zsh. The quoted and script controls passed each time.
