# The C loan example prints a payment of 0.00 for a missing term or a score stored as text

**High for anyone using the example to print quotes.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guide at `8329dced3bab40bb999957d547e3484aab89471e`. The original sample inputs work. The problem appears when a reader supplies different data.

1. Start in an empty folder with the Linux C package. Follow the opening commands of `docs/guide/libraries/c.md`, including the two exported paths. Run `cc examples/loan.c $(pkg-config --cflags --libs dnacalc) -o loan && ./loan`. The two monthly amounts are 2289.67 and 2666.07.
2. Save the guide’s first C block under “A function” as first.c and run `cc first.c $(pkg-config --cflags --libs dnacalc_functions) -o first && ./first`. It prints 2289.67. Repeat in a fresh copy with only the months argument changed from `dna_number(240)` to `dna_empty()`.
3. Run `cc amounts.c $(pkg-config --cflags --libs dnacalc_functions) -o amounts && ./amounts` with [amounts.c](cases/pay34/amounts.c). It compares the guide’s printed amount with the value kind and error number for five terms.
4. In a fresh unpacking repeat step 1 with the same empty term in a working copy of loan.c. In another, keep 240 months but supply the second score as `dna_text(u"640")` instead of `dna_number(640)`. Use the original compilation command for each copy. Read B4 and B5 with `dnacalc text loan.xlsx` from linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`.

| Data in loan.c | Printed payment at 712 | Printed payment at 640 | Saved final payment and interest |
|---|---:|---:|---|
| Original | 2,289.67 | 2,666.07 | 2,666.07 and 389,857.78 |
| [Months blank](cases/pay34/no-term.xlsx) | **0.00** | **0.00** | Both #NUM! |
| [Second score supplied as text](cases/pay34/text-score.xlsx) | 2,289.67 | **0.00** | Both #VALUE! |

**Observed** — Every program exits 0. The short PMT example also prints 0.00 with an empty term. The call returns DNA_OK with DNA_ERROR 2036 for zero or empty months and 2015 for the text “pending”. With 240 as text or a number it returns a number. The longer example even prints the final interest calculation as 0.00 on both failed quotes.

**Expected** — The shared guide says a worksheet error is a value. DNA_OK confirms the call completed. The C header says an error uses the integer member of the union. Both examples read the number member regardless of the value kind. Explain before the first calculation that a quote needs DNA_NUMBER and that an error must be reported separately, as the download’s mortgage.c does. The library returned the errors correctly. The apparent zero is specific to reading that field on this build.

**Reproduction** — 2/2 fresh unpackings with independent builds and processes for all six cases per folder. Compared saved worksheet results without recalculating, since reopening outside the example lacks its RATE_FOR function.
