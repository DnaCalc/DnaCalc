//! dc-nm4hb (HOSTING_API 8.M1): stepping and the random seed are public on the session, so a
//! driver no longer reaches around it into the engine state or the crate-private advance.
use calc_host::value::{CellKey, CoreRef};
use calc_host::{
    CalcMode, HostOptions, HostProgress, HostSession, MemorySource, OpenPolicy, ProjectedValue,
    ProjectionRequest, SkinIntent, Unobserved, WorkBudget, project,
};
use std::sync::Arc;

fn session() -> HostSession {
    HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package())),
        &OpenPolicy::default(),
        HostOptions { calc_mode: Some(CalcMode::Automatic), ..Default::default() },
    )
    .unwrap()
}

fn number_at(session: &HostSession, at: CellKey) -> Option<f64> {
    let page = project(session.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
    match page.cells()[0].value() {
        ProjectedValue::Calculated { value, .. } => match value.core_ref() {
            CoreRef::Number(n) => Some(n),
            _ => None,
        },
        _ => None,
    }
}

fn rand_with(seed: u64) -> f64 {
    let mut session = session();
    session.set_random_seed(seed);
    assert_eq!(session.random_seed(), seed);
    let sheet = session.host().sheets()[0].id();
    let at = CellKey::new(sheet, 1, 1).unwrap();
    assert!(session.dispatch(SkinIntent::EnterCell { at, text: "=RAND()".into() }).accepted());
    while session.has_pending_calculation() {
        session.advance(WorkBudget::UNLIMITED, &mut Unobserved);
    }
    number_at(&session, at).expect("RAND calculated")
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_seed_is_set_on_the_session_and_fixes_rand() {
    assert_eq!(rand_with(7), rand_with(7));
    assert_ne!(rand_with(7), rand_with(8));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn advance_steps_a_session_that_has_nothing_pending() {
    let mut session = session();
    let (progress, _) = session.advance(WorkBudget::UNLIMITED, &mut Unobserved);
    assert!(matches!(progress, HostProgress::Current | HostProgress::Published(_)), "{progress:?}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_session_command_runs_without_a_skin_intent_and_skin_only_intents_are_not_commands() {
    use calc_host::SessionCommand;
    let mut session = session();
    let sheet = session.host().sheets()[0].id();
    let at = CellKey::new(sheet, 1, 1).unwrap();
    let receipt = session.execute(SessionCommand::EnterCell { at, text: "=41+1".into() });
    assert!(receipt.accepted(), "{receipt:?}");
    while session.has_pending_calculation() {
        session.advance(WorkBudget::UNLIMITED, &mut Unobserved);
    }
    assert_eq!(number_at(&session, at), Some(42.0));
    assert!(session.execute(SessionCommand::Undo).accepted());
    assert!(session.execute(SessionCommand::Redo).accepted());
    let intent: SkinIntent = SessionCommand::Recalculate.into();
    assert_eq!(intent.into_session_command(), Some(SessionCommand::Recalculate));
    assert_eq!(SkinIntent::Select(Default::default()).into_session_command(), None);
}
