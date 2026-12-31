# A price that stops a quote in C disappears when the order is copied

**High for billing.** Documentation gap in the C guide and shared library guide at `c5ae92db9d107392081215c8ee7e35312d30ba49`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. Follow the unpack, change directory and export commands in `docs/guide/libraries/c.md` in a fresh folder. Put [discount.c](cases/discount24/discount.c) in the unpacked directory. Run `cc discount.c $(pkg-config --cflags --libs dnacalc) -o discount && ./discount`.
2. The program puts 100 and 400 on either side of a variable price in A1:A3. B1 applies a 10% discount with `=SUM(A1:A3)*0.9`. In the last trial A2 uses the library guide’s unavailable price example, `=STOCKHISTORY("MSFT", 46000)`. Read the states of A2 and B1.
3. Pass the returned column unchanged to SUM with `dna_range` as in mortgage.c. Use the same three cells in `dna_formula_set` for a preview and `dna_set` for a fresh order. Check the preview’s problems and read the same total on the order.
4. Inspect [the order](cases/discount24/order.xlsx) with `dnacalc text order.xlsx` and `dnacalc diff order.xlsx` from linux-v0.3.0 at `f1f21a8a`.

**Observed** — Both A2 and B1 report DNA_UNSUPPORTED in the source. All calls succeed. Direct SUM gives 500, the preview reports zero problems and quotes **450**, and the order saves **450**. A2 has disappeared. The only saved formula passes diff. A real blank produces exactly those same totals. With either 200 or `=100*2` the source, preview and order all give 630. With `=1/0` all three retain error 2007.

**Expected** — The shared guide says a calculation that DNA Calc cannot perform is identified and never guessed. The C header says DNA_UNSUPPORTED has no value. A missing calculation should stop the order or remain identifiable. The guide mentions reading the state but leaves out what happens on reuse. The returned cell has kind DNA_EMPTY and state DNA_UNSUPPORTED. Before passing on a table, check every cell’s state, stop on DNA_UNSUPPORTED and use `dna_why` on the source. Checking the call status, worksheet errors and the new formula’s problems misses this loss.

**Reproduction** — 2/2 fresh extractions, compilations and processes, including all four controls. The two orders were byte-identical. This concerns C. The Python and JavaScript [price row test](price-row.md) stops the transfer.
