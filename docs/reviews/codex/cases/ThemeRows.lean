-- If the filter hides a zero and twice the source, every later total agrees.
-- Weigh the last row twice instead of once and the disagreement is visible.
theorem hiddenPair (x : Nat) (h : 0 < x) :
    0 + 2*x = x + x ∧ 0 ≠ x ∧ 2*x ≠ x ∧ 0 + 2*(2*x) = x + 2*x + x := by omega

theorem manyPairs (pairs x : Nat) :
    pairs*(0 + 2*x) = pairs*(x + x) ∧
    pairs*(0 + 2*(2*x)) = pairs*(x + 2*x) + pairs*x := by
  rw [← Nat.mul_add, show 0+2*x=x+x by omega, show 0+2*(2*x)=x+2*x+x by omega]
  exact ⟨rfl, rfl⟩
