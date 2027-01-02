/- Point at each of n different fields in one row and add the results.
   Field zero is Count. The rest append different amounts of space.
   Model the short selector as reading zero for every field. -/
namespace PointColumn

def total (f : Nat → Nat) : Nat → Nat
  | 0 => 0
  | n + 1 => total f n + f n

theorem same (x n : Nat) : total (fun _ => x) n = n * x := by
  induction n with
  | zero => simp [total]
  | succ n ih => rw [total, ih, Nat.succ_mul]

def counts (base extra field i : Nat) := if i = field then base + extra else base

theorem intended (base extra field n : Nat) :
    total (counts base extra field) n = n * base + (if field < n then extra else 0) := by
  induction n with
  | zero => simp [total]
  | succ n ih =>
    rw [total, ih, Nat.succ_mul]
    unfold counts
    split <;> split <;> split <;> omega

theorem pointed (base extra field n : Nat) :
    total (fun _ => counts base extra field 0) n =
      n * base + (if field = 0 then n * extra else 0) := by
  rw [same]
  by_cases h : field = 0
  · simp [counts, h, Nat.mul_add]
  · simp [counts, h, Ne.symm h]

end PointColumn
