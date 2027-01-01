/- `calc-engine/src/recalc.rs`, parallel::evaluate_level. Number the atomic
   fetch_add(32) calls in modification order, starting at zero. Each claim
   runs through min (from + 32) len, exclusive. No library beyond Lean. -/
namespace WorkerSlots

def covers (len claim slot : Nat) : Prop :=
  32 * claim ≤ slot ∧ slot < min (32 * claim + 32) len

-- Every legal slot has exactly one owner, including in the short last claim.
theorem unique_owner (len slot : Nat) (valid : slot < len) :
    ∃ claim, covers len claim slot ∧ ∀ other, covers len other slot → other = claim := by
  refine ⟨slot / 32, ?_, ?_⟩
  · unfold covers
    omega
  · intro other h
    unfold covers at h
    omega

-- The inner loop never addresses a missing OnceLock, even for an empty level.
theorem in_bounds (len claim slot : Nat) (held : covers len claim slot) : slot < len := by
  unfold covers at held
  omega

-- A worker retires on its first claim past the end. The cursor counts all
-- claims in atomic order, even those whose evaluations have not returned.
def retired (len claim stops : Nat) := if 32 * claim < len then stops else stops + 1

inductive Cursor (len workers : Nat) : Nat → Nat → Prop
  | initial : Cursor len workers 0 0
  | take {claim stops} : Cursor len workers claim stops → stops < workers →
      Cursor len workers (claim + 1) (retired len claim stops)

theorem progress (len workers claim stops : Nat) (live : stops < workers) :
    len - 32 * (claim + 1) + (workers - retired len claim stops) <
      len - 32 * claim + (workers - stops) := by
  unfold retired
  split <;> omega

theorem bounds {len workers claim stops : Nat} (h : Cursor len workers claim stops) :
    32 * claim ≤ len + 31 + 32 * stops ∧ (stops = 0 ∨ len ≤ 32 * claim) := by
  induction h with
  | initial => simp
  | take => unfold retired; split <;> omega

-- Sufficient room in a machine word for even the last unsuccessful fetch.
theorem no_wrap {len workers claim stops limit : Nat} (h : Cursor len workers claim stops)
    (room : len + 31 + 32 * workers < limit) (live : stops < workers) :
    32 * claim + 32 < limit := by
  have := bounds h
  omega

theorem all_claimed {len workers claim slot : Nat} (h : Cursor len workers claim workers)
    (started : workers > 0) (valid : slot < len) :
    ∃ k, k < claim ∧ covers len k slot := by
  have := bounds h
  refine ⟨slot / 32, ?_, ?_⟩
  · omega
  · unfold covers; omega

end WorkerSlots

namespace Viewport

/- `choose_node`, with runnable work both on and off screen. Count decisions
   until the oldest off-screen candidate gets a turn. Either B or C can be
   visible; A remains the oldest eligible off-screen formula throughout.
   A switch of view does not reset preferred_quanta. Return the column
   numbers served before A gets the next decision. -/
def beforeA (preferred : Nat) (visible : Nat → Bool) : List Nat :=
  if preferred ≥ 7 then []
  else (if visible preferred then 3 else 2) :: beforeA (preferred + 1) visible
termination_by 7 - preferred

theorem service (preferred : Nat) (visible : Nat → Bool) :
    1 ∉ beforeA preferred visible ∧ (beforeA preferred visible).length = 7 - preferred := by
  rw [beforeA]
  split
  · simp; omega
  · obtain ⟨absent, len⟩ := service (preferred + 1) visible
    cases h : visible preferred <;> simp [absent, len] <;> omega
termination_by 7 - preferred

-- Expected evaluator entries for handoff::scroll, including A on turn 8.
#eval show IO Unit from do
  for mask in [0:256] do
    let first := beforeA 0 (fun i => mask.testBit i) ++ [1]
    IO.println (String.join (first.map toString))

end Viewport
