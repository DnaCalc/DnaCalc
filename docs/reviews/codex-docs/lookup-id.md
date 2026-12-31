# Two different Python IDs become one, and XLOOKUP returns the first row’s amount

**High — an import can silently assign the wrong amount.** Documentation gap in the library guide at `8404e287515833b4d410d62b2ec9939b819c10b4`, tested on Linux x64 with libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. Install the Python wheel in a fresh environment as in `docs/guide/libraries/python.md`. Copy [lookup-id.py](cases/lookup-id.py) into an empty folder. Run `python3 lookup-id.py`.
2. Compare the Python dictionary and the guide’s XLOOKUP function for IDs 9007199254740992 and 9007199254740993 with amounts 125 and 375. Both look up the second ID.
3. The script also writes the IDs to A1:A2 and amounts to B1:B2. Check `=A1=A2` and `=XLOOKUP(A2,A1:A2,B1:B2)` before saving and after reopening number.xlsx. Compare with text.xlsx, where only the IDs were converted to strings.
4. To compare another binding, install the Node release package as in `javascript.md` and run `node lookup-id.mjs` using [the same IDs as BigInt](cases/lookup-id.mjs).

**Observed** — Python's dictionary gives 375. The worksheet function and the workbook both give **125**. Both cells hold 9007199254740992 and compare equal, including after reopening. The CLI also reads 125 from the saved result. The JavaScript function refuses the integer input with “9007199254740993 has more digits than a cell holds”. Both languages return 375 with text IDs.

**Expected** — The shared guide says setting a cell stores its value as it is. Readers need a qualification for Python integers. Conversion to a double can lose a digit before the lookup starts. The guide should tell readers to pass long identifiers as strings, both in lookup arguments and when writing cells. This is a limit of the input conversion. XLOOKUP correctly picks the first match once the two keys have become equal.

**Reproduction** — 2/2 independent fresh folders with new Python processes, engines and saved files. Node refused the large integer and accepted the text in 2/2 separate processes.
