-- The three counts along the bottom are positive or absent. Moving
-- an entry from left to right when both sequences reach the bottom
-- can preserve the sum and the count while both sources have changed.
theorem exchange (a b v : Nat) :
    v + (b+2) = (a+2) + v ↔ a = b := by omega

theorem separate (a d v : Nat) (h : 0 < d) :
    (a+2) + v < v + (a+d+2) := by omega
