/- The Board looks for a common heading and at least half the distinct
   nonempty visit keys present among the cards. All cards here are unique.
   Count a repeated visit only once. This models the exact half threshold,
   not all of XMATCH or numeric entry. -/
namespace AddVisit

def linked (known missing : Nat) : Prop := known + missing ≤ 2 * known

-- A correctly attributed visit either repeats a known key or adds one.
theorem preserved (k m extra : Nat) (h : linked k m) : linked (k + extra) m := by
  unfold linked at *
  omega

-- Adding distinct unknown keys eventually hides even the original rows.
theorem first_loss (k m : Nat) (h : linked k m) :
    (∀ n ≤ k - m, linked k (m + n)) ∧ ¬linked k (m + (k - m + 1)) := by
  unfold linked at *
  constructor
  · intro n hn
    omega
  · omega

example : linked 1 1 ∧ ¬linked 1 2 := by unfold linked; omega

end AddVisit
