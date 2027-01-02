/- Two accepted tabs. A lookup scans the tabs in order and stops at the
   first matching key. The keys are inputs, not an Excel casing rule. -/
namespace TabLookup

def read (firstKey secondKey firstValue secondValue : Nat) :=
  if firstKey = secondKey then firstValue else secondValue

-- Looking up the second tab by its own name must work for any two counts.
theorem distinct (a b : Nat) : (∀ x y, read a b x y = y) ↔ a ≠ b := by
  constructor
  · intro h eq
    have bad := h 11 29
    simp [read, eq] at bad
  · intro ne x y
    simp [read, ne]

-- A total of two explicit references need not expose the error until an edit.
theorem both (a b x y : Nat) :
    x + read a b x y ≠ x + y ↔ a = b ∧ x ≠ y := by
  by_cases h : a = b <;> simp [read, h]

-- A fixed summary, an opening boundary, two sites, and a closing boundary.
-- 1: rename the other site. 2: exchange positions. 3 and 4: edit the counts.
structure Sites where
  same : Bool
  targetFirst : Bool
  other : Nat := 11
  target : Nat := 29

def edit (collision : Bool) (s : Sites) (op : Nat) : Sites :=
  match op with
  | 1 => {s with same := collision}
  | 2 => {s with targetFirst := !s.targetFirst}
  | 3 => {s with other := 7}
  | _ => {s with target := 53}

def prediction (s : Sites) : List Nat :=
  let a := if s.targetFirst then s.target else s.other
  let b := if s.targetFirst then s.other else s.target
  let seen := read s.same.toNat 1 a b
  [if s.targetFirst then a else seen, if s.targetFirst then 3 else read s.same.toNat 1 3 4,
   a + seen, a + b, s.target, if s.targetFirst then 3 else 4]

-- Output: collision, initial order, operations, then six predictions at
-- the start and after each operation. The last two are the intended target.
#eval show IO Unit from do
  for collision in [false, true] do
    for first in [false, true] do
      let ops := [1, 2, 3, 4]
      for a in ops do
        for b in ops.erase a do
          for c in (ops.erase a).erase b do
            let steps := [a, b, c] ++ (((ops.erase a).erase b).erase c)
            let mut s : Sites := {same := false, targetFirst := first}
            let mut row := [collision.toNat, first.toNat] ++ steps ++ prediction s
            for op in steps do
              s := edit collision s op
              row := row ++ prediction s
            IO.println (String.intercalate " " (row.map toString))
end TabLookup
