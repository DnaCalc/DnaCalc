-- An unchanged first row cannot distinguish the two column rules.
-- Append n rows with a gap d, and double the count in each row.
def total (first v n : Nat) := 2*first + n*(2*v)

theorem shortfall (first v n d : Nat) :
    total first (v+d) n = total first v n + 2*(n*d) := by
  unfold total
  rw [Nat.mul_add, Nat.mul_add, Nat.mul_left_comm n 2 d, Nat.add_assoc]

theorem firstDifference (first v n d : Nat) (extra : d>0) :
    total first (v+d) n = total first v n ↔ n=0 := by
  rw [shortfall]
  constructor
  · intro h
    by_cases h' : n=0
    · exact h'
    have pos := Nat.mul_pos (Nat.pos_of_ne_zero h') extra
    omega
  · intro h
    simp [h]
