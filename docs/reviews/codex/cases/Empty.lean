-- A previous one-row sum, the emptied table and the new reading must be distinguishable.
-- Check sum + 101 * count + offset. Both offsets are below 20.
theorem separate (x y : Nat) (hx : x < 20) (hy : y < 20) :
    x < 11 + 101 + y ∧ 11 + 101 + x < 47 + 101 + y := by omega
theorem oldRows (k : Nat) (hx : 2 ≤ k) (sum x y : Nat) (hy : y < 20) :
    47 + 101 + y < sum + 101*k + x := by omega
