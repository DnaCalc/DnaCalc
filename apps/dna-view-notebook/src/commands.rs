use super::*;
use calc_skin::{Batch, Change, ModelChange, PresentationChange, RowSort};
use dna_kit::commands::CommandId;
use dna_kit::{Invocation, Seam};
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

/// A person waits for these answers, and they may cover all of the workbook.
const SURVEY: calc_skin::Budget = calc_skin::Budget {
    cells: 2_000_000,
    nodes: 32_768,
    edges: 2_000_000,
    bytes: 4 * 1024 * 1024,
    millis: 5_000,
};

pub(super) fn install(state: State) -> Vec<ViewCommand> {
    let id = ViewId(ID.into());
    let command = |id_str, label, chords, run: fn(State, &Invocation) -> Result<(), String>| {
        ViewCommand::new(&id, id_str, label, chords, move |action| {
            if id_str != "notebook.delete-key" {
                state
                    .workspace
                    .update_value(|workspace| workspace.delete_armed = None);
            }
            run(state, action)
        })
            .args(dna_kit::commands::Args::Any)
    };
    vec![
        command("notebook.inserter", "Open or close block inserter", &["/"], |state, _| {
            let book = state.session.stamp().map(|stamp| stamp.workbook);
            state.chart_sheet.set(None);
            state.inserter.update(|current| *current = if *current == book { None } else { book });
            Ok(())
        }).when("mode:notebook-command && writable"),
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
        command("notebook.new-formula", "New formula", &[], |state, _| {
            state.author.open(state)
        })
        .when("mode:notebook-command && writable"),
        command(
            "notebook.author-columns",
            "Set array lane width",
            &[],
            |state, action| state.author.columns(state, argument(action)?),
        )
        .when("mode:notebook-command && writable"),
        command("notebook.author", "Add formula", &[], |state, action| {
            state.author.submit(state, argument(action)?, false)
        })
        .when("mode:notebook-command && writable"),
        command("notebook.author-next", "Add formula and start another", &[], |state, action| {
            state.author.submit(state, argument(action)?, true)
        })
        .when("mode:notebook-command && writable"),
        command("notebook.name-output", "Name formula output", &[], |state, action| {
            names::name_output(state, argument(action)?)
        })
        .when("mode:notebook-command && writable"),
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
            names::define_lambda(state, name, formula)
        })
        .when("mode:notebook-command && writable"),
        command("notebook.cancel-formula", "Cancel new formula", &[], |state, _| {
            state.author.close();
            stage::focus_chain();
            Ok(())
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
                let id = argument(action)?;
                let snapshot = state.snapshot()?;
                if !snapshot.chain.cells.iter().any(|item| item.id == id) {
                    return Err("This cell has been removed from the Notebook.".into());
                }
                state.select(snapshot.part.stamp, id, snapshot.source(id));
                Ok(())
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
        command("notebook.run", "Run cell", &["Ctrl+Enter"], |state, _| {
            state.session.commit_edit();
            Ok(())
        })
        .when("editing && writable"),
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
            "Run and advance",
            &["Shift+Enter"],
            |state, _| state.run_and_advance(false),
        )
        .when("editing && writable"),
        command(
            "notebook.run-insert",
            "Run and insert below",
            &["Alt+Enter"],
            |state, _| state.run_and_advance(true),
        ).when("editing && writable"),
        command(
            "notebook.run-all",
            "Run all held drafts",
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
            "Insert formula slot above",
            &["A"],
            |state, _| state.insert_slot(false),
        ).when("mode:notebook-command && writable"),
        command(
            "notebook.insert-below",
            "Insert formula slot below",
            &["B"],
            |state, _| state.insert_slot(true),
        ).when("mode:notebook-command && writable"),
        command(
            "notebook.prose-above",
            "Insert Markdown above",
            &[],
            |state, _| state.insert_prose(false),
        )
        .when("mode:notebook-command && writable"),
        command(
            "notebook.prose-below",
            "Insert Markdown below",
            &[],
            |state, _| state.insert_prose(true),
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
            state.paste()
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

impl State {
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
        self.session.submit(batch);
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
        self.session.submit(batch);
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
        if snapshot.doc.is_some() {
            return Err("This workbook already has a Notebook.".into());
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
        self.session.submit_then(batch, move || self.draft.set(None));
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
        self.session.submit(batch);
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

    /// A new Markdown cell opens for typing at once.
    fn insert_prose(self, after: bool) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let id = AnchorId(snapshot.next_id()?);
        let item = Item::new(id, Kind::Prose { markdown: String::new() });
        let batch = self.prepare_insert(&snapshot, item, None, after)?;
        self.inserter.set(None);
        self.prose_text.set(String::new());
        self.item.set(Some((snapshot.part.stamp.workbook, id)));
        self.prose_editor.set(Some((snapshot.part.stamp.workbook, id)));
        self.session.submit(batch);
        Ok(())
    }

    fn save_prose(self, id: AnchorId, text: String, after: AfterText) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let mut chain = snapshot.chain.clone();
        let at = chain.cells.iter().position(|item| item.id == id)
            .ok_or("This cell has been removed from the Notebook.")?;
        let Kind::Prose { markdown } = &mut chain.cells[at].kind else {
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
                (AfterText::Next | AfterText::Insert, _) => self.insert_open_slot(),
                _ => Ok(()),
            };
            if let Err(reason) = moved {
                self.session.refuse(calc_skin::Refusal::Invalid { reason });
            }
        };
        if *markdown == text {
            done();
            return Ok(());
        }
        *markdown = text;
        let batch = self.prepare_batch(&snapshot, &chain, vec![], "Edit Notebook Markdown")?;
        self.submit_shown(batch, done);
        Ok(())
    }

    fn insert_slot(self, after: bool) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        self.add(&snapshot, Kind::CodeSlot, None, after)
    }

    /// A new cell below that is open for typing.
    pub(super) fn insert_open_slot(self) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let id = AnchorId(snapshot.next_id()?);
        let batch = self.prepare_insert(&snapshot, Item::new(id, Kind::CodeSlot), None, true)?;
        self.session.submit_then(batch, move || {
            self.select(snapshot.part.stamp, id, None);
            if let Err(reason) = self.author.open_at(self, Some(id)) {
                self.session.refuse(calc_skin::Refusal::Invalid { reason });
            }
        });
        Ok(())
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
        let index = self
            .selected(&snapshot)
            .ok_or("Choose a Notebook cell first.")?;
        let next = index
            .saturating_add_signed(by)
            .min(snapshot.chain.cells.len() - 1);
        let item = &snapshot.chain.cells[next];
        self.select(snapshot.part.stamp, item.id, snapshot.source(item.id));
        stage::reveal(item.id);
        Ok(())
    }

    fn edit(self) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let item = self.current(&snapshot)?;
        if matches!(item.kind, Kind::CodeSlot) {
            return self.author.open_at(self, Some(item.id));
        }
        if snapshot.is_broken(&item) {
            return if item.owns_cell() && matches!(item.kind, Kind::Formula) {
                self.author.open_at(self, Some(item.id))
            } else {
                Err("The cells this entry showed were deleted. Delete the entry, or link other cells.".into())
            };
        }
        if matches!(item.kind, Kind::Table { .. }) {
            return Err("Open the linked worksheet to edit this range.".into());
        }
        if let Kind::Prose { markdown } = &item.kind {
            self.prose_text.set(markdown.clone());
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
        let drafts = snapshot
            .chain
            .cells
            .iter()
            .filter_map(|item| snapshot.source(item.id).and_then(first_cell))
            .filter(|at| self.session.held_edit(*at).is_some() && seen.insert(*at))
            .collect::<Vec<_>>();
        if drafts.is_empty() {
            return Err("There are no unrun formula drafts in this Notebook.".into());
        }
        self.run_drafts(drafts.into_iter());
        Ok(())
    }

    fn run_drafts(self, mut drafts: std::vec::IntoIter<Key>) {
        if let Some(at) = drafts.next()
            && self.session.resume_held(at)
        {
            self.session
                .commit_edit_then(move || self.run_drafts(drafts));
        }
    }

    fn run_and_advance(self, insert: bool) -> Result<(), String> {
        if insert && let Some(edit) = self.session.edit() && edit.text.contains('\n') {
            if let Some(editor) = self.formula_editor.get_value() {
                let (start, end) = editor.selection();
                let mut units: Vec<u16> = edit.text.encode_utf16().collect();
                let start = start.min(units.len());
                let end = end.clamp(start, units.len());
                drop(units.splice(start..end, [u16::from(b'\n')]));
                editor.place(String::from_utf16_lossy(&units), start + 1);
            } else {
                self.session.edit_text(format!("{}\n", edit.text));
            }
            return Ok(());
        }
        let snapshot = self.snapshot()?;
        let current = self
            .selected(&snapshot)
            .ok_or("Choose a Notebook cell first.")?;
        let next = snapshot.chain.cells.get(current + 1).map(|item| item.id);
        self.session.commit_edit_then(move || {
            if let Some(next) = next.filter(|_| !insert) {
                self.select(snapshot.part.stamp, next, snapshot.source(next));
                stage::reveal(next);
            } else if let Err(reason) = self.insert_open_slot() {
                self.session.refuse(calc_skin::Refusal::Invalid { reason });
            }
        });
        Ok(())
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

    fn delete(self, clear_owned: bool) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let mut chain = snapshot.chain.clone();
        let index = self
            .selected(&snapshot)
            .ok_or("Choose a Notebook cell first.")?;
        let item = chain.cells.remove(index);
        let broken = snapshot.is_broken(&item);
        self.workspace
            .update_value(|state| state.delete_armed = None);
        let mut changes: Vec<_> = snapshot
            .anchor(item.id)
            .map(|_| Change::Presentation(PresentationChange::RemoveAnchor { anchor: item.id }))
            .into_iter()
            .collect();
        let clear_cell = clear_owned && item.owns_cell();
        let name = clear_owned.then(|| match &item.kind {
            Kind::Function { name, owns_name: true } => Some(name.clone()),
            _ if clear_cell => item.output_name.clone(),
            _ => None,
        }).flatten();
        if clear_cell || name.is_some() {
            let at = if clear_cell && !broken {
                let at = snapshot.source(item.id).and_then(first_cell)
                    .ok_or("Resolve this cell's worksheet source before clearing it.")?;
                changes.push(Change::Model(ModelChange::ClearContents { areas: vec![Area(at, at)] }));
                Some(at)
            } else {
                None
            };
            if let Some(name) = name {
                changes.push(names::change(calc_skin::NameChange::Remove { name }));
            }
            let mut batch =
                self.prepare_batch(&snapshot, &chain, changes, "Delete owned Notebook cell")?;
            names::pin_workbook_revision(self.session, &snapshot, &mut batch)?;
            self.session.submit_then(batch, move || {
                if let Some(at) = at {
                    self.session.revert_held(at);
                }
            });
            Ok(())
        } else {
            self.submit(&snapshot, &chain, changes, "Remove Notebook cell")
        }
    }

    fn copy(self, cut: bool) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let mut item = self.current(&snapshot)?;
        let binding = snapshot.source(item.id).cloned();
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
            workspace.copied = Some(CopiedCell { item, binding, cut });
        });
        Ok(())
    }

    fn paste(self) -> Result<(), String> {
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
        if !copy.cut || snapshot.anchor(previous).is_some() {
            item.id = AnchorId(snapshot.next_id()?);
        }
        let id = item.id;
        let stamp = snapshot.part.stamp;
        let batch = self.prepare_insert(&snapshot, item, copy.binding, true)?;
        self.session.submit_then(batch, move || {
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

    fn to_prose(self) -> Result<(), String> {
        self.change_item("Convert Notebook cell to Markdown", |item| {
            if !matches!(item.kind, Kind::Prose { .. }) {
                item.kind = Kind::Prose {
                    markdown: String::new(),
                };
            }
        })
    }

    fn to_formula(self) -> Result<(), String> {
        let snapshot = self.snapshot()?;
        let item = self.current(&snapshot)?;
        let source = snapshot.source(item.id).is_some();
        self.change_item("Convert Notebook cell to formula", |item| {
            item.kind = if source { Kind::Formula } else { Kind::CodeSlot };
        })
    }
}

fn bind(id: AnchorId, source: SourceRef) -> Change {
    Change::Presentation(PresentationChange::Bind { anchor: id, source })
}
