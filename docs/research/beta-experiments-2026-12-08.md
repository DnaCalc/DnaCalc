# Answer 10 beta experiments: Excel against the frozen predictions (dc-6332.8)

Lane pt9a, 2026-12-08. Excel 16.0.20625.20174 (AMD Ryzen 7 4800H) through Touchstone; the engine at
bb7015377 through a calc-func example probe (calc_func::invoke, Fast mode), the call the witness judge
makes. Inputs: the amended first request of `docs/architecture/review-2026-11/pro/harvest/10-harvest.md`
section 3 (predictions committed 2026-11-10) plus the E5 Loader windows. Script
`beta-experiments-2026-12-08/beta.py`; every call and Excel's answer in `answers.json.gz` (the engine's
answer is the same on every row).

16,530 calls, 0 differences: FDIST 1,832, F.DIST 243, BETA.DIST 5,539, TDIST 1,548, TINV 602, BETAINV
662, FINV 423, T.DIST.2T 1,026, NEGBINOM.DIST 245, BINOM.DIST 4,410.

| Experiment | Frozen hypotheses | Excel | Survives |
|---|---|---|---|
| E1 main (243 pairs) | shared kernel, differing only in argument precision: FDIST(1,d1,d2) = BETA.DIST(d2/N, d2/2, d1/2) and F.DIST = BETA.DIST(d1/N, d1/2, d2/2) | equal on 120 and 123 of 243 | rejected: the F wrapper forms its own coordinates (as the Fable r1 lane read: r = the ratio >= 1, 1/(1+r), r/(1+r)) |
| E1 ladder | rational 2^-k vs beta unit graph EXP(LN 2^-k) (`3e10000000000004` at k = 30) | `3e10000000000004` at k = 30; rational on 8 of 39; FDIST(2^k-1,2,2) = BETA.DIST(2^-k,1,1) on 39/39 | unit graph EXP(LN p) |
| E2 window | a state depending only on RN(3f): one answer per collision group | 193 groups, none with two answers | not rejected |
| E2 d1 = 2 windows | unit-shape prefactor exposure | engine equal on 1,285 | engine model |
| E3 | BETA.DIST(0.5,1,s): `3fefffffffffffff` under RN(1-w), 1 under two-stage, at s = 53.5, 53.75 | 1 at 53.5 and 53.75 (and 54, 54.25); `3fefffffffffffff` at 53.25 | two-stage |
| E6 bridge (nu = 2^k-1) | pure normalisation: TDIST(1,nu,2) = FDIST(1,1,nu) = BETA.DIST(nu/(nu+1), nu/2, 1/2) | equal for k = 2..8; at nu = 1 FDIST `3fe0000000000001`, TDIST `3fdffffffffffffe`, BETA.DIST `3fe0000000000001` | holds except nu = 1, where TDIST takes its own route |
| E6 df = 2 window | the a = 1 arms switch at the rounded predicate | engine equal on 514 | engine model |
| E7 ladder 0.85..0.97, floor, 0.85 neighbourhood | where TINV's route changes; the scalar-z floor | engine equal on 2,994 (TINV, BETAINV, FINV, TDIST, T.DIST.2T) | engine model (TINV through the beta coordinate z, dc-6332.4) |
| E7 sharp | BETAINV(2^-30,1,1): identity `3e10000000000000`, EXP(LN p) `...004`, or a third value; FINV(1-2^-53,2,2): 2^-52 or 2^-53 + 1 ulp | `3e10000000000004`; `3ca0000000000003` | EXP(LN p) for BETAINV; neither FINV form (2^-53 + 3 ulp) |
| E8 identities (245) | NB = BETA != BINOM: BINOM-specific stage; NB = BINOM != BETA: public-beta stage | NB = BETA on 245, NB = BINOM on 244 (not at f = 2, s = 3, p = 1/2) | NEGBINOM and BETA.DIST share the public beta; BINOM has its own stage at one row |
| E8 BINOM windows | q-only vs split graph | engine equal on 2,056 | engine model |
| E10 identity (567) | density = RN((a+b-1) * BINOM mass) | holds on 225 of 567 | rejected (the Fable r1 read: the mass with one more running term -LN(a+b-1)) |
| E10 endpoints | finite values and error codes at x in {0, 1} and [-2, 6] | 0, 1 and #NUM! only; engine equal on 72 | engine model |
| E5 Loader windows | arm signatures at the deviance boundaries | engine equal on 5,654 | engine model |

Not asked: E4 (windows and series-bound certification), E5 TOMS boundary windows (need candidate
programs), E6 grid (after the C.4 replay, which landed), E9 (the S_k arrays are not defined in the
harvest), E10 width and affine (inputs to choose), E11 (large N). They stay with dc-6332.13.
