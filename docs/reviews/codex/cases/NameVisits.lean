/- tools/scale-suite/NAMES.md. Step_0 reads the input. Every later
   Step calls its predecessor once in the test, and once more in the
   false branch unless LET has already bound the result. Count calls,
   including Step_0, assuming no reuse between separate invocations. -/
def visits (twice : Bool) : Nat → Nat
  | 0 => 1
  | n+1 => 1 + (if twice then 2 else 1) * visits twice n

theorem single_use (n : Nat) : visits false n = n+1 := by
  induction n with
  | zero => rfl
  | succ n ih => simp [visits, ih]; omega

theorem repeated_use (n : Nat) : visits true n + 1 = 2^(n+1) := by
  induction n with
  | zero => rfl
  | succ n ih => rw [visits, Nat.pow_succ _ (n+1)]; simp; omega

-- Cross the 1,024-entry trace limit. The engine also counts omitted calls.
#eval show IO Unit from do
  for d in [4, 7, 8, 9, 10, 11, 12, 13] do
    IO.println s!"{d} {visits false d} {visits true d}"
