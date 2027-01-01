/- The active workbook in Requests.tla. No edits, cancellation, outside
   waits or failure. Each calculation needs `extra` more steps after its
   first. A step of the driver when idle does nothing. -/
namespace RequestBalance

structure State where
  left : Nat
  waiting : Nat
  finished : Nat

def advance (extra : Nat) : State → State
  | ⟨0, 0, n⟩ => ⟨0, 0, n⟩
  | ⟨0, w+1, n⟩ => ⟨extra, w, if extra = 0 then n+1 else n⟩
  | ⟨k+1, w, n⟩ => ⟨k, w, if k = 0 then n+1 else n⟩

def request (extra : Nat) (countAll : Bool) (s : State) :=
  advance extra {s with waiting := if countAll then s.waiting + 1 else 1}

-- Count every request still represented, including the active one.
def balance (s : State) := s.finished + s.waiting + min 1 s.left
def remaining (extra : Nat) (s : State) := s.left + s.waiting * (extra+1)

theorem preserved (extra : Nat) (s : State) : balance (advance extra s) = balance s := by
  rcases s with ⟨_|k, _|w, n⟩ <;> simp [balance, advance] <;> split <;> omega

-- With no more requests the remaining work falls by one per non-idle step.
theorem drains (extra : Nat) (s : State) :
    remaining extra (advance extra s) = remaining extra s - 1 := by
  rcases s with ⟨_|k, _|w, n⟩ <;> simp [advance, remaining, Nat.succ_mul] <;> omega

-- A count retains each arrival. The flag retains it only if none is waiting,
-- even when the new step finishes the active calculation.
theorem counted (extra : Nat) (s : State) :
    balance (request extra true s) = balance s + 1 := by
  unfold request
  rw [preserved]
  simp [balance]; omega

theorem flag (extra : Nat) (s : State) :
    balance (request extra false s) + s.waiting = balance s + 1 ∧
    (balance (request extra false s) = balance s ↔ s.waiting = 1) := by
  unfold request
  rw [preserved]
  simp [balance]; omega

-- Predict the number of runs after draining and the steps still needed.
def predict (extra : Nat) (actions : String) : Nat × Nat :=
  let s := actions.toList.foldl (fun state op =>
    if op = 'F' then request extra false state else advance extra state) ⟨0, 0, 0⟩
  (balance s, remaining extra s)

example : predict 1 "FFF" = (2, 1) := by decide
example : predict 1 "FFaF" = (3, 2) := by decide

end RequestBalance
