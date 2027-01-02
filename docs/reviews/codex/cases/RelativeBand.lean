-- Repeat a pair of low and high counts between two unchanged sites.
-- A flat report passes the endpoint and grand-total checks for any number
-- of pairs, even when every interior count is wrong. A weighted check
-- (one times the low reading, two times the high one) distinguishes them.
theorem missedPairs (base step pairs : Nat) (low : step ≤ base)
    (different : 0 < step) (inside : 0 < pairs) :
    base - step ≠ base ∧ base + step ≠ base ∧
    base + pairs * ((base - step) + (base + step)) + base =
    base + pairs * (base + base) + base ∧
    pairs * (base + 2*base) < pairs * ((base - step) + 2*(base + step)) := by
  have same : (base - step) + (base + step) = base + base := by omega
  exact ⟨by omega, by omega, by rw [same], Nat.mul_lt_mul_of_pos_left (by omega) inside⟩
