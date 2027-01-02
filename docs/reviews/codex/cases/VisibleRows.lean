-- Counts 1, 2, 4, ... distinguish every subset of the same rows.
def seen : List Bool → Nat
  | [] => 0
  | b::bs => (if b then 1 else 0) + 2 * seen bs

theorem uniqueSum (a b : List Bool) (len : a.length = b.length)
    (eq : seen a = seen b) : a = b := by
  induction a generalizing b with
  | nil => cases b <;> simp_all
  | cons x xs ih =>
    cases b with
    | nil => simp at len
    | cons y ys =>
      simp at len
      simp only [seen] at eq
      have same : x = y := by cases x <;> cases y <;> simp_all <;> omega
      subst y
      have tails : seen xs = seen ys := by omega
      rw [ih ys len tails]

-- Subtract the sum for hidden rows from 255 for the eight-row trial.
theorem complements (a : List Bool) : seen a + seen (a.map Bool.not) + 1 = 2 ^ a.length := by
  induction a with
  | nil => decide
  | cons x xs ih =>
    cases x <;> simp only [List.map_cons, List.length_cons, seen, Nat.pow_succ] <;> simp <;> omega

#eval (List.range 8).map (fun i => (i + 2, 2 ^ i))
#eval seen (List.replicate 8 true)
