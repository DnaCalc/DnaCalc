-- In B1, SEQUENCE(n,1,x) gives x, x+1, ..., x+n-1.
-- F1 reads SUM(B1#) or, if blocked, the last cell we typed.
def readings : Nat → Nat → Nat
  | 0, _ => 0
  | n+1, x => readings n x + (x+n)

-- Type the old sum in the last cell. F1 cannot distinguish that entry
-- from its loss until we edit x. Then the difference is exactly n*d.
theorem hiddenLoss (n x d : Nat) :
    readings n (x+d) = readings n x + n*d := by
  induction n with
  | zero => simp [readings]
  | succ n ih =>
    rw [readings, readings, ih, Nat.succ_mul]
    omega

theorem revealsLoss (n x d : Nat) (hn : 1 < n) (hd : 0 < d) :
    readings n x < readings n (x+d) := by
  rw [hiddenLoss]
  exact Nat.lt_add_of_pos_right (Nat.mul_pos (by omega) hd)
