-- A survey records a zero for each visit where no birds were seen.
-- If a reader drops those rows as obsolete spill values, SUM is unchanged.
-- Compare the two exact means by cross multiplication, before rounding.
theorem missingVisits (total kept lost : Nat) (birds : total > 0)
    (visits : kept > 0) (missing : lost > 0) :
    total + (List.replicate lost 0).sum = total ∧
    0 < kept ∧ kept < kept + lost ∧ total * kept < total * (kept + lost) := by
  have more : kept < kept + lost := by omega
  exact ⟨by simp [List.sum_replicate_nat], visits, more, Nat.mul_lt_mul_of_pos_left more birds⟩
