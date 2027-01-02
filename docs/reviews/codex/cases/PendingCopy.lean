/- Select only the first and last columns, then paste the pair repeatedly.
   Offsets start at zero. A hidden column may show the right number by chance. -/
namespace PendingCopy

def pair (a b i : Nat) := if i % 2 = 0 then a else b

-- Alternate until the last source column, whose count is b. The displayed
-- results cycle over the full span, while the formulas cycle over two cells.
def display (a b width i : Nat) :=
  let j := i % width
  if j + 1 = width then b else pair a b j

-- With an odd number of columns, everything up to the final pair can look
-- right. The final pair is reversed. Neither its sum nor the grand total
-- can reveal the exchange.
theorem lastPair (a b k : Nat) (positive : 0 < k) :
    (∀ i, i < 2*k → display a b (2*k+1) i = pair a b i) ∧
    (display a b (2*k+1) (2*k), display a b (2*k+1) (2*k+1)) = (b,a) ∧
    (pair a b (2*k), pair a b (2*k+1)) = (a,b) ∧ b+a = a+b := by
  constructor
  · intro i hi
    simp [display, Nat.mod_eq_of_lt (show i < 2*k+1 by omega), Nat.ne_of_lt hi]
  · simp [display, pair, Nat.mod_eq_of_lt (show 2*k < 2*k+1 by omega),
          show 2*k ≠ 0 by omega, Nat.add_comm b a]

-- Even spans of the same alternating pattern agree at every offset.
theorem evenControl (a b k i : Nat) : display a b (2*k) i = pair a b i := by
  have same : i % (2*k) % 2 = i % 2 := Nat.mod_mod_of_dvd i ⟨k, rfl⟩
  by_cases last : i % (2*k) + 1 = 2*k
  · have odd : i % 2 ≠ 0 := by omega
    simp only [display, last, if_true, pair, odd, if_false]
  · simp only [display, last, if_false, pair, same]

end PendingCopy
