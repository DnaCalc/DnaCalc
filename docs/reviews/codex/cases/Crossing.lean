-- First and last named lookups trade places, then the first occurs twice more.
-- Reversing the order preserves the three distinct lookups' sum but exposes
-- a stale fallback in the two repeated results when the site has changed.
theorem tails (v fallback : Nat) :
   (v + fallback + fallback = fallback + fallback + v) ∧
   (v + fallback + fallback + v + v = fallback + fallback + v + fallback + fallback ↔ v = fallback) := by
  omega

theorem exchange (v step : Nat) (a b : Bool) (positive : step > 0) :
    ((if a then v+step else v) = (if b then v+step else v) ↔ a = b) := by
  cases a <;> cases b <;> simp <;> omega
