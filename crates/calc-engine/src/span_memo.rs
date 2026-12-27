//! The versions of the areas many formulas read (dc-h25d7.2).
//!
//! A result's certificate holds, for each area it read, the latest versions among the area's
//! formulas ([`crate::contract::SpanVersions`]). Finding them walks every formula of the area, once
//! to record the read and again at each check, so N formulas that read one area of M formulas cost
//! N x M steps. A [`SpanMemo`] keeps what the walk of such an area found, for the next formula
//! that reads the same area.
//!
//! What is kept must be what a walk would find now. It is, by these rules:
//!
//! - Only a settled area is kept: none of its formulas waits to be calculated. So the ordinary
//!   event of a recalculation, a scheduled formula given its result, never touches an area held:
//!   the formula was waiting, and an area that holds a waiting formula is not kept.
//! - Every other event drops what it may touch. A result that fills cells beside its anchor drops
//!   the areas it reaches. A formula scheduled again, given a second result or taken out of the
//!   recalculation drops everything ([`crate::read::Progress`] does this).
//! - The state itself, whose results stand for the formulas a recalculation leaves alone, cannot
//!   change while a step or a check borrows it, and each step begins with nothing held.
//! - A formula that may itself be among the producers of the area it read is walked for, since its
//!   own result is left out of what it read.
//!
//! In a debug build every answer given from here is compared with the walk.

use crate::contract::{RequirementCut, SpanVersions, meets};
use crate::state::EngineState;
use calc_value::GridArea;
use std::collections::HashMap;
use std::hash::BuildHasherDefault;
use std::sync::RwLock;

/// An area of fewer cells is walked: that costs no more than looking it up.
pub(crate) const SHARED_CELLS: u64 = if cfg!(test) { 2 } else { 32 };
/// A walk of fewer formulas and spills is not kept: it costs about what keeping it does.
pub(crate) const SHARED_VISITS: usize = if cfg!(test) { 1 } else { 16 };
/// The rows of a piece of a column ([`crate::contract::pieced_span`]).
pub(crate) const PIECE_ROWS: u32 = if cfg!(test) { 2 } else { 32 };
/// The most pieces held; past it they are dropped and collected anew.
const MOST_PIECES: usize = 1 << 14;
/// The most areas held; past it they are dropped and collected anew. It bounds what a result that
/// fills cells has to look through.
const MOST: usize = 1024;

/// What a walk of an area's formulas finds, whoever reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SpanSummary {
    pub(crate) versions: SpanVersions,
    /// Whether one of the formulas holds an observation of a cached value.
    pub(crate) observed: bool,
}

impl SpanSummary {
    /// What a walk of this area and `other` finds, when no formula is found in both.
    pub(crate) fn with(self, other: Self) -> Self {
        let (a, b) = (self.versions, other.versions);
        SpanSummary {
            versions: SpanVersions {
                authored: a.authored.max(b.authored),
                value: a.value.max(b.value),
                required: a.required.max(b.required),
                satisfied: a.satisfied.max(b.satisfied),
                formulas: a.formulas + b.formulas,
                pending: a.pending + b.pending,
                uncertified: a.uncertified + b.uncertified,
                legacy_tick: a.legacy_tick.max(b.legacy_tick),
                boundary_cache: a.boundary_cache + b.boundary_cache,
                imported_cache: a.imported_cache + b.imported_cache,
                refused: a.refused + b.refused,
            },
            observed: self.observed || other.observed,
        }
    }
}

/// What the areas held were found under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SpanView {
    generation: u64,
    epoch: u64,
    environment: u64,
    bindings: u64,
    /// The identity of the requirements read, or 0 for the state's own.
    cut: usize,
}

impl SpanView {
    pub(crate) fn of(state: &EngineState, cut: Option<&RequirementCut>) -> Self {
        SpanView {
            generation: state.generation,
            epoch: state.contract.epoch(),
            environment: state.contract.environment,
            bindings: state.contract.bindings,
            cut: cut.map_or(0, RequirementCut::identity),
        }
    }
}

#[derive(Debug, Default)]
struct Held {
    view: Option<SpanView>,
    areas: HashMap<GridArea, SpanSummary, BuildHasherDefault<crate::graph::BlockHasher>>,
    /// The pieces of columns held, by the same rules as the areas.
    pieces: HashMap<GridArea, SpanSummary, BuildHasherDefault<crate::graph::BlockHasher>>,
}

impl Held {
    /// Drops what was found under another view than `view`.
    fn under(&mut self, view: SpanView) {
        if self.view != Some(view) {
            self.areas.clear();
            self.pieces.clear();
            self.view = Some(view);
        }
    }
}

/// The areas held for one recalculation or one round of checks, shared by its threads.
#[derive(Debug, Default)]
pub(crate) struct SpanMemo(RwLock<Held>);

impl SpanMemo {
    pub(crate) fn get(&self, view: SpanView, area: GridArea) -> Option<SpanSummary> {
        #[cfg(test)]
        if !SHARING.get() {
            return None;
        }
        let held = self.0.read().expect("no walk fails while it is held");
        (held.view == Some(view))
            .then(|| held.areas.get(&area).copied())
            .flatten()
            .inspect(|_| {
                #[cfg(test)]
                GIVEN.set(GIVEN.get() + 1);
            })
    }

    pub(crate) fn keep(&self, view: SpanView, area: GridArea, found: SpanSummary) {
        debug_assert_eq!(found.versions.pending, 0, "only a settled area is held");
        let mut held = self.0.write().expect("no walk fails while it is held");
        held.under(view);
        if held.areas.len() >= MOST {
            held.areas.clear();
        }
        held.areas.insert(area, found);
    }

    pub(crate) fn piece(&self, view: SpanView, piece: GridArea) -> Option<SpanSummary> {
        #[cfg(test)]
        if !SHARING.get() {
            return None;
        }
        let held = self.0.read().expect("no walk fails while it is held");
        (held.view == Some(view))
            .then(|| held.pieces.get(&piece).copied())
            .flatten()
            .inspect(|_| {
                #[cfg(test)]
                PIECES_GIVEN.set(PIECES_GIVEN.get() + 1);
            })
    }

    pub(crate) fn keep_piece(&self, view: SpanView, piece: GridArea, found: SpanSummary) {
        debug_assert_eq!(found.versions.pending, 0, "only a settled piece is held");
        let mut held = self.0.write().expect("no walk fails while it is held");
        held.under(view);
        if held.pieces.len() >= MOST_PIECES {
            held.pieces.clear();
        }
        held.pieces.insert(piece, found);
    }

    /// Begins a step, which holds nothing from before it.
    pub(crate) fn begin(&mut self) {
        #[cfg(test)]
        if KEEP_BETWEEN_STEPS.get() {
            return;
        }
        self.clear();
    }

    pub(crate) fn clear(&mut self) {
        let held = self.0.get_mut().expect("no walk fails while it is held");
        held.areas.clear();
        held.pieces.clear();
        held.view = None;
    }

    /// Drops the areas that share a cell with `filled`.
    pub(crate) fn drop_meeting(&mut self, filled: GridArea) {
        let held = self.0.get_mut().expect("no walk fails while it is held");
        held.areas.retain(|area, _| !meets(*area, filled));
        // Many more pieces than areas may be held; a piece that a result fills is never asked for
        // while the result fills it, and everything is dropped when it no longer does.
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.0.read().unwrap().areas.len()
    }
}

#[cfg(test)]
thread_local! {
    /// Whether this thread's recalculations keep and use areas at all.
    static SHARING: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    /// Whether a step begins with what the caller has looked up since the last one, so that a
    /// test can hold areas no formula reads.
    static KEEP_BETWEEN_STEPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// How often [`SpanMemo::check`] was called.
    static CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How often a piece held was given.
    static PIECES_GIVEN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How often an area held was given.
    static GIVEN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
impl SpanMemo {
    /// Compares every area held with the walk: called after each result of a recalculation, and
    /// done at every fifth, since an area that no longer stands is held until all are dropped.
    pub(crate) fn check(
        &self,
        state: &EngineState,
        progress: &crate::read::Progress,
        cut: Option<&RequirementCut>,
    ) {
        CHECKS.set(CHECKS.get() + 1);
        let held = self.0.read().unwrap();
        if CHECKS.get() % 5 == 0 && held.view == Some(SpanView::of(state, cut)) {
            for (area, found) in &held.areas {
                assert_eq!(
                    *found,
                    crate::contract::walk_span(state, progress, *area, cut, None),
                    "the versions held for {area:?} stand"
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{shared_span_versions_at, span_versions_at};
    use crate::random_workbook::RandomWorkbook;
    use crate::{FormulaResult, WorkBudget};

    /// What every formula holds: its value and its certificate, without the identity of the
    /// state, which differs from one state to the next.
    fn results(book: &RandomWorkbook) -> Vec<String> {
        let own = format!("{:?}", book.state.workbook_instance().document);
        let names = [
            format!("document: {own}"),
            format!("domain_incarnation: {own}"),
            format!("client_session: {own}"),
        ];
        (book.state.nodes())
            .map(|node| {
                let result = book.state.result(node.anchor());
                let stamp = result.and_then(FormulaResult::stamp);
                let mut text = format!("{:?} {result:?} {stamp:?}", node.anchor());
                for name in &names {
                    text = text.replace(name.as_str(), "own");
                }
                text
            })
            .collect()
    }

    /// dc-h25d7.2: over random workbooks and edits, with rows and columns inserted and deleted,
    /// spills, circles, iteration, waves, small steps and several threads, what is held for an
    /// area is what a walk of it finds, as the recalculation goes on; and the values, the
    /// certificates and the results out of date are those of a calculation that holds nothing.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn versions_held_for_an_area_are_what_a_walk_finds() {
        let (mut held, mut asked) = (0, 0);
        GIVEN.set(0);
        PIECES_GIVEN.set(0);
        for seed in 0..12 {
            let (circles, iterating) = (seed % 4 == 1, seed % 8 == 1);
            let threads = if cfg!(target_arch = "wasm32") || seed % 4 != 0 {
                1
            } else {
                4
            };
            let mut book = RandomWorkbook::new(seed, circles, iterating);
            let mut plain = RandomWorkbook::new(seed, circles, iterating);
            for state in [&mut book.state, &mut plain.state] {
                state.set_threads(threads);
                state.set_parallel_minimum(2, 2);
            }
            let mut areas = crate::random_workbook::Draw::new(seed + 1_000_000);
            for round in 0..5 {
                if round > 0 {
                    book.edit();
                    plain.edit();
                }
                assert_eq!(
                    book.state.stale(&book.root),
                    {
                        SHARING.set(false);
                        let stale = plain.state.stale(&plain.root);
                        SHARING.set(true);
                        stale
                    },
                    "seed {seed} round {round}"
                );
                // Several threads evaluate only in a step without a limit.
                let budget = match threads {
                    1 => WorkBudget::evaluations(1 + seed as usize % 3),
                    _ => WorkBudget::UNLIMITED,
                };
                let sheets = book.sheets.clone();
                KEEP_BETWEEN_STEPS.set(true);
                book.calculate(budget, &mut |state, _, work| {
                    let (progress, requirements) = work.reads_for_test();
                    let nodes: Vec<_> = state.nodes().map(|node| node.id()).collect();
                    for _ in 0..6 {
                        let sheet = sheets[areas.below(3) as usize];
                        let area = areas.area(sheet);
                        let reader = nodes[areas.below(nodes.len() as u32) as usize];
                        assert_eq!(
                            shared_span_versions_at(
                                state,
                                progress,
                                area,
                                Some(requirements),
                                reader
                            ),
                            span_versions_at(
                                state,
                                progress,
                                area,
                                Some(requirements),
                                Some(reader)
                            ),
                            "seed {seed} round {round}"
                        );
                        asked += 1;
                    }
                    held = held.max(progress.spans.len());
                });
                KEEP_BETWEEN_STEPS.set(false);
                SHARING.set(false);
                plain.calculate(budget, &mut |_, _, _| {});
                SHARING.set(true);
                assert_eq!(results(&book), results(&plain), "seed {seed} round {round}");
            }
        }
        println!(
            "asked {asked}, given from what was held {}, most held {held}",
            GIVEN.get()
        );
        assert!(GIVEN.get() > 2_000 && held > 20);
        println!("pieces given {}", PIECES_GIVEN.get());
        assert!(PIECES_GIVEN.get() > 500);
    }

    /// dc-h25d7.2: every event of a recalculation that changes what a walk of an area finds drops the
    /// area. Random workbooks meet most of these events only when no area is held.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_event_that_changes_an_area_drops_it() {
        let mut book = RandomWorkbook::new(0, false, false);
        book.calculate(WorkBudget::UNLIMITED, &mut |_, _, _| {});
        let state = &book.state;
        let on = |sheet: usize| {
            let sheet = book.sheets[sheet];
            state
                .nodes()
                .filter(move |node| node.anchor().sheet() == sheet)
        };
        let stamped = |node: &&crate::FormulaNode| {
            state
                .results
                .of(node.id())
                .is_some_and(|result| result.stamp().is_some())
        };
        let node = on(0).find(stamped).expect("a calculated formula");
        let (changed, at) = (node.id(), node.anchor());
        let area = GridArea::new(
            at,
            crate::random_workbook::cell(at.sheet(), at.row() + 1, at.column()),
        );
        let area = area.unwrap();
        let (reader, filler) = (on(1).next().unwrap().id(), on(2).next().unwrap().id());
        let plain = state.results.of(changed).unwrap().clone();
        let with = |change: &dyn Fn(&mut crate::contract::ResultStamp)| {
            let mut result = plain.clone();
            let mut stamp = result.stamp().unwrap().clone();
            change(&mut stamp);
            result.set_stamp(stamp);
            result
        };
        let from_cache = with(&|stamp| stamp.reads.uses_boundary_cache ^= true);
        let observing = with(&|stamp| {
            stamp.reads.observations = vec![crate::contract::CachedObservation {
                external_cache: false,
                view: crate::contract::ObservationView {
                    id: 1,
                    frontier: stamp.observed.clone(),
                },
                request: calc_fml::ReadRequest::DEPENDENCY,
                region: area,
                lineage: None,
                provisional: false,
            }];
        });

        let mut progress = crate::read::Progress::new(state.nodes.len());
        let view = SpanView::of(state, None);
        let walk = |progress: &crate::read::Progress| {
            crate::contract::walk_span(state, progress, area, None, None)
        };
        // Makes sure the area is held, does `event` and compares what is given then with the walk,
        // which the event has changed.
        let mut after = |name: &str, event: &dyn Fn(&mut crate::read::Progress)| {
            shared_span_versions_at(state, &progress, area, None, reader);
            let before = walk(&progress);
            assert_eq!(
                progress.spans.get(view, area),
                Some(before),
                "{name}: held before"
            );
            event(&mut progress);
            let now = walk(&progress);
            assert_ne!(now, before, "{name}: changes the area");
            let given = progress.spans.get(view, area);
            assert!(
                given.is_none_or(|given| given == now),
                "{name}: what is held stands"
            );
            let found = crate::contract::observation_ancestry_at(state, &progress, area);
            assert_eq!(found.is_empty(), !now.observed, "{name}: observations");
        };
        after("another formula's result fills the area", &|progress| {
            progress.set_footprint(filler, Some(area));
        });
        after("it fills it no more", &|progress| {
            progress.set_footprint(filler, None)
        });
        after("a formula is scheduled and given a result", &|progress| {
            progress.schedule(changed);
            progress.stage(changed, from_cache.clone());
        });
        after("a formula is given a second result", &|progress| {
            progress.stage(changed, plain.clone());
        });
        after("the second result holds an observation", &|progress| {
            progress.stage(changed, observing.clone());
        });
        after("a formula leaves the recalculation", &|progress| {
            progress.exclude(changed)
        });
        after("a formula is scheduled", &|progress| {
            progress.schedule(changed)
        });

        // An area whose formulas hold an observation is held too, and gives the observations.
        progress.stage(changed, observing.clone());
        shared_span_versions_at(state, &progress, area, None, reader);
        assert!(
            progress
                .spans
                .get(view, area)
                .is_some_and(|held| held.observed)
        );
        let found = crate::contract::observation_ancestry_at(state, &progress, area);
        assert_eq!(found.len(), 1);
    }
}
