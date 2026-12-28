use super::*;

use crate::blocks::Kind;
use crate::clock::Turn;
use crate::memories::NewMemory;
use calc_skin::{Batch, Change, ModelChange, OperandSpan, Stamp};
use dna_kit::{Invocation, Seam};
use serde::de::DeserializeOwned;

#[derive(Serialize, Deserialize)]
pub(super) struct Rewire {
    pub at: Key,
    pub expected_old: String,
    pub occurrence: OperandSpan,
    pub with: String,
    pub stamp: Stamp,
}

fn args<T: DeserializeOwned>(invocation: &Invocation) -> Result<T, String> {
    serde_json::from_value(invocation.args.clone()).map_err(|_| "Choose a map item first.".into())
}

/// The block that a command is for: the one it names, else the chosen one.
fn chosen(session: Session, invocation: &Invocation) -> Result<Key, String> {
    if invocation.args.is_null() { session.active().ok_or_else(|| "Select a block first.".into()) } else { args(invocation) }
}

fn depth(session: Session, state: MapState) -> Result<Scope, String> {
    let active = session.active().ok_or("Select a block first.")?;
    // The chosen block, when it has more in it.
    let chosen = state.studio.picture().and_then(|picture| {
        let block = &picture.blocks[picture.block_at(active)?];
        Some(match block.kind {
            Kind::Sheet => Scope::Sheet(Sheet(active.0, active.1)),
            Kind::Region | Kind::Table => Scope::Block(block.area),
            _ => return None,
        })
    });
    if let Some(scope) = chosen {
        return Ok(scope);
    }
    Ok(match state.scope(session) {
        Scope::Book => Scope::Sheet(Sheet(active.0, active.1)),
        Scope::Sheet(_) | Scope::Block(_) => match session.selection().map(|selection| selection.target) {
            Some(SourceRef::Cells { areas, .. }) if areas.len() == 1 && areas[0].0 != areas[0].1 => Scope::Block(areas[0]),
            _ => return Err("This block has nothing more in it. Show it in the grid to see its cells.".into()),
        },
    })
}

pub(super) fn back(session: Session, state: MapState) -> bool {
    if session.view().0 != ID {
        return false;
    }
    if state.rewire.get_untracked().is_some() {
        state.rewire.set(None);
        return true;
    }
    let scope = match state.scope(session) {
        Scope::Book => return false,
        Scope::Sheet(_) => Scope::Book,
        Scope::Block(area) => Scope::Sheet(Sheet(area.0.0, area.0.1)),
    };
    state.set_scope(session, scope);
    true
}

pub(super) fn install(id: &dna_kit::view::Scope, session: Session, state: MapState) -> Vec<ViewCommand> {
    let studio = state.studio;
    vec![
        ViewCommand::new(id, "map.new", "Add a block", &["N"], move |_| {
            add::focus(state);
            Ok(())
        })
        .when("mode:ready")
        .when("writable"),
        ViewCommand::new(id, "map.add", "Add the typed block", &[], move |invocation| {
            add::add(session, state, &args::<String>(invocation)?)
        })
        .args(dna_kit::commands::Args::Any)
        .when("writable"),
        ViewCommand::new(id, "map.define", "Add a block for a name", &[], move |invocation| {
            let name: String = args(invocation)?;
            state.editing.set(None);
            state.line.set(format!("{name} = "));
            add::focus(state);
            Ok(())
        })
        .args(dna_kit::commands::Args::Any)
        .when("writable"),
        ViewCommand::new(id, "map.edit", "Change block", &["F2"], move |_| add::edit(session, state))
            .when("mode:ready")
            .when("writable"),
        ViewCommand::new(id, "map.remove", "Remove block", &["Delete"], move |_| add::remove(session, state))
            .when("mode:ready")
            .when("writable"),
        ViewCommand::new(id, "map.open", "Open map scope", &[], move |invocation| {
            let scope: Scope = args(invocation)?;
            if let Some(sheet) = scope.sheet() {
                let entry = session
                    .summary()
                    .and_then(|summary| {
                        summary
                            .sheets
                            .into_iter()
                            .find(|entry| entry.sheet == sheet && entry.worksheet)
                    })
                    .ok_or("The worksheet is unavailable.")?;
                match scope {
                    Scope::Sheet(sheet)
                        if entry.visible
                            && session.active().is_none_or(|at| Sheet(at.0, at.1) != sheet) =>
                    {
                        session.navigate(Target::Source(SourceRef::Sheet(sheet)))
                    }
                    Scope::Block(area) if entry.visible => {
                        if area.area().is_none() {
                            return Err("The block is outside the worksheet.".into());
                        }
                        session.navigate(Target::Source(area_source(area)));
                    }
                    _ => {}
                }
            }
            state.set_scope(session, scope);
            Ok(())
        })
            .args(dna_kit::commands::Args::Any),
        ViewCommand::new(
            id,
            "map.select",
            "Select a block or a cell",
            &[],
            move |invocation| {
                // One cell, or the cells of a block.
                if let Ok(area) = args::<Area>(invocation) {
                    session.navigate(Target::Source(area_source(area)));
                } else {
                    session.select_cell(args(invocation)?);
                }
                Ok(())
            },
        )
            .args(dna_kit::commands::Args::Any),
        ViewCommand::new(
            id,
            "map.drill",
            "Drill into map",
            &["Enter", "+"],
            move |_| {
                state.set_scope(session, depth(session, state)?);
                Ok(())
            },
        )
        .when("mode:ready"),
        ViewCommand::new(id, "map.back", "Zoom out of map", &["-"], move |_| {
            back(session, state);
            Ok(())
        })
        .when("mode:ready"),
        ViewCommand::new(
            id,
            "map.connections",
            "Show connections list",
            &[],
            move |_| {
                state.listing.update(|visible| *visible = !*visible);
                Ok(())
            },
        ),
        ViewCommand::new(
            id,
            "map.companion",
            "Grid companion",
            &["Ctrl+Alt+0", "Alt+Shift+0"],
            move |_| {
                state.companion.update(|visible| *visible = !*visible);
                Ok(())
            },
        ),
        ViewCommand::new(id, "map.time", "Add time", &[], move |_| clock::add_time(session, studio, || {})).when("writable"),
        ViewCommand::new(id, "map.run", "Run or pause the clock", &["R"], move |_| clock::turn(session, studio, Turn::Run))
            .when("mode:ready")
            .when("writable"),
        ViewCommand::new(id, "map.step", "Step the clock", &["S"], move |_| clock::turn(session, studio, Turn::Step))
            .when("mode:ready")
            .when("writable"),
        ViewCommand::new(id, "map.restart", "Clock back to the start", &["0"], move |_| clock::turn(session, studio, Turn::Start))
            .when("mode:ready")
            .when("writable"),
        ViewCommand::new(id, "map.turn", "Set the clock", &[], move |invocation| clock::turn(session, studio, args(invocation)?))
            .args(dna_kit::commands::Args::Any)
            .when("writable"),
        ViewCommand::new(id, "map.add-memory", "Add a stock or a memory", &[], move |invocation| {
            memories::add_memory(session, state, args::<NewMemory>(invocation)?)
        })
        .args(dna_kit::commands::Args::Any)
        .when("writable"),
        ViewCommand::new(id, "map.remember", "Make the block remember", &["M"], move |invocation| {
            memories::remember(session, studio, chosen(session, invocation)?)
        })
        .args(dna_kit::commands::Args::Any)
        .when("mode:ready")
        .when("writable"),
        ViewCommand::new(id, "map.forget", "Make the block forget", &[], move |invocation| {
            memories::forget(session, studio, chosen(session, invocation)?)
        })
        .args(dna_kit::commands::Args::Any)
        .when("writable"),
        ViewCommand::new(id, "map.iterate", "Repeat circles until they settle", &[], move |_| clock::iterate(session)).when("writable"),
        ViewCommand::new(id, "map.connect", "Draw a wire", &[], move |invocation| {
            let (from, to) = args(invocation)?;
            add::connect(state, from, to)
        })
        .args(dna_kit::commands::Args::Any)
        .when("writable"),
        ViewCommand::new(id, "map.example", "Start from a model", &[], move |invocation| {
            examples::example(session, state, &args::<String>(invocation)?)
        })
        .args(dna_kit::commands::Args::Any)
        .when("writable"),
        ViewCommand::new(id, "map.probe", "Put the block on the scope", &["O"], move |invocation| {
            studio::probe(studio, chosen(session, invocation)?)
        })
        .args(dna_kit::commands::Args::Any)
        .when("mode:ready"),
        ViewCommand::new(id, "map.scope", "Show or hide the scope", &[], move |_| {
            studio.scope.update(|shown| *shown = !*shown);
            Ok(())
        }),
        ViewCommand::new(id, "map.keep-recording", "Keep the recording on a worksheet", &[], move |_| keep::keep(session, studio)).when("writable"),
        ViewCommand::new(id, "map.zoom", "Size of the model on the canvas", &[], move |invocation| {
            canvas::zoom(state, &args::<String>(invocation)?);
            Ok(())
        })
        .args(dna_kit::commands::Args::Any),
        ViewCommand::new(id, "map.keep-places", "Keep where the blocks are", &[], move |_| places::keep(session, studio)).when("writable"),
        ViewCommand::new(id, "map.tidy", "Tidy up the blocks", &[], move |_| {
            studio.moved.set(Default::default());
            places::keep(session, studio)
        })
        .when("writable"),
        ViewCommand::new(id, "map.rewire",
            "Choose formula operand",
            &["W"],
            move |_| {
                let stamp = session.stamp().ok_or("Open a workbook first.")?;
                let at = session.active().ok_or("Select a formula cell first.")?;
                let single = session.selection().is_some_and(|selection| {
                    matches!(selection.target, SourceRef::Cells { areas, .. } if areas.as_slice() == [Area(at, at)])
                });
                if !single {
                    return Err("Select one formula cell to rewire.".into());
                }
                if session.active_entry().is_none_or(|entry| !entry.formula) {
                    return Err("Select one formula cell to rewire.".into());
                }
                state.rewire.update(|current| {
                    let next = Some((stamp.workbook, at));
                    *current = if *current == next { None } else { next };
                });
                Ok(())
            },
        )
        .when("mode:ready")
        .when("writable"),
        ViewCommand::new(
            id,
            "map.replace",
            "Preview port rewire",
            &[],
            move |invocation| {
                let edit: Rewire = args(invocation)?;
                if !matches!(session.seam(), Seam::Idle) {
                    return Err("Finish the change in progress first.".into());
                }
                if session.active() != Some(edit.at) || !state.editing_wire(session, edit.at) {
                    return Err("Select the formula and choose a reference first.".into());
                }
                session.submit_for_review(Batch {
                    id: String::new(),
                    workbook: Some(edit.stamp.workbook),
                    base: Some(edit.stamp.model),
                    expects: vec![cell_source(edit.at)],
                    selection_seq: None,
                    label: Some("Rewire one formula reference".into()),
                    changes: vec![Change::Model(ModelChange::ReplaceReference {
                        at: edit.at,
                        expected_old: edit.expected_old,
                        occurrence: edit.occurrence,
                        with: edit.with,
                    })],
                });
                Ok(())
            },
        )
            .args(dna_kit::commands::Args::Any)
        .when("mode:ready")
        .when("writable"),
    ]
}
