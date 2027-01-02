theorem reversed (first middle last : Int) (h : first < last) :
    first + middle + last = last + middle + first ∧
    first + 2*middle + 3*last - (last + 2*middle + 3*first) = 2*(last - first) ∧
    0 < last - first ∧ first - last < 0 := by omega

-- Even the weighted check above can miss a change of dates. The highest
-- reading is the third. Its date crosses the midpoint of the same interval.
theorem peak (day step : Int) (h : 0 < step) :
    let a := day + step
    let b := day + 11*step
    let c := day + 12*step
    let x := day + 4*step
    let y := day + 5*step
    let z := day + 15*step
    let last := day + 16*step
    (day < a ∧ a < b ∧ b < c ∧ c < last) ∧
    (day < x ∧ x < y ∧ y < z ∧ z < last) ∧
    a + b + c = x + y + z ∧ 2*a + 3*b + 4*c = 2*x + 3*y + 4*z ∧
    2*y < day + last ∧ day + last < 2*b ∧ b - y = 6*step := by
  dsimp
  omega
