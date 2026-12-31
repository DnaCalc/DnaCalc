# The same dated report is stamped in the future by Python and in the past by JavaScript

**High for dated records and repeatable calculations.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides and sample at `487f6c21b10b0bd94f058cc0533047cc2b9bef87`. Linux CLI v0.3.0 (`f1f21a8a`) used to prepare and inspect the file.

1. Start in a new folder with the published Python wheel and Node package installed per `docs/guide/libraries/python.md` and `javascript.md`. Copy `apps/dna-calc-preview/tests/fixtures/macro-callbacks.xlsm` from the checkout as book.xlsm. The sample's Module1.Ring puts the date part of VBA Now in B4.
2. Run `dnacalc set book.xlsm C4 '=TODAY()' D4 '=IF(B4=C4,"Today",IF(B4>C4,"Future","Past"))' --out check.xlsm`.
3. Run [fixed-day.py](cases/dates/fixed-day.py) and [fixed-day.mjs](cases/dates/fixed-day.mjs) with Python 3 and Node. Each opens check.xlsm with Guarded macros, runs Ring through Application.Run and saves the result. Both use the guide's 09:30 on 24 December 2026 and repeat with 2027.
4. Inspect the stored rows with `dnacalc text python-2026.xlsm` and `dnacalc text js-2026.xlsm`.

| Fixed date | Both worksheets, C4 | Python VBA, B4 | JavaScript VBA, B4 |
|---|---:|---|---|
| 24 Dec 2026 | 46380 | 46385, Future | 46082, Past |
| 24 Dec 2027 | 46745 | 46385, Past | 46082, Past |

**Observed** — The worksheet and the direct TODAY call agree. Python VBA wrote the real local date of the test, 29 December 2026. Node VBA wrote 1 March 2026 both times. The conflicting decisions survive saving. The sample uses an ordinary workbook macro, with no add-in or timer started.

**Expected** — The shared library README promises the same answers for the same workbook and describes a fixed date for repeatable runs. Readers need to know the setting controls worksheet time but does not synchronize VBA Now across languages. For a repeatable date stamp use the same explicit date as input to both calculations.

**Reproduction** — 2/2 fresh working folders per language, each with a fresh engine for each year. Without a fixed date Python matched the local day and Node still wrote 46082 in both controls. A further replay after local midnight changed Python’s B4 to 46386 while Node kept 46082.
