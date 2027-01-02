/- A paste should replace n lines by lines reading their own rows. The
   old lines each read the next row, with the last reading the first.
   If the whole line edit is dropped, which rows show a changed trend? -/
namespace SkipLine

def next (n i : Nat) := if i + 1 = n then 0 else i + 1

def prior (n j : Nat) := if j = 0 then n - 1 else j - 1

def lastPoint (j i : Nat) := if i = j then 11 else 47

-- Row numbers start at zero. Only row j changes its final count.
-- The fall moves to a different row. Every other line still looks right.
theorem misplaced (n j i : Nat) (many : 1 < n) (hj : j < n) (hi : i < n) :
    prior n j < n ∧ prior n j ≠ j ∧
    (lastPoint j (next n i) = 11 ↔ i = prior n j) ∧
    (lastPoint j (next n i) ≠ lastPoint j i ↔ i = j ∨ i = prior n j) := by
  unfold prior next lastPoint
  grind

-- Even if all the rows differ, rotating the endpoints preserves the sum.
theorem sameTotal (first : Nat) (rest : List Nat) :
    (rest ++ [first]).sum = (first :: rest).sum := by
  simp [List.sum_append, Nat.add_comm]

end SkipLine
