/- Generalize the retirement check in Revisions.tla to any finite list of
   replies in any order after the last invalidation. An epoch identifies
   immutable inputs. Assume each reply is correct for its own epoch. -/
namespace Revisions

structure Reply (α : Type) where
  epoch : Nat
  value : α

variable {α : Type}

def accept (epoch : Nat) (held : Option α) (r : Reply α) : Option α :=
  if r.epoch = epoch then some r.value else held

-- Late replies can neither fill a missing result nor replace a newer one.
-- Progress needs at least one reply for the requested epoch.
theorem retire (answer : Nat → α) (epoch : Nat) (replies : List (Reply α))
    (valid : ∀ r ∈ replies, r.value = answer r.epoch) (held : Option α) :
    replies.foldl (accept epoch) held =
      if replies.any (fun r => r.epoch == epoch) then some (answer epoch) else held := by
  induction replies generalizing held with
  | nil => simp
  | cons r rs ih =>
    rw [List.foldl_cons, ih (fun x hx => valid x (List.mem_cons_of_mem r hx))]
    by_cases h : r.epoch = epoch
    · simp [accept, h, valid r (by simp)]
    · simp [accept, h]

-- A generation must not be an Undo stack depth. Two branches of equal
-- depth can require different answers even though they share a parent.
example : [⟨1, 47⟩, ⟨1, 29⟩].foldl (accept 1) none = some 29 := by decide
example : [⟨3, 47⟩, ⟨1, 29⟩].foldl (accept 3) none = some 47 := by decide

end Revisions
