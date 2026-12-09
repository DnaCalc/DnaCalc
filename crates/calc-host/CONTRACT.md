# calc-host contract

CalcHost owns the authored workbook revision and its engine state. It drives CalcDoc and CalcEngine for
workbook commands, recalculation, projection and save.

- `HostState::open` loads the document and initializes calculation state (`src/state.rs:298`).
  Commands prepare document and graph edits against the same revision before committing.
  Projections carry value provenance (`src/command.rs:343`, `src/lib.rs:11`).
- `HostSession` is the application entry point. It submits `SkinIntent`s, owns undo, redo and the
  calculation lifecycle, and publishes changes to subscribers (`src/session.rs:385`,
  `src/session.rs:918`, `src/lib.rs:33`).
- `automation::HostRuntime` is the application (HOST_LAYERS 5.2): open workbooks, the application
  state of Excel's `Application` (`AppState`), the window table, and `execute_view(Actor, ViewCommand)`,
  whose ingress follows from the actor (`src/automation/runtime_exec.rs`). Sessions reach it through
  `adopt_session`; dc-9cbv9 makes it their only owner. `execute_app(Actor, AppCommand)` is the one place
  `StatusBar`, `ScreenUpdating`, `DisplayAlerts` and the marked copy change; each change is published on the
  runtime's one change feed (`subscribe()`, `Subscription::next_batch`, which withholds view events while
  `ScreenUpdating` is False) (`src/automation/feed.rs`, dc-rnn68). The scopes of one session share one
  workbook identity and one `BookState` record in the runtime (dc-hsr68).
- Session save accepts an Excel save context; document writing happens through the prepared save
  (`src/session.rs:759`, `src/save.rs:157`). Workbook event sources and failure records go through
  the session and its event contract (`src/events.rs`). `HostSession::enter_in_break_mode` takes an entry
  while VBA is stopped in the debugger: committed with its calculation pending and no Change (dc-dkxbo).
- `tests/round_trip.rs` and `tests/events.rs` exercise the host route. Calculation and save ordering
  are specified in `docs/architecture/RECALC_CONTRACT.md`.

Surface: 23070e53e492871b at 4fb74eaf
