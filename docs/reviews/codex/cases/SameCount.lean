-- Each formula adds a positive tag to an otherwise identical count.
-- A sum misses an exchange; a weighted sum sees it. Even if a change
-- in the third text offsets part of the decrease, the audit still falls.
theorem sameCount (v tag t δ : Nat) (small : 3 * δ < tag) :
    v + (v + tag) = (v + tag) + v ∧
    (v + tag) + 2*v + 3*(t+δ) < v + 2*(v+tag) + 3*t := by omega
