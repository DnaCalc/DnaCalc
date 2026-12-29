# A rising total gets a negative slope at zero

**Open · 2026-12-29 · DNA Calc**

The worksheet total rises by 20 per unit. The new gradient service tells a program that it **falls by 3**. Both directions report a slope from rules with no warning. A search following that answer would start the wrong way. The worksheet amounts themselves are right.

## Three cells suffice

1. Enter `0` in A1, `=IF(A1<>0,20,-3)` in B1 and `=A1*B1` in C1.
2. Ask for the slope of C1 as A1 changes at zero. Use `FastCalc::point` with a numeric input and one result, then `forward(&[1.])` and `backward(&[1.])`.
3. Enter smaller and larger quantities in A1 and read the calculated C1. Run the [comparison](cases/entry.rs) from DnaCalc with Bash, jq and the project toolchain:

```sh
bash docs/reviews/codex/cases/entry.sh rate_at_zero
```

| A1 | −0.125 | −0.0009765625 | 0 | 0.0009765625 | 0.125 |
|---|---:|---:|---:|---:|---:|
| C1 | −2.5 | −0.01953125 | 0 | 0.01953125 | 2.5 |

**Expected:** 20, or `Doubtful` naming B1 because the rate jumps there. The [gradient contract](../../design/fast-calc/SPEC.md#63-what-the-answer-says) reserves an unqualified rule slope for a reliable value. For every nonzero quantity the rate is 20. At zero the rate makes no difference to the total. Both sides therefore give exactly 20, including at the two binary step sizes above.

**Actual:** `By { slope: -3.0, from: Rules, warning: None }` both ways. The shorter `=IF(A1,20,-3)` gives the same wrong answer. A fixed 20 in B1 keeps all fifteen readings across the three runs bit-for-bit identical and gives the correct slope.

Reproduced on clean isolated master `c10a5086e8bcc67b368df77d92dec08cc329103e`, Linux, default host settings, blank workbook. No random input, Excel comparison or optimizer required. I found no earlier report in the tracker or reviews.

## Where the warning goes

The [comparison rule](../../../crates/calc-fml/src/eval/slopes.rs#L284-L289) marks a tie with different slopes as doubtful. But the [product rule](../../../crates/calc-fml/src/eval/slopes.rs#L79-L87) gives B1 a local multiplier of zero at this point. The [tape writer](../../../crates/calc-engine/src/data_table/gradients.rs#L427-L431) drops an unmarked zero link, so the doubt at B1 cannot reach C1. Only the link from A1, weighted by −3, remains.

The [SUMPRODUCT path](../../../crates/calc-engine/src/data_table/gradients.rs#L302-L313) also fails on clean master `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`. Enter 3 and 7 in A2 and B2, then change C1 to `=SUMPRODUCT(A1:A2,B1:B2)`. The five totals above each increase by exactly 21. Both conditional prices still give −3 with no warning in either direction. The fixed price gives 20.
