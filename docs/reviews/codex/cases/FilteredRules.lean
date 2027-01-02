/- One set of rows is visible for the first paste and its complement
   for the second. Compare a write that uses the same selection for
   both parts of a record with one that only filters the count. -/
namespace FilteredRules

structure Record where
  count : Nat
  limit : Nat

def paste (keep : Bool) (shown : Bool) (src dst : Record) : Record :=
  ⟨if shown then src.count else dst.count,
   if shown || !keep then src.limit else dst.limit⟩

def both (keep first : Bool) (a b original : Record) :=
  paste keep (!first) b (paste keep first a original)

theorem sameRows (first : Bool) (a b original : Record) :
    both true first a b original = both true (!first) b a original := by
  cases first <;> rfl

-- With two different positive limits, the same next count can be
-- accepted in one order and rejected in the other, on every row.
theorem differentRows (first : Bool) (a b original : Record) (next : Nat)
    (lower : 0 < a.limit) (above : a.limit < next) (within : next ≤ b.limit) :
    let ab := both false first a b original
    let ba := both false (!first) b a original
    ab.count = ba.count ∧ next ≤ ab.limit ∧ 0 < ba.limit ∧ ba.limit < next := by
  cases first <;> exact ⟨rfl, within, lower, above⟩

end FilteredRules
