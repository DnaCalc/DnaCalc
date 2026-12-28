# A trial: DNA Calc calculating like Excel for Mac

This is a measurement, not a setting. DNA Calc on a Mac calculates like Excel for Windows and has no option to do otherwise.
The question here is what such an option would give.

`apply.py COPY` changes the calc-func of a copy of this repository: every step is rounded once, to 64 bits, and the system's
mathematics library (`exp`, `log`, `sin`, `cos`, `tan`, `atan`) answers where Excel for Windows uses the instructions of Intel's
and AMD's processors. `single.rs` holds that arithmetic. `ask.py` then asks the changed copy the questions Excel for Mac answered
(`../../mac-batch/excel-for-mac.tsv`) and counts how many answers have the same bits.

The workflow `mac-numerics`, part `excel-for-mac`, does this on GitHub's Macs, and on Linux for comparison. What it found is in
[APPLE-LIBRARY.md](../APPLE-LIBRARY.md).
