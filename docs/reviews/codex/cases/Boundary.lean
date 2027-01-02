-- Swapping adjacent counts does not change their sum. With weights
-- 1, 2, 3 and 4 the same swap changes the score by one.
theorem distinguish (x : Nat) :
    x + (x+1) = (x+1) + x ∧
    x + 2*(x+1) + 3*(x+2) + 4*(x+3) = 10*x + 20 ∧
    (x+1) + 2*x + 3*(x+2) + 4*(x+3) = 10*x + 19 := by omega

theorem fixed (x delta : Nat) :
    (x+delta) + (x+delta+1) + (x+delta+2) + (x+delta+3) = 4*x + 6 + 4*delta := by omega
