namespace ShiftLine

-- One shift up followed by entering the first formula at the bottom.
-- Number records from zero. The charts stay in their previous cells.
def next (n i : Nat) := if i + 1 < n then i + 1 else 0
def endpoint (i : Nat) := if i % 2 = 0 then 11 else 47

-- Every pair disagrees on an even-length list, including the last.
-- With an odd length only the last pair agrees.
theorem different (n i : Nat) (inside : i < n) :
    endpoint (next n i) ≠ endpoint i ↔ i + 1 < n ∨ n % 2 = 0 := by
  unfold next endpoint
  split <;> split <;> split <;> omega

def total (f : Nat → Nat) : Nat → Nat
  | 0 => 0
  | n + 1 => total f n + f n

-- The totals agree for any readings. Test individual pairs instead.
theorem totals (f : Nat → Nat) (n : Nat) :
    total (fun i => f (next n i)) n = total f n := by
  have partialSum (k : Nat) (h : k < n) :
      total (fun i => f (next n i)) k + f 0 = total f (k+1) := by
    induction k with
    | zero => simp [total]
    | succ k ih =>
      have p := ih (by omega)
      rw [total, show next n k = k+1 from if_pos h, total.eq_2 f (k+1)]
      omega
  cases n with
  | zero => rfl
  | succ k =>
    rw [total, show next (k+1) k = 0 from if_neg (by omega)]
    exact partialSum k (by omega)

end ShiftLine
