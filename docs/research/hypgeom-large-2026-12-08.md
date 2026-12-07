# HYPGEOM.DIST at large populations: answer 10 E11 and the bounded cumulative route (dc-6332.13)

Lane pt9a, 2026-12-08. Excel 16.0.20625.20174 through Touchstone against the engine at bb7015377
(calc_func::invoke probe). Script and every answer (engine equal on each) in `hypgeom-large-2026-12-08/`.

- E11 identities, N = 2^6..2^30 (even powers), K = 3N/8: HYPGEOM.DIST(1,1,K,N,FALSE) = 3/8, (0,1,K,N,FALSE)
  and (0,1,K,N,TRUE) = 5/8; short supports n = 2, 8, 31 (density and cumulative); odd N = 2^m + 1: 131 calls,
  all equal.
- The cumulative route above 131,072 terms (5fce4e33, dc-6332.17, a mass-ratio recurrence from x away from
  the mode), which had no Excel evidence: N = 2^18, 10^6, 2^22, 10^7 with n = K = N/2 at x = mode + {0,
  +-4, +-40, +-400, +-4000}, and n = N/10, K = N/3 at x = mode + {0, +-200, +-2000}: 56 calls, all equal.
- N = 2^26 and 2^30: Excel ran past the service deadline twice and Touchstone quarantined the request
  ("Excel is slow on it, not wrong"); Excel's time grows with N (0.3 s for 14 calls at 10^6, 2.6 s for 28
  at 2^22 and 10^7), so these sizes cannot be read through Touchstone. The engine answers them in
  milliseconds.
