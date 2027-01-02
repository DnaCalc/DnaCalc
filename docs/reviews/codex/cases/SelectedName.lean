/- Each LET name either adds one to its predecessor (true), or reads
   the same fixed cell (false). The first predecessor is the LAMBDA
   parameter in the formula, but an outer name, or #NAME? (none), when
   the LET runs alone. The selected expression is the last LET name. -/
namespace SelectedName

def run (fixed : Nat) (x : Option Nat) : List Bool → Option Nat
  | [] => x
  | link :: rest => run fixed (if link then x.map (· + 1) else some fixed) rest

-- For any chain, changing the initial binding matters exactly when
-- every step reads its predecessor and the two bindings differ.
theorem same (fixed : Nat) (links : List Bool) (x y : Option Nat) :
    run fixed x links = run fixed y links ↔ x = y ∨ false ∈ links := by
  induction links generalizing x y with
  | nil => simp [run]
  | cons link rest ih =>
    cases link <;> cases x <;> cases y <;> simp [run, ih]

def paths : Nat → List (List Bool)
  | 0 => [[]]
  | n+1 => (paths n).flatMap fun p => [false :: p, true :: p]

-- Columns: links, call with 11, call with 13, outer LET, workbook name, no name.
#eval show IO Unit from do
  for n in [1:6] do
    for p in paths n do
      let bits := String.ofList (p.map fun b => if b then '1' else '0')
      let readings := [some 11, some 13, some 29, some 47, none].map fun x =>
        ((run 7 x p).map toString).getD "#NAME?"
      IO.println (String.intercalate " " (bits :: readings))

end SelectedName
