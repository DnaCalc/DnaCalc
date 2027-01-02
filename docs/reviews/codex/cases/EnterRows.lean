/- Pick a middle count m and any number of pairs equally far from m.
   B is the (unchanged) total of the second column. Reusing the middle
   reference on every row leaves the original total looking correct. -/
def intended (m : Nat) (gaps : List Nat) : Nat :=
  match gaps with
  | [] => m
  | d :: rest => (m - d) + (m + d) + intended m rest

theorem balanced (m : Nat) (gaps : List Nat) (small : ∀ d ∈ gaps, d ≤ m) :
    intended m gaps = (2 * gaps.length + 1) * m := by
  induction gaps with
  | nil => simp [intended]
  | cons d rest ih =>
    have h := small d (by simp)
    have t := ih (by intro e he; exact small e (by simp [he]))
    simp only [intended, t, List.length_cons, Nat.mul_add, Nat.add_mul, Nat.one_mul, Nat.mul_one]
    omega

theorem afterEdit (m b delta : Nat) (gaps : List Nat) (small : ∀ d ∈ gaps, d ≤ m) :
    (2 * gaps.length + 1) * (m + delta) + b =
      intended m gaps + b + delta + 2 * gaps.length * delta := by
  rw [balanced m gaps small, Nat.mul_add, Nat.add_mul (2 * gaps.length) 1 delta, Nat.one_mul]
  omega

-- Start with a correct fill that reads k rows above. Fill again, now
-- reading the same row. If the old reference matches the active row,
-- the model keeps it. Only one destination can be wrong, even on a
-- long selection. A third fill with the same draft cannot fix it.
def refill (active row previous : Nat) := if previous = active then previous else row

theorem oneCollision (active row k : Nat) (positive : 0 < k) (valid : k < row) :
    refill active row (row - k) ≠ row ↔ row = active + k := by
  unfold refill
  split <;> omega

theorem unchanged (active row previous : Nat) :
    refill active row (refill active row previous) = refill active row previous := by
  unfold refill
  split <;> simp_all
