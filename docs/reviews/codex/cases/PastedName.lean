/- One pair per workbook name and sheet name. Different pairs have no
   lookup key in common. Inputs describe two comparisons, not Unicode
   rules. The sheet name wins when both refer to one lookup key. -/
namespace PastedName

structure Pair where
  shared : Bool     -- both spellings resolve to the sheet name
  collapsed : Bool  -- the dialog drops the workbook row

def rows (same : Pair → Bool) (pairs : List Pair) :=
  pairs.length + (pairs.filter fun p => !(same p)).length

def extra (pairs : List Pair) :=
  (pairs.filter fun p => p.shared && !p.collapsed).length

-- Assuming the dialog never merges distinct names, each workbook definition
-- that cannot be selected as advertised costs exactly one additional row.
theorem footprint (pairs : List Pair)
    (sound : ∀ p ∈ pairs, p.collapsed = true → p.shared = true) :
    rows Pair.collapsed pairs = rows Pair.shared pairs + extra pairs := by
  induction pairs with
  | nil => rfl
  | cons p ps ih =>
    have hp := sound p (by simp)
    specialize ih (fun q h => sound q (by simp [h]))
    unfold rows extra at *
    cases p with
    | mk s c => cases s <;> cases c <;> simp_all <;> omega

-- SUM ignores pasted text. The next n rows each contain the same total.
theorem loss (n overwritten total : Nat) (h : overwritten ≤ n) :
    n * total = (n - overwritten) * total + overwritten * total := by
  rw [← Nat.add_mul, Nat.sub_add_cancel h]

def patterns : Nat → List (List Bool)
  | 0 => [[]]
  | n+1 => (patterns n).flatMap fun t => [false :: t, true :: t]

-- Six optional spelling changes, an ASCII case pair and two distinct names.
#eval show IO Unit from do
  for changes in patterns 6 do
    let pairs := [Pair.mk true true, Pair.mk false false] ++
      changes.map (fun changed => Pair.mk true (!changed))
    let mask := String.ofList (changes.map fun b => if b then '1' else '0')
    let kept := 6 - extra pairs
    IO.println s!"{mask} {rows Pair.shared pairs} {rows Pair.collapsed pairs} {extra pairs} {kept*40} {kept*58} {kept*76}"

end PastedName
