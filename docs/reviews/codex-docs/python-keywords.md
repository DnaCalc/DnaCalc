# Calls that match the Python package’s named parameters fail at runtime

**Dead end when using editor suggestions.** Python 3.14.4, Linux x64, `libraries-v0.3.1` at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guide at `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`.

1. In an empty directory install the wheel as in `docs/guide/libraries/python.md`. The “Which functions there are” section directs readers to the package’s type information.
2. Look up PMT and XLOOKUP in the installed dnacalc/functions.pyi. PMT lists rate, nper and pv. XLOOKUP lists if_not_found as an optional argument. Neither signature marks the arguments as positional only.
3. In a new interpreter run `from dnacalc.functions import PMT, XLOOKUP`. Try each of these calls separately.

```python
PMT(rate=0.0925/12, nper=240, pv=-250000)
XLOOKUP("tea", ["bread", "milk"], [18.5, 21.99], if_not_found=0)
```

4. Try again with the same values in the same order and remove the argument names.

**Observed** — Both named calls raise TypeError for an unexpected keyword argument, respectively `rate` and `if_not_found`. The runtime signature is `(*arguments)`. The positional calls return the expected payment (2289.67 to two places) and fallback (0).

**Expected** — A call allowed by the shipped Python signatures should work. If the names are only for reference, the type information and walkthrough should make clear that worksheet functions require positional arguments, including how to skip intervening optional ones.

**Reproduction** — 2/2 fresh processes for each keyword rejection.
