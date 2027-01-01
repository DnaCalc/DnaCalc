use super::*;
use author::{Entry, Place, Then};
use calc_skin::{Batch, Change, ModelChange, PresentationChange, RowSort};
use dna_kit::commands::CommandId;
use dna_kit::Invocation;
use serde::de::DeserializeOwned;

/// What follows when a Markdown cell's text is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum AfterText {
    /// The person went elsewhere with the pointer: the cell stays open.
    Open,
    Stay,
    Next,
    Insert,
}

/// These act on what is open now. Every other command waits for a change that is on its way, so keys may be typed
/// as fast as a person likes.
const AT_ONCE: &[&str] = &[
    "notebook.author", "notebook.author-next", "notebook.author-insert", "notebook.author-columns", "notebook.cancel-formula",
    "notebook.cancel-function", "notebook.cancel-prose", "notebook.save-prose", "notebook.complete", "notebook.evaluate-part",
    "notebook.anchor-reference", "notebook.rows-page", "notebook.rows-limit", "notebook.rows-sort", "notebook.help",
    "notebook.insert-reference", "notebook.draft",
];

/// A person waits for these answers, and they may cover all of the workbook.
pub(super) const SURVEY: calc_skin::Budget = calc_skin::Budget {
    cells: 2_000_000,
    nodes: 32_768,
    edges: 2_000_000,
    bytes: 4 * 1024 * 1024,
    millis: 5_000,
};

pub(super) fn install(id: &dna_kit::view::Scope, state: State) -> Vec<ViewCommand> {
    let command = |id_str, label, chords, run: fn(State, &Invocation) -> Result<(), String>| {
        ViewCommand::new(id, id_str, label, chords, move |action| {
            let action = action.clone();
            let act = move || {
                if id_str != "notebook.delete-key" {
                    state
                        .workspace
                        .update_value(|workspace| workspace.delete_armed = None);
                }
                run(state, &action)
            };
            if AT_ONCE.contains(&id_str) { act() } else { state.in_turn(act) }
        })
            .args(dna_kit::commands::Args::Any)
    };
    vec![
        command("notebook.inserter", "Insert a block", &["/"], |state, action| {
            blocks::choose(state, if action.args.is_null() { None } else { Some(argument(action)?) })
        }).when("mode:notebook-command && writable"),
        command(panel::TOGGLE, "Show or hide keys and help", &["H"], |state, _| {
            panel::toggle(state.session);
            Ok(())
        }),
        command("notebook.add-control", "Add linked input", &[], |state, action| {
            let (label, address, control) = argument(action)?;
            blocks::add_control(state, label, address, control)
        }).when("mode:notebook-command && writable"),
        command("notebook.set-control", "Change linked input", &[], |state, action| {
            let (id, value) = argument(action)?;
            blocks::enter(state, id, value)
        }).when("mode:notebook-command && writable"),
        command("notebook.add-chart", "Add linked chart", &[], |state, action| {
            blocks::add_chart(state, argument(action)?)
        }).when("mode:notebook-command && writable"),
        command("notebook.chart-sheet", "Choose chart worksheet", &[], |state, action| {
            blocks::choose_chart_sheet(state, argument(action)?)
        }).when("mode:notebook-command && writable"),
        command(
            "notebook.move-obstruction",
            "Review spill obstruction move",
            &[],
            |state, action| {
                let (anchor, from, to) = argument(action)?;
                spill::review_move(state, anchor, from, to)
            },
        ).when("mode:notebook-command && writable"),
        command(
            "notebook.move-lane",
            "Review spill lane move",
            &[],
            |state, action| {
                let (anchor, to) = argument(action)?;
                spill::review_move(state, anchor, anchor, to)
            },
        ).when("mode:notebook-command && writable"),
        command(
            "notebook.link",
            "Start with selected cells",
            &[],
            |state, _| state.link(),
        )
        .when("writable"),
        command("notebook.new-formula", "New formula", &[], |state, action| {
            match after(action)? {
                None => state.author.open(state),
                Some(place) => state.author.open_at(state, place),
            }
        })
        .when("mode:notebook-command && writable"),
        command(
            "notebook.author-columns",
            "Set array lane width",
            &[],
            |state, action| state.author.columns(state, argument(action)?),
        )
        .when("mode:notebook-command && writable"),
        command("notebook.author", "Run the new cell", &[], |state, action| {
            state.author.submit(state, argument(action)?, Then::Stay)
        })
        .when("mode:notebook-command && writable"),
        command("notebook.author-next", "Run the new cell and go to the next", &[], |state, action| {
            state.author.submit(state, argument(action)?, Then::Next)
        })
        .when("mode:notebook-command && writable"),
        command("notebook.author-insert", "Run the new cell and add another", &[], |state, action| {
            state.author.submit(state, argument(action)?, Then::Insert)
        })
        .when("mode:notebook-command && writable"),
        command("notebook.insert-reference", "Insert a cell into the open formula", &[], |state, action| {
            state.insert_reference(argument(action)?)
        })
        .when("writable"),
        command("notebook.name-output", "Name formula output", &[], |state, action| {
            names::name_output(state, argument(action)?)
        })
        .when("mode:notebook-command && writable"),
        command("notebook.name-whole", "Let the name stand for the whole list", &[], |state, action| {
            names::name_whole(state, argument(action)?)
        })
        .when("writable"),
        command("notebook.new-function", "New function", &[], |state, _| {
            state.function_form.set(state.session.stamp().map(|stamp| stamp.workbook));
            Ok(())
        })
        .when("mode:notebook-command && writable"),
        command("notebook.cancel-function", "Cancel new function", &[], |state, _| {
            state.function_form.set(None);
            Ok(())
        }),
        command("notebook.author-lambda", "Define function", &[], |state, action| {
            let (name, formula) = argument(action)?;
            names::define_lambda(state, name, formula, None, || {})
        })
        .when("mode:notebook-command && writable"),
        command("notebook.cancel-formula", "Leave the new cell", &[], |state, _| {
            state.author.leave(state)
        }),
        command("notebook.blank", "Blank notebook", &[], |state, _| {
            let snapshot = state.snapshot()?;
            state.submit(&snapshot, &snapshot.chain, vec![], "Start blank notebook")
        })
        .when("writable"),
        command(
            "notebook.draft",
            "Draft from workbook structure",
            &[],
            |state, _| state.read_draft(),
        ),
        command("notebook.keep", "Keep notebook draft", &[], |state, _| {
            state.keep()
        })
        .when("writable"),
        command(
            "notebook.focus",
            "Focus notebook cell",
            &[],
            |state, action| {
                state.choose(argument(action)?)
            },
        ),
        command(
            "notebook.next",
            "Next cell",
            &["ArrowDown", "J"],
            |state, _| state.step(1),
        )
        .when("mode:notebook-command"),
        command(
            "notebook.previous",
            "Previous cell",
            &["ArrowUp", "K"],
            |state, _| state.step(-1),
        )
        .when("mode:notebook-command"),
        command(
            "notebook.edit",
            "Edit cell",
            &["Enter", "F2"],
            |state, _| state.edit(),
        )
        .when("mode:notebook-command && writable"),
        command("notebook.run", "Run cell", &["Ctrl+Enter"], |state, action| {
            if !action.args.is_null() {
                state.choose(argument(action)?)?;
            }
            state.run(Then::Stay)
        })
        .when("writable"),
        command("notebook.complete", "Show formula completions", &["Ctrl+Space"], |state, _| {
            let assist = state.formula_editor.get_value().ok_or("Open a Notebook formula.")?;
            assist.open_completion();
            Ok(())
        }).when("editing && writable"),
        command("notebook.evaluate-part", "Evaluate formula selection", &["F9"], |state, _| {
            let assist = state.formula_editor.get_value().ok_or("Open a Notebook formula.")?;
            assist.evaluate_selection();
            Ok(())
        }).when("editing && writable"),
        command("notebook.anchor-reference", "Cycle reference anchors", &["F4"], |state, _| {
            let draft = state.session.edit().ok_or("Edit a formula first.")?;
            let editor = state.formula_editor.get_value();
            let (start, end) = editor.map_or_else(|| {
                let end = draft.text.encode_utf16().count();
                (end, end)
            }, |editor| editor.selection());
            if let Some((text, start, end)) = dna_formula_ui::editor::cycle_anchors(&draft.text, start, end) {
                if let Some(editor) = editor {
                    editor.place(text, end);
                    if let Some(field) = editor.field.get_untracked() {
                        let _ = field.set_selection_range(start as u32, end as u32);
                    }
                } else {
                    state.session.edit_text(text);
                }
            }
            Ok(())
        }).when("editing && writable"),
        command(
            "notebook.run-next",
            "Run cell and go to the next",
            &["Shift+Enter"],
            |state, _| state.run(Then::Next),
        )
        .when("writable"),
        command(
            "notebook.run-insert",
            "Run cell and insert below",
            &["Alt+Enter"],
            |state, _| state.run(Then::Insert),
        ).when("writable"),
        command("notebook.undo", "Undo", &["Z"], |state, _| {
            state.session.command("edit.undo").map_err(|_| state.session.notice())
        })
            .when("mode:notebook-command && writable"),
        command("notebook.redo", "Redo", &["Shift+Z"], |state, _| {
            state.session.command("edit.redo").map_err(|_| state.session.notice())
        })
            .when("mode:notebook-command && writable"),
        command("notebook.first", "First cell", &["Home", "Ctrl+Home"], |state, _| state.step(isize::MIN))
            .when("mode:notebook-command"),
        command("notebook.last", "Last cell", &["End", "Ctrl+End"], |state, _| state.step(isize::MAX))
            .when("mode:notebook-command"),
        command(
            "notebook.run-all",
            "Run all edited cells",
            &[],
            |state, _| state.run_all(),
        )
        .when("mode:notebook-command && writable"),
        command(
            "notebook.tree",
            "Show or hide formula parts",
            &[],
            |state, action| {
                let snapshot = state.snapshot()?;
                let id = if action.args.is_null() {
                    state.current(&snapshot)?.id
                } else {
                    argument(action)?
                };
                let open = (snapshot.part.stamp.workbook, id);
                state
                    .tree
                    .update(|selection| *selection = (*selection != Some(open)).then_some(open));
                Ok(())
            },
        ),
        command("notebook.revert", "Revert cell", &[], |state, action| {
            let snapshot = state.snapshot()?;
            let id = if action.args.is_null() {
                state.current(&snapshot)?.id
            } else {
                argument(action)?
            };
            if let Some(at) = snapshot.source(id).and_then(first_cell) {
                state.session.revert_held(at);
            }
            Ok(())
        }),
        command(
            "notebook.fold",
            "Fold or unfold output",
            &["O"],
            |state, _| state.change_item("Fold notebook output", |item| item.folded = !item.folded),
        )
        .when("mode:notebook-command && writable"),
        command(
            "notebook.lines",
            "Toggle line numbers",
            &["L"],
            |state, _| {
                state.change_item("Toggle notebook line numbers", |item| {
                    item.line_numbers = !item.line_numbers
                })
            },
        )
        .when("mode:notebook-command && writable"),
        command(
            "notebook.layout",
            "Switch Vertical or Pipeline layout",
            &["Alt+P"],
            |state, _| {
                let snapshot = state.snapshot()?;
                let mut chain = snapshot.chain.clone();
                chain.layout = if chain.layout == Layout::Vertical {
                    Layout::Pipeline
                } else {
                    Layout::Vertical
                };
                state.submit(&snapshot, &chain, vec![], "Switch notebook layout")
            },
        )
        .when("writable"),
        command(
            "notebook.show-sheet",
            "Show or hide the Notebook's worksheet",
            &[],
            |state, action| home::show(state, if action.args.is_null() { None } else { Some(argument(action)?) }),
        )
        .when("writable"),
        command(
            "notebook.move-up",
            "Move cell up",
            &["Alt+ArrowUp"],
            |state, _| state.move_item(-1),
        )
        .when("mode:notebook-command && writable"),
        command(
            "notebook.move-down",
            "Move cell down",
            &["Alt+ArrowDown"],
            |state, _| state.move_item(1),
        )
        .when("mode:notebook-command && writable"),
        command(
            "notebook.insert-above",
            "Insert cell above",
            &["A"],
            |state, _| state.insert_slot(false),
        ).when("mode:notebook-command && writable"),
        command(
            "notebook.insert-below",
            "Insert cell below",
            &["B"],
            |state, _| state.insert_slot(true),
        ).when("mode:notebook-command && writable"),
        command(
            "notebook.prose-above",
            "Insert Markdown above",
            &[],
            |state, _| state.insert_prose(Some(false), None),
        )
        .when("mode:notebook-command && writable"),
        command(
            "notebook.prose-below",
            "Insert Markdown below",
            &[],
            |state, action| state.insert_prose(None, after(action)?),
        )
        .when("mode:notebook-command && writable"),
        command(
            "notebook.delete-key",
            "Delete cell (press D twice)",
            &["D"],
            |state, _| {
                let snapshot = state.snapshot()?;
                let item = (snapshot.part.stamp.workbook, state.current(&snapshot)?.id);
                let armed = state
                    .workspace
                    .try_update_value(|workspace| workspace.delete_armed.replace(item))
                    .flatten();
                if armed == Some(item) {
                    state.delete(true)
                } else {
                    Ok(())
                }
            },
        )
        .when("mode:notebook-command && writable"),
        command("notebook.delete", "Delete cell", &[], |state, _| {
            state.delete(true)
        })
        .when("mode:notebook-command && writable"),
        command("notebook.copy", "Copy cell", &["C"], |state, _| {
            state.copy(false)
        })
        .when("mode:notebook-command"),
        command("notebook.cut", "Cut cell", &["X"], |state, _| {
            state.copy(true)
        })
        .when("mode:notebook-command && writable"),
        command("notebook.paste", "Paste cell below", &["V"], |state, _| {
            state.paste(true)
        })
        .when("mode:notebook-command && writable"),
        command("notebook.paste-above", "Paste cell above", &["Shift+V"], |state, _| {
            state.paste(false)
        })
        .when("mode:notebook-command && writable"),
        command(
            "notebook.markdown",
            "Convert cell to Markdown",
            &["M"],
            |state, _| state.to_prose(),
        )
        .when("mode:notebook-command && writable"),
        command(
            "notebook.code",
            "Convert cell to formula",
            &["Y"],
            |state, _| state.to_formula(),
        )
        .when("mode:notebook-command && writable"),
        command(
            "notebook.save-prose",
            "Save Markdown",
            &[],
            |state, action| {
                let (id, markdown, after) = argument(action)?;
                state.save_prose(id, markdown, after)
            },
        )
        .when("writable"),
        command(
            "notebook.cancel-prose",
            "Cancel Markdown edit",
            &[],
            |state, _| {
                state.prose_editor.set(None);
                stage::focus_chain();
                Ok(())
            },
        ),
        command(
            "notebook.jump",
            "Go to an inline value source",
            &[],
            |state, action| {
                let address = argument(action)?;
                state.session.go_to(address);
                Ok(())
            },
        ),
        command("notebook.follow-source", "Go to workbook source", &[], |state, action| {
            let source: SourceRef = argument(action)?;
            let snapshot = state.snapshot()?;
            if let Some(item) = snapshot.chain.cells.iter().find(|item| snapshot.source(item.id) == Some(&source)) {
                state.select(snapshot.part.stamp, item.id, Some(&source));
                stage::reveal(item.id);
            } else {
                state.session.navigate(Target::Source(source));
            }
            Ok(())
        }),
        command(
            "notebook.rows-page",
            "Show another page of rows",
            &[],
            |state, action| {
                let (id, offset) = argument(action)?;
                state.change_rows(id, |rows| rows.offset = offset)
            },
        ),
        command(
            "notebook.rows-limit",
            "Change rows per page",
            &[],
            |state, action| {
                let id = argument(action)?;
                state.change_rows(id, |rows| {
                    rows.offset = 0;
                    rows.limit = if rows.limit == 20 { 200 } else { 20 };
                })
            },
        ),
        command(
            "notebook.rows-sort",
            "Sort the displayed rows",
            &[],
            |state, action| {
                let (id, column) = argument(action)?;
                state.change_rows(id, |rows| {
                    rows.offset = 0;
                    let descending = rows
                        .sort
                        .is_some_and(|sort| sort.column == column && !sort.descending);
                    rows.sort = Some(RowSort { column, descending });
                })
            },
        ),
        command(
            "notebook.reveal",
            "Reveal cell in Classic",
            &[],
            |state, action| {
                let id = argument(action)?;
                let snapshot = state.snapshot()?;
                let source = snapshot
                    .source(id)
                    .ok_or("This item has no worksheet source.")?;
                home::reveal(state, source.clone())
            },
        ),
    ]
}

pub(super) fn invoke<T: Serialize>(session: Session, command: &'static str, args: T) {
    if let Ok(args) = serde_json::to_value(args) {
        let _ = session.run(&Invocation {
            command: CommandId::new(command),
            args,
        });
    }
}

fn argument<T: DeserializeOwned>(action: &Invocation) -> Result<T, String> {
    serde_json::from_value(action.args.clone()).map_err(|error| error.to_string())
}

/// Where a new cell was asked for: after the cell in the argument, or before all of them.
fn after(action: &Invocation) -> Result<Option<Place>, String> {
    #[derive(serde::Deserialize)]
    struct After { after: Option<AnchorId> }
    if action.args.is_null() {
        return Ok(None);
    }
    let After { after } = argument(action)?;
    Ok(Some(after.map_or(Place::Top, Place::After)))
}

impl State {
    pub(super) fn choose(self, id: AnchorId) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        if !snapshot.chain.cells.iter().any(|item| item.id == id) {
            return Err("This cell has been removed from the Notebook.".into());
        }
        self.select(snapshot.part.stamp, id, snapshot.source(id));
        Ok(())
    }

    fn current(self, snapshot: &Snapshot) -> Result<Item, String> {
        self.selected(snapshot)
            .and_then(|position| snapshot.chain.cells.get(position))
            .cloned()
            .ok_or_else(|| "Choose a Notebook cell first.".into())
    }

    fn submit(
        self,
        snapshot: &Snapshot,
        chain: &Chain,
        changes: Vec<Change>,
        label: &str,
    ) -> Result<(), String> {
        let batch = self.prepare_batch(snapshot, chain, changes, label)?;
        self.send(batch, |_| {});
        Ok(())
    }

    pub(super) fn prepare_batch(
        self,
        snapshot: &Snapshot,
        chain: &Chain,
        mut changes: Vec<Change>,
        label: &str,
    ) -> Result<Batch, String> {
        if !matches!(self.session.seam(), Seam::Idle) {
            return Err("Finish the change in progress first.".into());
        }
        let body = serde_json::to_value(chain).map_err(|error| error.to_string())?;
        let doc = if let Some(doc) = snapshot.doc {
            PresentationChange::PatchDoc {
                doc,
                expect_view_rev: snapshot.part.stamp.view,
                body,
            }
        } else {
            let id = snapshot.next_id()?;
            PresentationChange::CreateDoc {
                doc: DocId(id),
                expect_view_rev: Some(snapshot.part.stamp.view),
                view: ViewId(ID.into()),
                sheet: None,
                schema: SCHEMA,
                body,
            }
        };
        changes.push(Change::Presentation(doc));
        let stamp = snapshot.part.stamp;
        Ok(Batch {
            id: String::new(),
            workbook: Some(stamp.workbook),
            base: Some(stamp.model),
            expects: vec![],
            selection_seq: None,
            label: Some(label.into()),
            changes,
        })
    }

    /// Puts the selected cells and what they read directly into the Notebook.
    fn link(self) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let selection = self
            .session
            .selection()
            .ok_or("Select a worksheet cell first.")?;
        let chosen = draft::chosen(&selection.target)?;
        self.ask(
            Some(chosen),
            move |answer| {
                if self.session.stamp().is_none_or(|stamp| stamp.workbook != snapshot.part.stamp.workbook) {
                    return;
                }
                let linked = answer.and_then(|(draft, _)| self.link_rows(draft));
                if let Err(reason) = linked {
                    self.session.refuse(calc_skin::Refusal::Invalid { reason });
                }
            },
        );
        Ok(())
    }

    /// Adds the rows the Notebook does not have yet, and moves to the chosen one.
    fn link_rows(self, draft: draft::Draft) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let held = |row: &draft::Row| {
            snapshot.chain.cells.iter().find(|item| {
                snapshot.anchor(item.id).is_some_and(|anchor| {
                    anchor.source.as_ref() == Some(&row.source)
                        || row.input
                            && matches!(item.kind, Kind::Formula | Kind::Table { .. })
                            && anchor.area.is_some_and(|area| draft::contains(area, row.area))
                })
            })
        };
        let first = draft.rows.iter().find(|row| !row.input);
        let present = first.and_then(held).map(|item| (item.id, item.kind.clone()));
        let rows: Vec<_> = draft.rows.iter().filter(|row| held(row).is_none()).cloned().collect();
        let book = snapshot.part.stamp.workbook;
        self.linked.set((!draft.notes.is_empty()).then(|| (book, draft.notes.clone())));
        if rows.is_empty() {
            if let Some((id, _)) = present {
                self.select(snapshot.part.stamp, id, snapshot.source(id));
                stage::reveal(id);
            }
            return Ok(());
        }
        let (batch, ids) = self.prepare_rows(&snapshot, &rows, "Link worksheet cells")?;
        let shown = present.map(|(id, _)| id).or_else(|| {
            rows.iter().zip(&ids).find(|(row, _)| !row.input).map(|(_, id)| *id)
        });
        self.item.set(shown.map(|id| (book, id)));
        self.author.close();
        self.send(batch, |_| {});
        Ok(())
    }

    /// Reads the workbook's formulas for a draft. Nothing is saved until it is kept.
    fn read_draft(self) -> Result<(), String> {
        let book = self.session.stamp().ok_or("Open a workbook first.")?.workbook;
        self.draft.set(Some((book, Drafting::Reading)));
        self.ask(None, move |answer| {
            let drafting = match answer {
                Ok((draft, model)) => Drafting::Read(model, draft),
                Err(reason) => Drafting::Refused(reason),
            };
            self.draft.set(Some((book, drafting)));
        });
        Ok(())
    }

    /// Asks what the chosen sources read, or, with none chosen, all of the workbook's tables
    /// and formulas. Tables and names are missing from a link when the workbook is too large.
    fn ask(
        self,
        chosen: Option<Vec<draft::Seed>>,
        done: impl FnOnce(Result<(draft::Draft, calc_skin::Revision), String>) + 'static,
    ) {
        let turn = self.workspace.try_update_value(|workspace| {
            workspace.asked += 1;
            workspace.asked
        });
        let current = move || self.workspace.try_with_value(|workspace| workspace.asked) == turn;
        let of = query::StructureOf { scope: SourceRef::Workbook };
        self.session.ask_once_with_budget(of, SURVEY, move |answer| {
            if !current() {
                return;
            }
            let (structure, model, refused) = match answer {
                Ok(answer) => (draft::body(answer.body), Some(answer.stamp.model), None),
                Err(refusal) => (None, None, Some(dna_kit::refusal_text(refusal))),
            };
            let whole_book = chosen.is_none();
            let seeds = match (chosen, &structure) {
                (Some(chosen), _) => chosen,
                (None, Some(structure)) => draft::seeds(structure),
                (None, None) => {
                    return done(Err(refused.unwrap_or_else(|| "The workbook's formulas are not available.".into())));
                }
            };
            let Some(model) = model.or_else(|| self.session.stamp().map(|stamp| stamp.model)) else {
                return done(Err("Open a workbook first.".into()));
            };
            let questions = draft::questions(&seeds, false);
            self.ask_reads(questions.into_iter(), draft::Reads::default(), Box::new(move |reads| {
                let finish = move |seeds: Vec<draft::Seed>, reads: draft::Reads| {
                    if current() {
                        done(Ok((draft::draft(&seeds, structure.as_ref(), &reads, whole_book), model)));
                    }
                };
                if !reads.refused {
                    return finish(seeds, reads);
                }
                // Too much to follow at once: the first cell of each range tells most of it.
                let questions = draft::questions(&seeds, true);
                let reads = draft::Reads { first_cells_only: true, ..draft::Reads::default() };
                self.ask_reads(questions.into_iter(), reads, Box::new(move |reads| finish(seeds, reads)));
            }));
        });
    }

    /// Asks one worksheet after another, so a workbook with many sheets does not queue them all.
    fn ask_reads(
        self,
        mut questions: std::vec::IntoIter<query::Deps>,
        mut reads: draft::Reads,
        done: Box<dyn FnOnce(draft::Reads)>,
    ) {
        let Some(question) = questions.next() else {
            return done(reads);
        };
        self.session.ask_once_with_budget(question, SURVEY, move |answer| {
            match answer.ok().and_then(|answer| draft::body(answer.body)) {
                Some(graph) => reads.graphs.push(graph),
                None => reads.refused = true,
            }
            self.ask_reads(questions, reads, done);
        });
    }

    fn keep(self) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        if !snapshot.chain.cells.is_empty() {
            return Err("This Notebook already has cells.".into());
        }
        let stamp = snapshot.part.stamp;
        let draft = match self.draft.get_untracked() {
            Some((book, Drafting::Read(model, draft))) if book == stamp.workbook => {
                if self.session.stamp().is_some_and(|stamp| stamp.model != model) {
                    self.read_draft()?;
                    return Err("The workbook changed, so the draft was read again. Check it, then keep it.".into());
                }
                draft
            }
            _ => return Err("Draft the Notebook first.".into()),
        };
        if draft.rows.is_empty() {
            return Err("There is nothing to keep yet.".into());
        }
        let (batch, ids) = self.prepare_rows(&snapshot, &draft.rows, "Keep workbook structure draft")?;
        self.linked.set((!draft.notes.is_empty()).then_some((stamp.workbook, draft.notes)));
        self.item.set(ids.first().map(|id| (stamp.workbook, *id)));
        self.author.close();
        self.send(batch, move |_| self.draft.set(None));
        Ok(())
    }

    /// One change that adds the rows after the selected cell, each bound to its source.
    fn prepare_rows(
        self,
        snapshot: &Snapshot,
        rows: &[draft::Row],
        label: &str,
    ) -> Result<(Batch, Vec<AnchorId>), String> {
        let mut chain = snapshot.chain.clone();
        let at = self.selected(snapshot).map_or(0, |index| index + 1);
        let mut next = snapshot.next_id()?;
        let mut ids = Vec::new();
        let mut changes = Vec::new();
        for (offset, row) in rows.iter().enumerate() {
            let id = AnchorId(next);
            chain.cells.insert(at + offset, Item::new(id, row.kind.clone()));
            changes.push(bind(id, row.source.clone()));
            ids.push(id);
            next = next
                .checked_add(1)
                .ok_or("The workbook has no available Notebook item ID.")?;
        }
        Ok((self.prepare_batch(snapshot, &chain, changes, label)?, ids))
    }

    pub(super) fn add(
        self,
        snapshot: &Snapshot,
        kind: Kind,
        source: Option<SourceRef>,
        after: bool,
    ) -> Result<(), String> {
        let id = AnchorId(snapshot.next_id()?);
        let batch = self.prepare_insert(snapshot, Item::new(id, kind), source, after)?;
        self.item.set(Some((snapshot.part.stamp.workbook, id)));
        self.send(batch, |_| {});
        Ok(())
    }

    fn prepare_insert(
        self,
        snapshot: &Snapshot,
        item: Item,
        source: Option<SourceRef>,
        after: bool,
    ) -> Result<Batch, String> {
        let mut chain = snapshot.chain.clone();
        let at = self
            .selected(snapshot)
            .map_or(0, |index| index + usize::from(after));
        let id = item.id;
        chain.cells.insert(at, item);
        let changes = source.into_iter().map(|source| bind(id, source)).collect();
        self.prepare_batch(snapshot, &chain, changes, "Add Notebook cell")
    }

    /// A new Markdown cell opens for typing at once. Text in the open new cell becomes its text.
    fn insert_prose(self, below: Option<bool>, place: Option<Place>) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let id = AnchorId(snapshot.next_id()?);
        let workbook = snapshot.part.stamp.workbook;
        let open = untrack(|| self.author.place(self)).filter(|_| place.is_none());
        let typed = self.author.text.get_untracked();
        let words = if open.is_some() && self.author.plain_words() { typed } else { String::new() };
        let mut chain = snapshot.chain.clone();
        let index = match place.or(open) {
            Some(Place::Top) => 0,
            Some(Place::After(id) | Place::Slot(id)) => chain.cells.iter().position(|item| item.id == id)
                .map_or(chain.cells.len(), |index| index + 1),
            None => self.selected(&snapshot).map_or(0, |index| index + usize::from(below != Some(false))),
        };
        chain.cells.insert(index, Item::new(id, Kind::Prose { markdown: words.clone(), links: vec![] }));
        let batch = self.prepare_batch(&snapshot, &chain, vec![], "Add Notebook cell")?;
        self.inserter.set(None);
        if self.author.text.with_untracked(|text| text.trim().is_empty() || *text == words) {
            self.author.close();
        }
        self.prose_text.set(words);
        self.item.set(Some((workbook, id)));
        self.prose_editor.set(Some((workbook, id)));
        self.send(batch, |_| {});
        Ok(())
    }

    fn save_prose(self, id: AnchorId, text: String, after: AfterText) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let mut chain = snapshot.chain.clone();
        let at = chain.cells.iter().position(|item| item.id == id)
            .ok_or("This cell has been removed from the Notebook.")?;
        let words = prose_links::words(self.session, &snapshot, &chain.cells[at].kind);
        let Kind::Prose { markdown, links } = &mut chain.cells[at].kind else {
            return Err("This cell is no longer Markdown.".into());
        };
        let next = snapshot.chain.cells.get(at + 1).map(|item| item.id);
        let stamp = snapshot.part.stamp;
        let saved = text.clone();
        let done = move || {
            if self.prose_text.with_untracked(|text| *text != saved) {
                // More was typed while this was being saved.
                return;
            }
            if after == AfterText::Open {
                if self.item.get_untracked().is_some_and(|(_, item)| item != id) {
                    self.prose_editor.set(None);
                }
                return;
            }
            self.prose_editor.set(None);
            stage::focus_chain();
            let moved = match (after, next) {
                (AfterText::Next, Some(next)) => {
                    if let Ok(snapshot) = self.snapshot() {
                        self.select(stamp, next, snapshot.source(next));
                    }
                    stage::reveal(next);
                    Ok(())
                }
                (AfterText::Next | AfterText::Insert, _) => self.author.open_at(self, Place::After(id)),
                _ => Ok(()),
            };
            if let Err(reason) = moved {
                self.session.refuse(calc_skin::Refusal::Invalid { reason });
            }
        };
        let (linked, changes) = prose_links::link(self.session, &snapshot, links, &text)?;
        // A text from before these links gets them when it is next looked at.
        if words.as_ref() == Some(&text) && changes.is_empty() {
            done();
            return Ok(());
        }
        (*markdown, *links) = (text, linked);
        let batch = self.prepare_batch(&snapshot, &chain, changes, "Edit Notebook Markdown")?;
        self.submit_shown(batch, done);
        Ok(())
    }

    fn insert_slot(self, after: bool) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        self.add(&snapshot, Kind::CodeSlot { text: String::new() }, None, after)
    }

    fn change_item(self, label: &str, change: impl FnOnce(&mut Item)) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let mut chain = snapshot.chain.clone();
        let at = self
            .selected(&snapshot)
            .ok_or("Choose a Notebook cell first.")?;
        change(&mut chain.cells[at]);
        self.submit(&snapshot, &chain, vec![], label)
    }

    fn step(self, by: isize) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        // The open new cell stands between its neighbours, so a step from it goes to one of them.
        let index = self
            .selected(&snapshot)
            .ok_or("There is no other cell yet.")?;
        let next = index
            .saturating_add_signed(by)
            .min(snapshot.chain.cells.len() - 1);
        let item = &snapshot.chain.cells[next];
        self.select(snapshot.part.stamp, item.id, snapshot.source(item.id));
        stage::reveal(item.id);
        Ok(())
    }

    /// A step that waits until the page shows the change before it.
    pub(super) fn step_shown(self, by: isize) {
        let _ = self.in_turn(move || self.step(by));
    }

    fn edit(self) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        if snapshot.chain.cells.is_empty() {
            return self.author.open_at(self, Place::Top);
        }
        let item = self.current(&snapshot)?;
        if matches!(item.kind, Kind::CodeSlot { .. }) {
            return self.author.open_at(self, Place::Slot(item.id));
        }
        if snapshot.is_broken(&item) {
            return if item.owns_cell() && matches!(item.kind, Kind::Formula) {
                self.author.open_at(self, Place::Slot(item.id))
            } else {
                Err("The cells this entry showed were deleted. Delete the entry, or link other cells.".into())
            };
        }
        if matches!(item.kind, Kind::Table { .. }) {
            return Err("Open the linked worksheet to edit this range.".into());
        }
        if let Some(words) = prose_links::words(self.session, &snapshot, &item.kind) {
            self.prose_text.set(words);
            self.prose_editor
                .set(Some((snapshot.part.stamp.workbook, item.id)));
            return Ok(());
        }
        let at = snapshot
            .source(item.id)
            .and_then(first_cell)
            .ok_or("The worksheet cell is unavailable.")?;
        self.session.begin_edit(at, None);
        Ok(())
    }

    fn run_all(self) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let mut seen = std::collections::BTreeSet::new();
        let cells = snapshot.chain.cells.iter()
            .filter(|item| match &item.kind {
                Kind::CodeSlot { text } => !text.trim().is_empty(),
                _ => snapshot.source(item.id).and_then(first_cell)
                    .is_some_and(|at| self.session.held_edit(at).is_some() && seen.insert(at)),
            })
            .map(|item| item.id)
            .collect::<Vec<_>>();
        if cells.is_empty() {
            return Err("Every cell has run.".into());
        }
        // Worksheet cells keep their places, so each follows as soon as the one before it is entered.
        let (linked, own): (Vec<_>, Vec<_>) = cells.into_iter().partition(|id| {
            snapshot.chain.cells.iter().any(|item| item.id == *id && !item.owns_cell() && !matches!(item.kind, Kind::CodeSlot { .. }))
        });
        let linked: Vec<Key> = linked.into_iter().filter_map(|id| snapshot.source(id).and_then(first_cell)).collect();
        self.run_linked(linked.into_iter(), own);
        Ok(())
    }

    fn run_linked(self, mut drafts: std::vec::IntoIter<Key>, own: Vec<AnchorId>) {
        if let Some(at) = drafts.next() {
            if self.session.resume_held(at) {
                self.session.commit_edit_then_with_stamp(move |at| {
                    self.accepted.set(Some(at));
                    self.run_linked(drafts, own);
                });
            }
            return;
        }
        for id in own {
            let run = self.in_turn(move || {
                self.choose(id)?;
                self.run(Then::Stay)
            });
            if let Err(reason) = run {
                self.session.refuse(calc_skin::Refusal::Invalid { reason });
            }
        }
    }

    /// Runs the open cell, or the chosen one when it was edited. A cell that has run is live already.
    fn run(self, then: Then) -> Result<(), String> {
        if self.session.edit().is_some() {
            return self.run_edit(then);
        }
        let snapshot = self.snapshot()?;
        let Ok(item) = self.current(&snapshot) else {
            return self.author.open(self);
        };
        if matches!(&item.kind, Kind::CodeSlot { text } if !text.trim().is_empty()) {
            return self.author.submit_slot(self, item.id, then);
        }
        if let Some(at) = snapshot.source(item.id).and_then(first_cell)
            && self.session.held_edit(at).is_some()
            && self.session.resume_held(at)
        {
            return self.run_edit(then);
        }
        self.go_on(&snapshot, item.id, then)
    }

    fn go_on(self, snapshot: &Snapshot, id: AnchorId, then: Then) -> Result<(), String> {
        let index = snapshot.chain.cells.iter().position(|item| item.id == id);
        let next = index.and_then(|index| snapshot.chain.cells.get(index + 1));
        match (then, next) {
            (Then::Stay, _) => {}
            (Then::Next, Some(next)) => {
                self.select(snapshot.part.stamp, next.id, snapshot.source(next.id));
                stage::reveal(next.id);
            }
            _ => return self.author.open_at(self, Place::After(id)),
        }
        Ok(())
    }

    /// Runs the entry that is being edited. The Notebook's own cell may take a name in front, and moves to another place
    /// when its result no longer fits where it stands; a worksheet cell is entered as it is typed.
    fn run_edit(self, then: Then) -> Result<(), String> {
        let edit = self.session.edit().ok_or("Open a Notebook cell first.")?;
        let snapshot = self.snapshot()?;
        let item = self.current(&snapshot)?;
        let id = item.id;
        let on = move || if let Ok(snapshot) = self.snapshot()
            && let Err(reason) = self.go_on(&snapshot, id, then)
        {
            self.session.refuse(calc_skin::Refusal::Invalid { reason });
        };
        let source = snapshot.source(id).cloned();
        if !item.owns_cell() || source.as_ref().and_then(first_cell) != Some(edit.at) || edit.text.trim().is_empty() {
            self.session.commit_edit_then_with_stamp(move |at| {
                self.accepted.set(Some(at));
                on();
            });
            return Ok(());
        }
        let entry = Entry::read(&edit.text)?;
        let rename = entry.name.map(|(_, name)| name).filter(|name| Some(name) != item.output_name.as_ref());
        let at = edit.at;
        self.author.asking.set(true);
        author::measure(self, entry.text.clone(), Some(at), move |columns| {
            self.author.asking.set(false);
            if self.session.edit().is_none_or(|now| now.at != at || now.text != edit.text) {
                return;
            }
            let fits = match item.lane_columns {
                Some(lane) => columns > 0 && columns <= lane,
                None => columns == 0,
            };
            let named = move || {
                if let Some(name) = rename
                    && let Err(reason) = self.in_turn(move || { self.choose(id)?; names::name_output(self, name) })
                {
                    self.session.refuse(calc_skin::Refusal::Invalid { reason });
                }
                on();
            };
            if fits {
                if entry.text != edit.text {
                    self.session.edit_text(entry.text);
                }
                self.session.commit_edit_then_with_stamp(move |at| {
                    self.accepted.set(Some(at));
                    named();
                });
            } else {
                let stays = columns == 0 || item.lane_columns.is_some_and(|lane| columns <= lane);
                let place = move |to: Result<Key, String>| {
                    let refuse = move |reason| self.session.refuse(calc_skin::Refusal::Invalid { reason });
                    match to {
                        Ok(to) if to != at => self.label_of(&item.clone(), at, move |label| {
                            if self.session.edit().is_none_or(|now| now.at != at || now.text != edit.text) {
                                return;
                            }
                            if let Err(reason) = self.reshape(&item, at, label, to, columns, entry.text, named) {
                                refuse(reason);
                            }
                        }),
                        Ok(to) => if let Err(reason) = self.reshape(&item, at, None, to, columns, entry.text, named) {
                            refuse(reason);
                        },
                        Err(reason) => refuse(reason),
                    }
                };
                if stays {
                    place(Ok(at));
                } else {
                    author::locate(self, columns, move |placement| place(placement.map(|answer| answer.body.at)));
                }
            }
        });
        Ok(())
    }

    /// The cell that labels the result at `from`: the one to its left, if it still holds the words of the result's name. After
    /// a column was inserted, or for a result that was named later, another cell can stand there.
    pub(super) fn label_of(self, item: &Item, from: Key, done: impl FnOnce(Option<Key>) + 'static) {
        let Some(name) = item.output_name.clone().filter(|_| item.lane_columns.is_none() && from.3 > 1) else {
            return done(None);
        };
        let left = Key(from.0, from.1, from.2, from.3 - 1);
        let question = query::Cells { interest: calc_skin::Interest::Area(Area(left, left)) };
        self.author.asking.set(true);
        self.session.ask_once(question, move |answer| {
            self.author.asking.set(false);
            // Only what the workbook holds now may be cleared.
            let answer = answer.ok().filter(|answer| self.session.stamp().is_some_and(|now| now.model == answer.stamp.model));
            let label = answer.and_then(|answer| answer.body.cells.into_iter().find(|cell| cell.at == left))
                .is_some_and(|cell| dna_kit::named_line::is_label(&cell.input, &name));
            done(label.then_some(left));
        });
    }

    /// Enters the text at `to` for a result of another shape, and lets the cell's name follow. `label` goes with the old place.
    #[expect(clippy::too_many_arguments, reason = "one move, asked for in one place")]
    fn reshape(self, item: &Item, from: Key, label: Option<Key>, to: Key, columns: u32, text: String, after: impl FnOnce() + 'static) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let mut chain = snapshot.chain.clone();
        let own = chain.cells.iter_mut().find(|own| own.id == item.id).ok_or("This cell has been removed from the Notebook.")?;
        if to != from || columns > 0 {
            own.lane_columns = (columns > 0).then_some(columns.max(item.lane_columns.unwrap_or(0)));
        }
        let name = own.output_name.clone();
        let source = author::target(to, columns);
        let mut changes = Vec::new();
        if to != from {
            changes.push(Change::Model(ModelChange::ClearContents { areas: vec![Area(label.unwrap_or(from), from)] }));
        }
        changes.push(Change::Model(ModelChange::Enter { at: to, text, over: false }));
        changes.push(bind(item.id, source.clone()));
        if let Some(name) = &name {
            let sheet = author::sheet_name(self.session, Sheet(to.0, to.1))?;
            changes.push(author::define(name, &sheet, to, columns, true));
        }
        let mut batch = self.prepare_batch(&snapshot, &chain, changes, "Edit Notebook formula")?;
        names::pin_workbook_revision(self.session, &snapshot, &mut batch)?;
        self.session.cancel();
        let (stamp, id) = (snapshot.part.stamp, item.id);
        self.send(batch, move |_| {
            self.session.revert_held(from);
            self.select(stamp, id, Some(&source));
            after();
        });
        Ok(())
    }

    /// Writes the name or the address of a Notebook cell at the caret of the open formula.
    fn insert_reference(self, id: AnchorId) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let item = snapshot.chain.cells.iter().find(|item| item.id == id).ok_or("This cell has been removed from the Notebook.")?;
        let text = match (&item.output_name, &item.kind, snapshot.source(id)) {
            (Some(name), ..) => name.clone(),
            (_, Kind::Table { name: Some(name) }, _) => name.clone(),
            (.., Some(source)) => stage::reference(self.session, source).ok_or("The cell's worksheet is unavailable.")?,
            _ => return Err("This cell has no result to refer to.".into()),
        };
        let editor = self.open_editor().ok_or("Open a formula first.")?;
        let (start, end) = editor.selection();
        let mut units: Vec<u16> = editor.text.get_untracked().encode_utf16().collect();
        let start = start.min(units.len());
        let end = end.clamp(start, units.len());
        let caret = start + text.encode_utf16().count();
        drop(units.splice(start..end, text.encode_utf16()));
        editor.place(String::from_utf16_lossy(&units), caret);
        Ok(())
    }

    /// The formula field with a cell of the Notebook in it, new or edited.
    pub(super) fn open_editor(self) -> Option<dna_formula_ui::formula_field::FormulaAssist> {
        if self.session.edit().is_some() {
            return self.formula_editor.get_value();
        }
        self.author.editor.get_value().filter(|_| self.author.place(self).is_some()).map(|(_, editor)| editor)
    }

    fn move_item(self, by: isize) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let mut chain = snapshot.chain.clone();
        let index = self
            .selected(&snapshot)
            .ok_or("Choose a Notebook cell first.")?;
        let next = index.saturating_add_signed(by).min(chain.cells.len() - 1);
        chain.cells.swap(index, next);
        self.submit(&snapshot, &chain, vec![], "Move Notebook cell")
    }

    /// What goes from the workbook with a cell: its anchor, and the worksheet cell and the name it owns.
    fn removal(self, snapshot: &Snapshot, item: &Item, clear_owned: bool) -> Result<Removal, String> {
        let broken = snapshot.is_broken(item);
        let mut changes: Vec<_> = snapshot
            .anchor(item.id)
            .map(|_| Change::Presentation(PresentationChange::RemoveAnchor { anchor: item.id }))
            .into_iter()
            .collect();
        let clear_cell = clear_owned && item.owns_cell();
        let name = clear_owned.then(|| match &item.kind {
            Kind::Function { name, owns_name: true, .. } => Some(name.clone()),
            _ if clear_cell => item.output_name.clone(),
            _ => None,
        }).flatten();
        let model = clear_cell || name.is_some();
        let mut cell = None;
        if clear_cell && !broken {
            let at = snapshot.source(item.id).and_then(first_cell)
                .ok_or("Resolve this cell's worksheet source before clearing it.")?;
            changes.push(Change::Model(ModelChange::ClearContents { areas: vec![Area(at, at)] }));
            cell = Some(at);
        }
        if let Some(name) = name {
            changes.push(names::change(calc_skin::NameChange::Remove { name }));
        }
        Ok(Removal { changes, model, cell })
    }

    fn remove(self, snapshot: &Snapshot, chain: &Chain, removal: Removal, label: &str, after: impl FnOnce() + 'static) -> Result<(), String> {
        let mut batch = self.prepare_batch(snapshot, chain, removal.changes, label)?;
        if removal.model {
            names::pin_workbook_revision(self.session, snapshot, &mut batch)?;
        }
        self.send(batch, move |_| {
            if let Some(at) = removal.cell {
                self.session.revert_held(at);
            }
            after();
        });
        Ok(())
    }

    fn delete(self, clear_owned: bool) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let mut chain = snapshot.chain.clone();
        let index = self
            .selected(&snapshot)
            .ok_or("Choose a Notebook cell first.")?;
        let item = chain.cells.remove(index);
        self.workspace
            .update_value(|state| state.delete_armed = None);
        let removal = self.removal(&snapshot, &item, clear_owned)?;
        let label = if removal.model { "Delete owned Notebook cell" } else { "Remove Notebook cell" };
        // The keys go on from the cell that takes its place.
        let next = chain.cells.get(index).or(chain.cells.last()).map(|item| item.id);
        let workbook = snapshot.part.stamp.workbook;
        self.remove(&snapshot, &chain, removal, label, move || self.item.set(next.map(|next| (workbook, next))))
    }

    /// The text of a formula cell, read from the workbook.
    fn entry_of(self, source: Option<&SourceRef>, done: impl FnOnce(Option<String>) + 'static) {
        let Some(at) = source.and_then(first_cell) else { return done(None) };
        let question = query::Cells { interest: calc_skin::Interest::Area(Area(at, at)) };
        self.author.asking.set(true);
        self.session.ask_once(question, move |answer| {
            self.author.asking.set(false);
            done(answer.ok().and_then(|answer| answer.body.cells.into_iter().find(|cell| cell.at == at)).map(|cell| cell.input));
        });
    }

    fn copy(self, cut: bool) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let mut item = self.current(&snapshot)?;
        let binding = snapshot.source(item.id).cloned();
        let own = item.owns_cell() && matches!(item.kind, Kind::Formula);
        if cut {
            self.delete(false)?;
        } else {
            item.owned = false;
            item.lane_columns = None;
            item.output_name = None;
            if let Kind::Function { owns_name, .. } = &mut item.kind {
                *owns_name = false;
            }
        }
        self.workspace.update_value(|workspace| {
            workspace.owner = Some(snapshot.part.stamp.workbook);
            workspace.copied = Some(CopiedCell { item, binding, cut, own });
        });
        Ok(())
    }

    fn paste(self, after: bool) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let copy = self
            .workspace
            .with_value(|workspace| {
                (workspace.owner == Some(snapshot.part.stamp.workbook))
                    .then(|| workspace.copied.clone())
                    .flatten()
            })
            .ok_or("Copy or cut a Notebook cell first.")?;
        let mut item = copy.item;
        let previous = item.id;
        if copy.cut && snapshot.chain.cells.iter().any(|item| item.id == previous) {
            return Err("The cut cell is already in the Notebook.".into());
        }
        // Undo put a cut cell back where it was: what is pasted is a second one.
        let again = !copy.cut || snapshot.anchor(previous).is_some();
        // A second cell with the same formula stands on its own, as in Jupyter. Its name stays with the first.
        if let Some(source) = copy.binding.as_ref().filter(|_| again)
            && copy.own
        {
            self.entry_of(Some(source), move |text| {
                let done = text.ok_or_else(|| "The copied cell is gone.".to_owned())
                    .and_then(|text| self.author.submit_below(self, text, after));
                if let Err(reason) = done {
                    self.session.refuse(calc_skin::Refusal::Invalid { reason });
                }
            });
            return Ok(());
        }
        if again {
            item.id = AnchorId(snapshot.next_id()?);
            item.owned = false;
            item.lane_columns = None;
            item.output_name = None;
            if let Kind::Function { owns_name, .. } = &mut item.kind {
                *owns_name = false;
            }
        }
        let id = item.id;
        let stamp = snapshot.part.stamp;
        let batch = self.prepare_insert(&snapshot, item, copy.binding, after)?;
        self.send(batch, move |_| {
            self.item.set(Some((stamp.workbook, id)));
            if copy.cut {
                self.workspace.update_value(|workspace| {
                    if workspace.owner == Some(stamp.workbook) && workspace.copied.as_ref()
                        .is_some_and(|entry| entry.cut && entry.item.id == previous)
                    {
                        workspace.copied = None;
                    }
                });
            }
        });
        Ok(())
    }

    /// The cell's text stays, whichever kind it becomes.
    fn to_prose(self) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        if snapshot.chain.cells.is_empty() {
            return self.insert_prose(None, None);
        }
        let item = self.current(&snapshot)?;
        match &item.kind {
            Kind::Prose { .. } => Ok(()),
            Kind::CodeSlot { text } => {
                let markdown = text.clone();
                self.change_item("Convert Notebook cell to Markdown", |item| item.kind = Kind::Prose { markdown, links: vec![] })
            }
            Kind::Formula => {
                let (id, name) = (item.id, item.output_name.clone());
                self.entry_of(snapshot.source(id), move |text| {
                    let text = text.unwrap_or_default();
                    let markdown = name.map_or(text.clone(), |name| dna_kit::named_line::line(&name, &text));
                    if let Err(reason) = self.replace_with(id, Kind::Prose { markdown, links: vec![] }) {
                        self.session.refuse(calc_skin::Refusal::Invalid { reason });
                    }
                });
                Ok(())
            }
            _ => Err("Only a formula can become Markdown.".into()),
        }
    }

    fn replace_with(self, id: AnchorId, kind: Kind) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let mut chain = snapshot.chain.clone();
        let own = chain.cells.iter_mut().find(|item| item.id == id).ok_or("This cell has been removed from the Notebook.")?;
        let item = std::mem::replace(own, Item::new(id, kind));
        let removal = self.removal(&snapshot, &item, true)?;
        self.remove(&snapshot, &chain, removal, "Convert Notebook cell to Markdown", || {})
    }

    fn to_formula(self) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let item = self.current(&snapshot)?;
        let source = snapshot.source(item.id).is_some();
        let Some(markdown) = prose_links::words(self.session, &snapshot, &item.kind) else { return Ok(()) };
        self.change_item("Convert Notebook cell to formula", |item| {
            item.kind = if source { Kind::Formula } else { Kind::CodeSlot { text: markdown } };
        })
    }
}

/// The changes that take a cell out, and what else they touch.
struct Removal {
    changes: Vec<Change>,
    /// Worksheet cells or names go too.
    model: bool,
    cell: Option<Key>,
}

fn bind(id: AnchorId, source: SourceRef) -> Change {
    Change::Presentation(PresentationChange::Bind { anchor: id, source })
}
