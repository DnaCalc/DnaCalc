-- Column C has one vertical spill. The total starts below its anchor.
-- If a write blocks the spill, the only remaining count is the new one.
namespace SplitGuard

-- Split anywhere in the column. For either order and any lengths of
-- the two sides, keeping both the target and the sum requires every
-- other count to be zero. Even then, adding an observation exposes it.
theorem hidden (above below : List Nat) (target incoming added : Nat) (pos : 0 < added) :
    let original := above ++ target :: below
    (incoming = target ∧ [incoming].sum = original.sum ↔
      incoming = target ∧ above.sum = 0 ∧ below.sum = 0) ∧
    ([incoming].sum = original.sum → [incoming].sum < (original ++ [added]).sum) := by
  simp only [List.sum_cons, List.sum_nil, List.sum_append]
  omega

-- A whole group of consecutive observations can be missing even when
-- the old and new sums agree. Give each one a known positive count.
theorem missing (n count : Nat) (positive : 0 < count) (many : 1 < n) :
    let shown := List.replicate n count
    let after := [n * count]
    shown.sum = after.sum ∧ after.length < shown.length ∧ count < after.sum := by
  simp only [List.sum_replicate_nat, List.sum_cons, List.sum_nil, Nat.add_zero,
    List.length_cons, List.length_nil, List.length_replicate]
  exact ⟨True.intro, many, by simpa using Nat.mul_lt_mul_of_pos_right many positive⟩

end SplitGuard
