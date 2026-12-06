# dnacalc-gen/1: what the plan's text left open, and what the model `gen2.py` chose

Lane fsf2 (fork for item 7), 2026-12-06. The updated model is a Python conformance fixture. Its outputs `golden.json` and
`golden-mix.json` freeze the choices below; a different choice in milestone 1 means regenerating them from an
edited model, in the same commit. "Plan" is `docs/research/smart-fuzzer-plan.md` at round 1.

## A. Places where the plan's text is wrong or cannot be implemented as written

1. **Comments and `#`.** Plan 3.4: "canonical recipe text (comments and spacing removed)". No comment syntax is
   given, and `#` begins error literals (`list ... #NUM!`). Chosen: a comment is a whole line whose first non-blank
   character is `#`; there are no trailing comments.
2. **`ulps 0.9 -64..64` and `around x0 -2..2` are ambiguous** once bounds and centres may be expressions: `x0 -2`
   reads as a subtraction. Chosen: the centre is a literal, one axis name, or a parenthesised expression
   (`around (z * 2 + 1) -1..1`); the range bounds are signed integer literals. `ulps` and `around` are one kind with
   two spellings; milestone 1 could keep one.
3. **`clamp` is used in 3.1 and missing from the function list of 3.2.** Added: `clamp(x, lo, hi) = min(max(x, lo), hi)`.
4. **`min` and `max` need a definition by comparison.** Rust's `f64::min/max` do not fix the sign of a zero result
   and treat NaN specially. Chosen: `max(a, b)` is `b` if `b > a`, else `a`; `min(a, b)` is `b` if `b < a`, else `a`.
5. **`floor`, `trunc`, unary minus and `*` produce -0** for ordinary inputs (`trunc(-0.3)`, `-x` at `x = 0`), and
   plan 3.4 refuses -0. So a recipe can parse, be reviewed, and fail at one index far into a batch. Chosen: the
   refusal stands (it applies to call arguments only; intermediate values are not checked; NaN and infinities are
   refused too), and a recipe is admitted only after every index has been expanded once (`batch expand --check`;
   the run does this anyway). Both zero signs remain distinct in the keys used to compute product lengths.
   For portable intermediate identities, NaN from arithmetic (+, −, ×, /, sqrt, powi and random-range arithmetic)
   has bits 7ff8000000000000. Literal NaN payloads, selected operands and non-finite floor/trunc inputs retain their bits.
6. **`mantissa` has no definition** (3.2 lists the word only). Chosen: a double in [1, 2) with 52 random mantissa
   bits, `from_bits(0x3FF0000000000000 | (u >> 12))`.
7. **Log-uniform.** Select the binade with mulhi on the ordinary stream. For the low 52 mantissa bits use a second stream at the same index, with LF and the literal word `mantissa` appended to the key bytes. The range is half-open, −1022 ≤ A < B ≤ 1024.
8. **The key's byte encoding is not given** ("SHA-256("dnacalc-gen/1", batch name, axis name, seed)"). Chosen, as
   round 1's scripts did: UTF-8 of `dnacalc-gen/1`, LF, batch name, LF, axis name, LF, the seed in decimal; the first
   8 digest bytes read big-endian.
9. **Stratification.** A sample permits one strat axis. Two would align their strata by index. Reject a sample anywhere in a space whose claim contains the word “exhaustive”.
10. **The identity rule does not say what is hashed.** "The batch id is ... the SHA-256 of the canonical recipe
    text" does not say whether that is the file or the batch, or whether claim and call lines count. With the plan's
    wording, fixing a typo in a claim or adding `call BINOMDIST(...)` to a batch changes the id and orphans the
    BINOM.DIST manifest. Chosen, three ids, all 64 hex digits of a SHA-256:
    - `batch_id`: over `gen 1`, `batch <name>`, the axis lines in file order and the space line. It names what
      is enumerated.
    - `run_id`: over the same text plus one call line. It names one (batch, function) run and is what a manifest
      should carry.
    - `text_id`: the plan's wording (everything, claim and all calls included), written to the golden file for
      comparison only.
    A line's canonical form is its tokens joined by one space (so `floor(n/4)` and `floor( n / 4 )` are one text);
    number literals keep their spelling (`0.50` is not `0.5`, which matters for `dec`); lines end in LF; the claim
    has its runs of blanks collapsed. The golden file carries each batch's canonical text.
11. **Literal-form arguments have no syntax.** Plan 4.3 says "Literal forms (`S`, `B` tokens) are separate
    invocations in a recipe", and Touchstone has kinds `S` and `B`, but nothing in 3.1 to 3.3 can ask for one. In
    the model every argument is a cell value (Touchstone kinds `n`, `s`, `b`, `e`, `z`). An omitted argument
    (`F(a,,b)`) cannot be written either; a shorter call needs its own batch (BINOM.DIST.RANGE with three arguments).
12. **One Touchstone group has one argument shape** (`k` is per group). An axis that mixes kinds in one argument
    position (`list 0 TRUE "a" #NUM! blank`) makes a chunk of several shapes, so "one chunk per request as one
    group" (plan 4.2) becomes one request of several groups with position lists. The digest is unaffected.
13. **`pow10 ... x 1 2 5` uses `x` as a keyword**, and appendix A names an axis `x`. It parses, because the bounds
    are literals, but `times` would be a safer spelling.

## B. Places where the plan is silent and the model had to choose

14. Line order: `gen 1` first, once per file; then batches. Inside a batch, claim and call lines may stand anywhere;
    an axis must be defined before it is read; all axes come before the one space line. One claim, one space, at
    least one call, no function called twice in a batch.
15. Names: batch `[a-z0-9][a-z0-9._/-]*`; axis `[A-Za-z_][A-Za-z0-9_]*`, not a keyword, kind or function name.
16. Call arguments are axis names or typed literals (`PMT(r, n, pv, 0, t)`), not expressions.
17. `ints A..B [step S]`: A and B are integer-valued expressions over earlier axes (`ints s..n`); an empty range is
    allowed in a product (it contributes no rows) and refused in a sample.
18. `dec A..B step S`: plain decimals, no exponent. With d the largest count of decimals among the three, the
    values are `(a + t*s) / 10^d` over scaled integers, one correctly rounded division. Refused when d > 22 or a
    scaled bound reaches 2^53, so that a single binary64 division is exact to the last bit. The last value is the
    largest one not above B.
19. `dyadic A..B / 2^m`: every multiple of 2^-m from A to B, A and B integer literals. `m` may be an axis name
    (`dyadic 0..1 / 2^n`): the plan's `exact-steps` batch needs it and 3.2 shows a literal only.
20. `pow2 A..B`: bounds are literals in -1022..1023. `pow10 A..B x m...`: the double nearest the decimal number
    `m * 10^e`, exactly what parsing the text `<m>e<e>` gives; exponent varies slowest, multipliers in the order written.
21. `list`: besides the token kinds of 3.2 the model accepts `2^k`, `10^k` (the decimal), a leading minus and
    exponent notation (`1e-6`); text uses `""` for a quote and `\\`, `\n`, `\r`, `\t`, `\uXXXX` escapes. `p-edges` needs `2^-1022` and hex.
22. `uniform A..B` is `A + (B - A) * ((u >> 11) * 2^-53)` in binary64 in that order, no fused multiply-add;
    `randint A..B` is `A + mulhi(u, B - A + 1)`; `strat A..B in K` is `A + (B - A) * ((i mod K + jitter) / K)` with
    the same 53-bit jitter and `i` the index inside the sample.
23. `distinct(...)`: values in the order written, a value kept at its first occurrence (compared by bits). Round 1's
    model sorted; for every recipe in the plan the two orders give the same rows except PMT's `distinct(r0, r0 / 12)`.
24. `cat(...)`: parts are unnamed enumerable axis definitions separated by commas.
25. Derived values: `pow2(i)` for i in -1022..1023, `pow10(i)` for i in 0..22, `powi(x, i)` for i >= 0 with the
    multiplication order of `rng.rs::pow_u64`; `nextup` and `nextdown` step in the Value2 coordinate
    (`nextdown(0)` is -2^-1022); refuse a non-Value2-exact centre; division by zero gives an infinity or NaN, which is refused if it reaches a call.
    A derived axis with no dependency is a constant (`p = 0.5`) and is not named in the space.
26. Spaces: `&` binds tighter than `*`, `*` tighter than `+`; no parentheses. A product factor is an enumerable
    axis or a zip. A dependent factor (`k = ints 0..n`, `p = around c -64..64`, `r = distinct(r0, r0 / 12)`) must
    come after the factors it reads. A sample is a whole term: `cum * sample N of (...)`, which would pair every
    sampled row with both modes, is not defined and is refused.
27. `sample N of (a, b, ...) seed S`: axes are evaluated in the order listed; a random axis takes its value from
    `mix(key(batch, axis, S), i)`; an enumerable axis takes position `mulhi(u, length)` among its values under the
    axes already drawn (so `k = ints 0..n` after a random `n` is uniform on 0..n); derived axes are computed when
    first read and are not listed. An axis may read only axes listed before it. `i` is the index inside the sample,
    also when the sample is a term of a concatenation.
28. Every term of a concatenation must bind every non-derived axis a call reads; an axis that is defined and
    never used is refused.
29. Prefix-sum tables are needed only for a factor whose value changes how many invocations follow (a length
    dependency). A value dependency (`alpha = around a0 -1..1`) needs none: `exact-steps` has 16 table entries, not
    131,086, and the largest count among the plan's recipes is 900 (BINOM.DIST.RANGE).
30. Token forms in the golden files: a number is the 16 lower-case hex digits of its bits; `TRUE`, `FALSE`; text as `t:` followed by four hex digits for every UTF-16 code unit; an error as written; `blank`.
