/- Sites 0 and n+1 show. Each of the n skipped sites between them has
   a line in C. No B cell has a line. Only a row between two visible
   rows of the same rectangle can lose a line under the interval rule. -/
namespace FilterLine

def shown (n i : Nat) := i = 0 ∨ i = n + 1

def covered (n lo hi i : Nat) :=
  ∃ a b, shown n a ∧ shown n b ∧ lo ≤ a ∧ a ≤ i ∧ i ≤ b ∧ b ≤ hi

-- The whole selection reaches every skipped site. Any division into
-- two pieces keeps all of them, even a cut next to a visible endpoint.
theorem split (n cut i : Nat) (hc : cut ≤ n) (hi : 1 ≤ i) (hn : i ≤ n) :
    covered n 0 (n+1) i ∧ ¬ covered n 0 cut i ∧ ¬ covered n (cut+1) (n+1) i := by
  refine ⟨⟨0, n+1, Or.inl rfl, Or.inr rfl, by omega, by omega, by omega, by omega⟩, ?_, ?_⟩
  · rintro ⟨a, b, _, hb, _, _, _, _⟩
    unfold shown at hb
    omega
  · rintro ⟨a, b, ha, _, _, _, _, _⟩
    unfold shown at ha
    omega

-- No numeric change can reveal the loss when the visible pairs agree.
theorem unchanged (n : Nat) (left right : Nat → Nat)
    (head : left 0 = right 0) (tail : left (n+1) = right (n+1)) (i : Nat) :
    (if i = 0 ∨ i = n+1 then left i else right i) = right i := by
  split
  · next h => rcases h with rfl | rfl <;> assumption
  · rfl

end FilterLine
