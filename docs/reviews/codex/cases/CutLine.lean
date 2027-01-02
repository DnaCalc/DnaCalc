-- Pair two surveys [low, high, last] and [high, low, last]. After a
-- swap of formulas alone, even a check of each row's sum and last
-- point passes. Compare last minus previous with the chart instead.
namespace CutLine

def middle (low high : Int) (first : Bool) := if first then high else low

theorem opposite (low high last : Int) (l : low < last) (h : last < high)
    (first : Bool) :
    low + high + last = high + low + last ∧
    ((last - middle low high first < 0 ∧ 0 < last - middle low high (!first)) ∨
     (last - middle low high (!first) < 0 ∧ 0 < last - middle low high first)) := by
  cases first <;> simp [middle] <;> omega

-- All pairs can hide the problem even in the total of the changes.
-- A symmetric pair contributes zero to each total, independently of
-- the counts in every other pair.
theorem invisible (last gap : Int) (positive : 0 < gap) :
    let fall := last - (last + gap)
    let rise := last - (last - gap)
    rise + fall = 0 ∧ fall + rise = 0 ∧ rise - fall = 2 * gap ∧ rise ≠ fall := by
  dsimp
  omega

end CutLine
