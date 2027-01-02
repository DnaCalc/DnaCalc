/- The copy already has the sheet's own definitions. A workbook name referring
   to the source can add one more definition. Its lookup key and the decision
   to skip that addition are separate inputs. This models neither spelling
   rules nor Excel. Values are the counts read from the two definitions. -/
namespace CopiedName

abbrev Names := Nat → Option Nat

def add (own : Names) (key : Nat) (skip : Bool) (count query : Nat) :=
  if skip || query != key then own query else some count

-- Keep all existing names and make the new count available at an unused key.
theorem preserves (own : Names) (key : Nat) (skip : Bool) :
    (∀ count query, add own key skip count query =
      (own query).or (if query = key then some count else none)) ↔
    skip = (own key).isSome := by
  constructor
  · intro h
    -- Choose a count different from the local one, if present.
    specialize h ((own key).getD 0 + 1) key
    cases e : own key <;> cases skip <;> simp_all [add, Option.or]
  · rintro rfl count query
    by_cases same : query = key
    · subst query
      cases h : own key <;> simp [add, h, Option.or]
    · cases h : own query <;> simp [add, h, same, Option.or]

-- If the values happen to agree, testing only the opening copy can miss the error.
theorem hidden (own : Names) (key before after : Nat) (skip : Bool) :
    (add own key skip before key = own key ∧ add own key skip after key ≠ own key) ↔
    (skip = false ∧ own key = some before ∧ after ≠ before) := by
  cases skip <;> cases h : own key <;> simp [add, h] <;> grind

#eval show IO Unit from do
  for skip in [false, true] do
    for first in [11, 29] do
      let own : Names := fun k => if k = 0 then some 29 else none
      let read := fun n => (add own 0 skip n 0).get!
      IO.println s!"skip={skip}, opening A1={first}: {read first} then {read 47}"

end CopiedName
