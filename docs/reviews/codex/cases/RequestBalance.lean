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

-- SheetRequests.tla: a sheet is running. The only work that can start
-- before the second sheet request is one single-step Calculate Now.
def steps : Nat → State → State
  | 0, s => s
  | k+1, s => steps k (advance 0 s)

theorem afterSteps (k : Nat) (s : State) :
    (steps k s).left = s.left - k ∧
    (steps k s).waiting = s.waiting - (k - s.left) := by
  induction k generalizing s with
  | zero => simp [steps]
  | succ k ih =>
    obtain ⟨l, w⟩ := ih (advance 0 s)
    rw [steps, l, w]
    rcases s with ⟨_|r, _|q, n⟩ <;> simp [advance] <;> omega

-- Start S, give it `before` extra steps, send F (which gives one step),
-- then give `later` more steps. Only an idle slot with F still waiting
-- lets the final S replace F. This holds beyond the four costs in TLC.
theorem sheetWindow (extra before later : Nat) :
    let s := steps later (request 0 false (steps before ⟨extra, 0, 0⟩))
    (s.left = 0 ∧ s.waiting = 1) ↔ extra = before + 1 + later := by
  have l := (afterSteps before ⟨extra, 0, 0⟩).1
  have one (x : Nat) : 1 - x = 1 ↔ x = 0 := by omega
  dsimp only [request]
  rw [← steps, (afterSteps (later + 1) _).1, (afterSteps (later + 1) _).2]
  simp only [l]
  change (extra - before - (later + 1) = 0 ∧ 1 - (later + 1 - (extra - before)) = 1) ↔ _
  rw [one, Nat.sub_eq_zero_iff_le, Nat.sub_eq_zero_iff_le]
  omega

end RequestBalance
