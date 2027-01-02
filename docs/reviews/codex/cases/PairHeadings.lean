/- A formula refers to one field in each of several tables. Keep only
   changes that affect it, in the host's table order. For each change
   the host prepends a new write made from the starting formula. -/
namespace PairHeadings

variable {α : Type}

def prepend (follow : Bool) (original : α) (pending : List α) (rename : α → α) : List α :=
  rename original :: (if follow then pending.map rename else pending)

-- When writes replace the same target, only the last write survives.
-- If pending writes do not follow edits, that is the FIRST change alone.
theorem survives (follow : Bool) (original last : α) (prior : List α) (changes : List (α → α)) :
    ∃ before, changes.foldl (prepend follow original) (prior ++ [last]) =
      before ++ [if follow then changes.foldl (fun x f => f x) last else last] := by
  induction changes generalizing last prior with
  | nil => exact ⟨prior, by simp⟩
  | cons f fs ih =>
    cases follow
    · simpa [prepend] using ih last (f original :: prior)
    · simpa [prepend] using ih (f last) (f original :: prior.map f)

-- An extra 1, 2 or 4 birds in the other column identifies every missed
-- reference from the total alone. The three flags list the misses.
def delta (a b c : Bool) := a.toNat + 2 * b.toNat + 4 * c.toNat

theorem distinguish (a b c d e f : Bool) :
    delta a b c = delta d e f ↔ a = d ∧ b = e ∧ c = f := by
  cases a <;> cases b <;> cases c <;> cases d <;> cases e <;> cases f <;> decide

-- A, C, E hold 11, 29, 47. B, D, F hold 12, 31, 51. Print the two
-- predictions for all nonempty subsets of the tables and paste targets.
#eval show IO Unit from do
  for order in [[0,1,2],[0,2,1],[1,0,2],[1,2,0],[2,0,1],[2,1,0]] do
    for pasted in [1:8] do
      for used in [1:8] do
        let affected := order.filter fun i => pasted.testBit i && used.testBit i
        let edits := affected.map fun i => fun (mask : Nat) => mask ^^^ (2^i)
        let total := fun (follow : Bool) => Id.run do
          let labels := (edits.foldl (prepend follow 0) []).getLast?.getD 0
          let mut n := 0
          for i in [0:3] do
            if used.testBit i then
              n := n + #[11,29,47][i]! + (if labels.testBit i == pasted.testBit i then 0 else 2^i)
          return n
        IO.println s!"{String.join (order.map toString)} {pasted} {used} {total true} {total false}"

end PairHeadings
