/- Paste the same linked cell over every adjacent pair, exactly once.
   A record starting at j covers sites j and j+1, numbered from zero.
   Any overlap removes a whole record. Which sites still have links? -/
namespace LinkCopies

def put (old : Nat → Prop) (j i : Nat) : Prop :=
  i = j ∨ (old i ∧ (i + 1 < j ∨ j + 1 < i))

def linked (records : Nat → Prop) (site : Nat) : Prop :=
  ∃ i, records i ∧ i ≤ site ∧ site ≤ i + 1

-- Paste at starts 0, 1, ..., k. Only the final pair survives.
def sweep : Nat → Nat → Prop
  | 0 => put (fun _ => False) 0
  | k + 1 => put (sweep k) (k + 1)

theorem lastOnly (k i : Nat) : sweep k i ↔ i = k := by
  induction k with
  | zero => simp [sweep, put]
  | succ k ih => rw [sweep, put, ih]; omega

theorem tail (k site : Nat) : linked (sweep k) site ↔ k ≤ site ∧ site ≤ k + 1 := by
  simp [linked, lastOnly]

-- For 2k+2 sites, instead do the odd starts first and the even starts
-- last. Whatever the first passes left, every even pair survives.
def finish (old : Nat → Prop) : Nat → Nat → Prop
  | 0 => put old 0
  | k + 1 => put (finish old k) (2 * (k + 1))

theorem evenPairs (old : Nat → Prop) (k j : Nat) (h : j ≤ k) : finish old k (2 * j) := by
  induction k with
  | zero => have : j = 0 := by omega
            simp [finish, put, this]
  | succ k ih =>
    rw [finish, put]
    by_cases last : j = k + 1
    · exact Or.inl (by omega)
    · exact Or.inr ⟨ih (by omega), Or.inl (by omega)⟩

theorem allSites (old : Nat → Prop) (k site : Nat) (h : site ≤ 2 * k + 1) :
    linked (finish old k) site := by
  exact ⟨2 * (site / 2), evenPairs old k (site / 2) (by omega), by omega, by omega⟩

end LinkCopies
