-- Copy to Lake and Grove in either order. Each source contains two
-- references to the same count. Only the left one is a fixed array.
abbrev Counts := Nat × Nat

def write (array shown : Bool) (count : Nat) (old : Counts) : Counts :=
  (if array || shown then count else old.1, if shown then count else old.2)

theorem separateRows (lake : Bool) (a b : Nat) (old : Counts) :
    write false (!lake) b (write false lake a old) =
    write false lake a (write false (!lake) b old) := by
  cases lake <;> rfl

-- With hidden array edits retained, the entire left column follows the
-- last source. The right column always follows the site's own count.
theorem lastSource (lake : Bool) (a b : Nat) (old : Counts) :
    write true (!lake) b (write true lake a old) = (b, if lake then a else b) ∧
    write true lake a (write true (!lake) b old) = (a, if lake then a else b) := by
  cases lake <;> exact ⟨rfl, rfl⟩

-- For n pairs, editing only Lake from x to x+d makes the excess in one
-- order equal the shortfall in the other. Averaging those sums hides both.
theorem oppositeErrors (n x d : Nat) :
    let intended := n * ((x+d) + x)
    let low := n * (x + x)
    let high := n * ((x+d) + (x+d))
    low + n*d = intended ∧ intended + n*d = high ∧ low + high = intended + intended := by
  dsimp
  simp only [Nat.mul_add]
  omega
