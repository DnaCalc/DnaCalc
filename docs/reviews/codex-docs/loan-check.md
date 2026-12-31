# A Python script checking for failures can reject the guide’s successful loan quote

**Confusion for scripts that decide whether to export a payment.** Python 3.14.4 and Node 25.8.1 on Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `2bba8acff03a48263a7ccfde45d34d29d8ed648e`.

1. In a new directory install the released wheel as in `docs/guide/libraries/python.md`. Run [failure16.py](cases/loan-check/failure16.py) with `python3 failure16.py`.
2. The script follows “A workbook” and “A function of your own”. It uses the example RATE_FOR with score 712 and reads the rate, payment and `engine.failure` immediately afterwards. Check the truth value, type and whether that object is an exception.
3. Repeat on the same engine with the score text `"pending"`, then correct the score to 630.
4. As a control install the released npm package as in `javascript.md` and run [failure16.mjs](cases/loan-check/failure16.mjs) using Node. It checks the same first payment and the named function's failure.

| Score | Payment | bool(engine.failure) | Type of engine.failure |
|---|---:|---|---|
| 712 | 2,289.67 | True | function |
| pending | #VALUE! | True | ValueError |
| 630 | 2,666.07 | True | ValueError |

**Observed** — The first check finds a callable even though the program has had no exception. JavaScript reports undefined for the same payment. After the genuine error, Python keeps that exception even when the next quote succeeds. Both numeric payments are correct.

**Expected** — The Python guide says the exception is kept in `engine.failure`. Before any failure, a reader should get a clear indication that no exception has occurred. The package supplies a function here as it would for an unknown worksheet function name. The installed decorator describes the last exception, so retaining it later may be intentional. The guide should tell readers to check the current payment for a cell error and use the last exception only for diagnosis. Testing `if engine.failure` alone rejects every payment in this example.

**Reproduction** — 2/2 fresh directories with independent installations and new processes in both languages.
