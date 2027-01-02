-- A sum can agree even if two counts trade sites. A positional reader
-- distinguishing these two locations detects every nontrivial trade.
theorem twoPositions (a b i j rest : Nat) (diff : i ≠ j) :
    a+b+rest=b+a+rest ∧ (i*a+j*b+rest=i*b+j*a+rest ↔ a=b) := by
  refine ⟨by omega, ⟨fun h => ?_, by rintro rfl; rfl⟩⟩
  rcases Nat.lt_or_gt_of_ne diff with h' | h'
  · obtain ⟨k, hk⟩ := Nat.exists_eq_add_of_lt h'
    rw [Nat.add_assoc] at hk
    rw [hk, Nat.add_mul i (k+1) a, Nat.add_mul i (k+1) b] at h
    apply Nat.eq_of_mul_eq_mul_left (Nat.succ_pos k)
    change (k+1)*a = (k+1)*b
    omega
  · obtain ⟨k, hk⟩ := Nat.exists_eq_add_of_lt h'
    rw [Nat.add_assoc] at hk
    rw [hk, Nat.add_mul j (k+1) a, Nat.add_mul j (k+1) b] at h
    apply Nat.eq_of_mul_eq_mul_left (Nat.succ_pos k)
    change (k+1)*a = (k+1)*b
    omega
