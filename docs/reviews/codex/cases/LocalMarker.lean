/- A workbook name appears inside zero or more calls. No local name
   matches it by Excel's parameter comparison. Some local names do match
   when converted to capitals. One false local marker loses the lookup.
   IFERROR then hides the error behind zero. This is a model of the two
   comparisons, not a proof about the formula parser or Unicode tables. -/
namespace LocalMarker

-- Each layer either doubles the inner result in a LET/LAMBDA body,
-- or returns the initializer/argument unchanged. An unrelated LET also doubles.
def body (op : Nat) : Bool := op < 2
def factor (op : Nat) : Nat := if op == 2 || op == 3 then 1 else 2

def product : List Nat → Nat
  | [] => 1
  | op :: rest => factor op * product rest

-- When marked, the reference does not resolve to a workbook name.
def evaluate (sameCaps : Bool) (cell : Nat) : List Nat → Bool → Option Nat
  | [], marked => if marked then none else some cell
  | op :: rest, marked =>
    (evaluate sameCaps cell rest (marked || (sameCaps && body op))).map (factor op * ·)

theorem result (sameCaps : Bool) (cell : Nat) (path : List Nat) (marked : Bool) :
    evaluate sameCaps cell path marked =
      if marked || (sameCaps && path.any body) then none else some (product path * cell) := by
  induction path generalizing marked with
  | nil => simp [evaluate, product]
  | cons op rest ih =>
    rw [evaluate, ih, List.any_cons, product]
    cases sameCaps <;> cases marked <;> cases h : body op <;>
      cases k : rest.any body <;> simp [Nat.mul_assoc]

theorem hidden (sameCaps : Bool) (path : List Nat) :
    (evaluate sameCaps 0 path false).getD 0 = 0 := by
  rw [result]; split <;> simp

-- 0: LET body, 1: LAMBDA body, 2: LET value, 3: LAMBDA argument,
-- 4: body of LET with an unrelated name.
def paths : Nat → List (List Nat)
  | 0 => [[]]
  | n+1 => (paths n).flatMap fun p => [0,1,2,3,4].map (· :: p)

#eval show IO Unit from do
  for depth in [1:4] do
    for p in paths depth do
      let values := [false,true].flatMap fun same =>
        [0,99,47].map fun cell => (evaluate same cell p false).getD 0
      IO.println (String.intercalate " " (String.join (p.map toString) :: values.map toString))
end LocalMarker
