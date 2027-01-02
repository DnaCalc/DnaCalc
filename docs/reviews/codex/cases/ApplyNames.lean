/- Start with one reference to A1. Each layer adds another A1 outside a
   wrapper around the existing expression. A wrapper can put the expression
   inside a local Birds = 29, or leave its current scope unchanged.
   This models binding at each reference, not the Excel command. -/
namespace ApplyNames

-- Evaluate after replacing every A1 with Birds. Opening a matching local
-- scope affects the expression inside it, never the term beside it.
def value (bound visible : Nat) : List Bool → Nat
  | [] => visible
  | hides :: rest => visible + value bound (if hides then bound else visible) rest

-- Number of references still reading the cell, up to the first matching scope.
def live : List Bool → Nat
  | [] => 1
  | true :: _ => 1
  | false :: rest => 1 + live rest

theorem allLocal (bound : Nat) (layers : List Bool) :
    value bound bound layers = (layers.length + 1) * bound := by
  induction layers with
  | nil => simp [value]
  | cons h t ih => simp [value, ih, Nat.succ_mul]; omega

-- The increase after editing the cell measures exactly the surviving references.
theorem change (bound cell delta : Nat) (layers : List Bool) :
    value bound (cell + delta) layers = value bound cell layers + live layers * delta := by
  induction layers with
  | nil => simp [value, live]
  | cons h t ih => cases h <;> simp [value, live, ih, Nat.add_mul] <;> omega

theorem intact (layers : List Bool) :
    live layers = layers.length + 1 ↔ true ∉ layers := by
  induction layers with
  | nil => simp [live]
  | cons h t ih => cases h <;> simp [live, Nat.add_comm 1, ih]

-- 0,1: LET body and LAMBDA body (Birds). 2: LET body (Nests).
-- 3,4: initializer of LET and argument to LAMBDA, both named Birds.
def paths : Nat → List (List Nat)
  | 0 => [[]]
  | n+1 => (paths n).flatMap fun p => [0,1,2,3,4].map (· :: p)

#eval show IO Unit from do
  for n in [1:4] do
    for p in paths n do
      let layers := p.map (· < 2 : Nat → Bool)
      let tag := String.join (p.map toString)
      let readings := [11, 29, 47].map fun x => value 29 x layers
      IO.println (String.intercalate " " (tag :: ((live layers :: readings).map toString)))

end ApplyNames
