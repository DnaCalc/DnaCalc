//! The browser surface over a session, reached through a [`Link`]: the formula editor (syntax
//! highlighting, bracket pairs, completion of calc-func's function names, signature help and
//! function help), the cell the formula is entered in, a scratch grid of cells, and the result (its
//! type, its value or array grid, a worksheet error and what it means, where it came from), the
//! diagnostics and the reads, recalculated on every edit.
//!
//! The surface keeps only what the person typed ([`Authored`]) and what the session last said to
//! show ([`Shown`]). On each edit it sends the authored state through its link
//! ([`Request::Evaluate`]) and draws the answer; no value is computed here, and the session is
//! never in this module. The link is one of two: in the browser the session runs in the page
//! ([`LocalLink`]); in the desktop exe the page is in WebView2 and the session runs on the native
//! thread that owns add-in calls, behind [`crate::bridge`]. Both are the same message set
//! ([`crate::port`]), so one surface and one smoke suite serve both.
//!
//! The file is a constrained Excel workbook ([`crate::file`]): New, Open and Save, a file dropped
//! on the page, and, on the desktop, the native dialogs. Ctrl+Shift+Enter in the formula field
//! enters the formula as Excel's legacy array formula (`{=...}`); every other entry is the
//! dynamic form, and the surface has no selector for it.
//!
//! The formula editor is [`dna_formula_ui::formula_field`], which DNA Calc's formula bar shares; its
//! assistance is calc-fml's ([`calc_fml::assist`]) and the function help text is calc-func's
//! ([`calc_func::help`]). Every element a person uses carries a `data-onecalc` attribute naming its
//! role.
//!
//! Ported in part from DnaTreeCalc's Leptos formula skin (`src/dnacalc-formula-skin-leptos/src/lib.rs`
//! at DnaTreeCalc c68ecaa: the array result grid and its CSS; the editor's part moved to
//! [`dna_formula_ui::formula_field`]).
//!
//! The evaluation effect writes the answer into a signal when the link replies; the popup is
//! reconciled in the event handlers that change the text or the caret, so a panic can only come
//! from a memo, an effect or a view, where the browser smoke test (`cargo xtask app smoke
//! onecalc`) sees it.

use crate::cf::LookWire;
use crate::detach;
use crate::grid;
use crate::panels;
use crate::port::{Link, LoadedAddin, LocalLink, LocalPort, MacrosView, Opened, Reply, Request};
use crate::{AddinRef, Session, SessionOptions};
use crate::shown::{Authored, Shown, ViewWire};
use calc_fml::FormatProfile;
use calc_fml::syntax::TextSpan;
use calc_func::help;
use dna_formula_ui::editor::browse;
use dna_formula_ui::formula_field::{FormulaAssist, PointClick, TextBinding};
use dna_formula_ui::theme;
use leptos::mount::mount_to;
use leptos::prelude::*;
use std::any::Any;
use std::rc::Rc;
use web_sys::HtmlElement;

/// The sheet a new surface's session starts with; the scratch grid's cells are on it.
const FIRST_SHEET: &str = "Sheet1";

const SESSION_FILE_TYPES: &str = concat!(
    ".xlsx,.xlsm,.xls,.xla,.xlt,",
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet,",
    "application/vnd.ms-excel.sheet.macroEnabled.12"
);

/// The most functions the function list shows at once.
const MAX_LISTED_FUNCTIONS: usize = 60;

/// The largest file a person can open: a session is a few cells and one formula.
const MAX_FILE_BYTES: usize = 4 * 1024 * 1024;

/// The media type of the file Save downloads.
const XLSX_TYPE: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// The surface, mounted; dropping it unmounts the surface.
pub struct Mounted {
    _handle: Box<dyn Any>,
}

/// Mounts a new surface as the last child of `parent`, over the desktop bridge when the page runs
/// in the desktop exe and over a session in the page otherwise.
pub fn mount(parent: HtmlElement) -> Mounted {
    let link: Rc<dyn Link> = match crate::bridge::connect() {
        Some(bridge) => Rc::new(bridge),
        None => Rc::new(LocalLink::new(LocalPort::new(
            Session::new(FIRST_SHEET).expect("Sheet1 is a sheet name"),
        ))),
    };
    mount_over(parent, link)
}

/// Mounts a new surface over `link`.
pub fn mount_over(parent: HtmlElement, link: Rc<dyn Link>) -> Mounted {
    let title_document = parent.owner_document().filter(|document| {
        document
            .body()
            .is_some_and(|body| body.has_attribute("data-onecalc-standalone"))
    });
    Mounted {
        _handle: Box::new(mount_to(parent, move || surface(link, title_document))),
    }
}

/// What a file action waits for while unsaved changes ask whether to replace them.
#[derive(Clone, Debug, PartialEq)]
enum Pending {
    New,
    Open {
        name: String,
        bytes: Vec<u8>,
    },
    OpenNative,
    /// A file from the recent list, by its path.
    OpenRecent(String),
    /// An example's authored state.
    Example(Box<Authored>),
}

fn surface(link: Rc<dyn Link>, title_document: Option<web_sys::Document>) -> impl IntoView {
    let native = link.native_files();
    let link = StoredValue::new_local(link);
    let call = move |request: Request, done: Box<dyn FnOnce(Reply)>| {
        link.with_value(|link| link.call(request, done));
    };

    let initial = Authored::default();
    let formula = RwSignal::new(initial.formula.clone());
    // Ctrl+Shift+Enter entered the formula as a legacy array formula (the text it was entered
    // with); any edit of the text leaves that form, as editing a formula in Excel does.
    let array_entry = RwSignal::new(None::<String>);
    // A plain formula read from a file: the legacy form without braces (implicit intersection).
    let plain_entry = RwSignal::new(false);
    let assist = FormulaAssist::new(TextBinding::new(formula.into(), move |text| {
        array_entry.set(None);
        plain_entry.set(false);
        formula.set(text);
    }));
    assist.start_edit(formula.get_untracked());
    let formula_cell = RwSignal::new(initial.formula_cell.clone());
    let entries: RwSignal<Vec<String>> = RwSignal::new(initial.grid.clone());
    let locale = RwSignal::new(initial.locale.clone());
    let number_format = RwSignal::new(initial.number_format.clone());
    let date_1904 = RwSignal::new(initial.date_1904);
    // The Formatting and Conditional Formatting panels' state.
    let style = RwSignal::new(initial.style.clone());
    let cf_rules = RwSignal::new(initial.cf_rules.clone());
    let specimen_codes = RwSignal::new(initial.specimen_codes.clone());
    // The Inputs area (the scratch grid) is closed until the formula reads cells.
    let inputs_open = RwSignal::new(false);
    let function_help_open = RwSignal::new(false);
    // Where the person was in the array result: kept while a diagnostic replaces it for a moment.
    let array_scroll = RwSignal::new((0i32, 0i32));
    let shown = RwSignal::new(Shown::default());

    let braces = move || array_entry.with(Option::is_some);
    let legacy = move || braces() || plain_entry.get();
    let authored = Memo::new(move |_| Authored {
        formula: formula.get(),
        formula_cell: formula_cell.get(),
        legacy: legacy(),
        plain: plain_entry.get() && !braces(),
        grid: entries.get(),
        locale: locale.get(),
        number_format: number_format.get(),
        date_1904: date_1904.get(),
        now: None,
        style: style.get(),
        cf_rules: cf_rules.get(),
        specimen_codes: specimen_codes.get(),
    });

    // F9 on a selected part asks the session for that part's value over the authored state;
    // arrow keys and clicks on the scratch grid insert references at the caret (point mode).
    assist.enable_part_evaluation(move |start, len, done| {
        call(
            Request::EvaluatePart {
                authored: authored.get_untracked(),
                start,
                len,
            },
            Box::new(move |reply| {
                done(match reply {
                    Reply::Part(part) => Ok(part.literal),
                    Reply::Refused { message } => Err(message),
                    other => Err(format!("Unexpected answer: {other:?}")),
                })
            }),
        );
    });
    assist.enable_point_mode(grid::ROWS, grid::COLUMNS, move || {
        formula_cell
            .with_untracked(|text| dna_formula_ui::display::parse_address(text))
            .unwrap_or((1, grid::COLUMNS))
    });

    // The Inputs area opens when the formula starts to name a cell (an edit that still names one
    // leaves it as the person set it), and when point mode puts a
    // reference to one in the formula; a person can open and close it by hand.
    let names_a_cell = Memo::new(move |_| {
        formula.with(|text| {
            calc_fml::assist::highlight(text).iter().any(|run| {
                run.role == calc_fml::assist::TokenRole::Name
                    && dna_formula_ui::display::parse_address(&run.text.replace('$', "")).is_some()
            })
        })
    });
    Effect::new(move |previous: Option<bool>| {
        let now = names_a_cell.get();
        if now && previous != Some(true) {
            inputs_open.set(true);
        }
        now
    });
    Effect::new(move |_| {
        if assist.pointed_cells().is_some() {
            inputs_open.set(true);
        }
    });
    // F1 in the formula field opens the function help.
    let help_key = move |ev: &leptos::ev::KeyboardEvent| {
        if ev.key() == "F1" && !ev.ctrl_key() && !ev.alt_key() && !ev.meta_key() {
            ev.prevent_default();
            function_help_open.update(|open| *open = !*open);
        }
    };

    // The VBA module: its source, and what the session said of loading it.
    let vba_source = RwSignal::new(calc_vba::EXAMPLE_MODULE.to_owned());
    let vba_status = RwSignal::new("No VBA module loaded.".to_owned());
    // The file's VBA project's portability on this host (dc-8svfs.1); empty without a project.
    let vba_portability = RwSignal::new(String::new());
    let vba_generation = RwSignal::new(0u64);
    // Whether the file's VBA project may run: Excel's default is not until the person enables it.
    let macros_view = RwSignal::new(MacrosView::Enabled);
    let block_reason = RwSignal::new(String::new());
    // The macro security level in force and the information notice of a marked file's macros that
    // ran (dc-15dk): the level is always shown.
    let macro_policy = RwSignal::new(crate::MacroPolicy::default());
    let macro_notice = RwSignal::new(String::new());
    let load_vba = move |_| {
        let source = vba_source.get_untracked();
        call(
            Request::LoadVba {
                name: "Module1".to_owned(),
                source,
            },
            Box::new(move |reply| {
                vba_status.set(match reply {
                    Reply::Functions { names } => format!("Loaded: {}", names.join(", ")),
                    Reply::Refused { message } => {
                        format!("Module not loaded: {message}. Previous functions remain active.")
                    }
                    other => format!("Unexpected answer: {other:?}"),
                });
                vba_generation.update(|generation| *generation += 1);
            }),
        );
    };
    let clear_vba = move |_| {
        call(
            Request::UnloadVba,
            Box::new(move |_| {
                vba_status.set("No VBA module loaded.".to_owned());
                vba_generation.update(|generation| *generation += 1);
            }),
        );
    };

    // The registered functions the formula field completes beside the catalogue. An answer names
    // the version of the table it was calculated with; the functions are asked for once per version.
    let known_functions = RwSignal::new(0u64);
    let complete_with = Callback::new(move |docs: crate::port::FunctionDocs| {
        known_functions.set(docs.version);
        assist.scope().update(|scope| {
            if scope.functions != docs.names {
                scope.functions = docs.names;
            }
            if scope.described != docs.docs {
                scope.described = docs.docs;
            }
        });
    });
    let sync_functions = Callback::new(move |version: u64| {
        if version != known_functions.get_untracked() {
            // Claim the version at once so that the next answer does not ask again.
            known_functions.set(version);
            call(
                Request::FunctionDocs,
                Box::new(move |reply| {
                    if let Reply::FunctionDocs(docs) = reply {
                        complete_with.run(docs);
                    }
                }),
            );
        }
    });
    // Each edit sends the authored state and draws the answer. The clock is the page's.
    Effect::new(move |_| {
        let mut state = authored.get();
        vba_generation.track();
        state.now = dna_formula_ui::web::serial_clock();
        call(
            Request::Evaluate(state),
            Box::new(move |reply| {
                if let Reply::Shown(next) = reply {
                    sync_functions.run(next.functions_version);
                    shown.set(*next);
                }
            }),
        );
    });

    // The evaluation trace (dna-formula-ui's panel, which DNA Calc shows too): the steps the session
    // listed for the authored state it was asked about. It is stale once the state differs.
    let trace_panel = dna_formula_ui::trace_panel::TracePanel::new();
    let trace_identity = move || serde_json::to_string(&authored.get()).unwrap_or_default();
    let trace_start = move |done: Box<dyn FnOnce(crate::trace::Trace)>| {
        call(
            Request::Trace {
                authored: authored.get_untracked(),
            },
            Box::new(move |reply| {
                if let Reply::Traced { trace, shown: traced } = reply {
                    // The result shown is the one this trace was taken from.
                    sync_functions.run(traced.functions_version);
                    shown.set(*traced);
                    done(trace);
                }
            }),
        );
    };

    // The file: its name, what the last action said, what it lists, and what it was when saved.
    let file_name = RwSignal::new(String::new());
    let file_status = RwSignal::new("Start with a formula or try an example.".to_owned());
    let addins = RwSignal::new(Vec::<AddinRef>::new());
    let loaded = RwSignal::new(Vec::<String>::new());
    let loaded_addins = RwSignal::new(Vec::<LoadedAddin>::new());
    let addin_status = RwSignal::new(String::new());
    // Whether the host runs the session and its add-ins in a process of their own (it says so).
    let addin_process = RwSignal::new(false);
    // The host tells the page when a real-time value arrived for the formula: it is evaluated again.
    link.with_value(|link| {
        link.on_event(Rc::new(move |event| match event.as_str() {
            "rtd" => vba_generation.update(|generation| *generation += 1),
            // The desktop host runs the session and its add-ins in a process of their own.
            "addin-process" => addin_process.set(true),
            // That process ended by itself: what it had loaded is gone.
            "addin-process-stopped" => {
                addin_process.set(true);
                loaded_addins.set(Vec::new());
                addin_status.set(
                    "The add-in process stopped. Restart the add-in process to load add-ins again."
                        .to_owned(),
                );
            }
            _ => {}
        }))
    });
    let addin_path = RwSignal::new(String::new());
    let addins_open = RwSignal::new(false);
    let baseline = RwSignal::new(Some(initial.clone()));
    let pending = RwSignal::new(None::<Pending>);
    let file_dialog = NodeRef::<leptos::html::Dialog>::new();
    let file_input = NodeRef::<leptos::html::Input>::new();
    let dirty = move || baseline.get().as_ref() != Some(&authored.get());
    // The recent files the host keeps (the desktop app), and whether the last file opened was
    // refused (it can then be opened in DNA Calc).
    let recent = RwSignal::new(Vec::<String>::new());
    let refused_file = RwSignal::new(false);
    let refresh_recent = move || {
        if native {
            call(
                Request::Recent,
                Box::new(move |reply| {
                    if let Reply::Recent(list) = reply {
                        recent.set(list);
                    }
                }),
            );
        }
    };
    refresh_recent();
    call(
        Request::MacroPolicy,
        Box::new(move |reply| {
            if let Reply::MacroPolicy(policy) = reply {
                macro_policy.set(policy);
            }
        }),
    );
    // The standalone page shows the session name and dirty state. The native host also needs
    // that state so closing the window can ask before discarding changes.
    Effect::new(move |_| {
        let name = file_name.get();
        let changed = dirty();
        if let Some(document) = &title_document {
            let shown_name = if name.is_empty() { "Untitled" } else { &name };
            document.set_title(&format!(
                "{shown_name}{} - DNA Calc - Formula Explorer",
                if changed { "*" } else { "" }
            ));
        }
        if native {
            call(
                Request::SessionState {
                    dirty: changed,
                    name,
                },
                Box::new(|_| {}),
            );
        }
    });

    // Gives the surface's fields an authored state, as an opened file or an example does.
    let apply = move |state: Authored| {
        batch(move || {
            array_entry.set((state.legacy && !state.plain).then(|| state.formula.clone()));
            plain_entry.set(state.legacy && state.plain);
            formula.set(state.formula.clone());
            assist.start_edit(state.formula.clone());
            formula_cell.set(state.formula_cell);
            entries.set(state.grid);
            locale.set(state.locale);
            number_format.set(state.number_format);
            date_1904.set(state.date_1904);
            style.set(state.style);
            cf_rules.set(state.cf_rules);
            specimen_codes.set(state.specimen_codes);
        });
    };
    let apply_opened = move |opened: Opened| {
        let Opened {
            name,
            authored: state,
            shown: answer,
            addins: listed,
            loaded: running,
            project,
            macro_policy: policy,
        } = opened;
        batch(move || {
            baseline.set(Some(state.clone()));
            apply(state);
            sync_functions.run(answer.functions_version);
            shown.set(answer);
            let offered = listed.iter().any(|addin| !running.contains(&addin.path));
            addins.set(listed);
            loaded.set(running);
            if native && offered {
                addins_open.set(true);
                addin_status.set(
                    "This session lists add-ins that are not loaded. Review them below and load the ones you trust."
                        .to_owned(),
                );
            }
            // A session file's VBA project (an .xlsm) is compiled when it opens; its modules are
            // edited through the VBA panel, and Save writes the project back.
            macros_view.set(
                project
                    .as_ref()
                    .map_or(MacrosView::Enabled, |view| view.macros),
            );
            macro_policy.set(policy);
            block_reason.set(
                project
                    .as_ref()
                    .map(|view| view.block_reason.clone())
                    .unwrap_or_default(),
            );
            macro_notice.set(
                project
                    .as_ref()
                    .map(|view| view.notice.clone())
                    .unwrap_or_default(),
            );
            vba_portability.set(
                project
                    .as_ref()
                    .and_then(|view| view.portability.as_ref())
                    .map(|view| view.badge())
                    .unwrap_or_default(),
            );
            vba_status.set(match &project {
                None => "No VBA module loaded.".to_owned(),
                Some(view) if view.macros != MacrosView::Enabled => view.notes.join("; "),
                Some(view) if view.functions.is_empty() => {
                    format!(
                        "The file's VBA project did not load: {}",
                        view.notes.join("; ")
                    )
                }
                Some(view) => {
                    let mut status = format!(
                        "The file's VBA project is loaded: {} function(s): {}.",
                        view.functions.len(),
                        view.functions.join(", ")
                    );
                    for note in &view.notes {
                        status.push(' ');
                        status.push_str(note);
                        status.push('.');
                    }
                    status
                }
            });
            vba_generation.update(|generation| *generation += 1);
            file_status.set(if name.is_empty() {
                "New session.".to_owned()
            } else {
                format!("Opened {name}.")
            });
            file_name.set(name);
        });
    };
    // The add-ins: the ones the host has loaded, what the last action said, and the path the
    // person typed. Loading and unloading changes the functions, so the formula is evaluated again.
    let on_addins = Callback::new(move |(reply, what): (Reply, String)| match reply {
        Reply::Addins(list) => {
            let count = list.len();
            loaded_addins.set(list);
            addin_status.set(if what.is_empty() {
                format!("{count} add-in(s) loaded.")
            } else {
                format!("{what} {count} add-in(s) loaded.")
            });
            vba_generation.update(|generation| *generation += 1);
        }
        Reply::Cancelled => addin_status.set("No add-in chosen; nothing changed.".to_owned()),
        Reply::Refused { message } => addin_status.set(message),
        other => addin_status.set(format!("Unexpected answer: {other:?}")),
    });
    let load_addin_native = move |_| {
        call(
            Request::LoadAddinNative,
            Box::new(move |reply| on_addins.run((reply, "Loaded.".to_owned()))),
        );
    };
    let load_addin_path = move |_| {
        let path = addin_path.get_untracked();
        call(
            Request::LoadAddin {
                path: path.clone(),
                expected_hash: None,
            },
            Box::new(move |reply| on_addins.run((reply, format!("Loaded {path}.")))),
        );
    };
    let load_listed = Callback::new(move |listed: AddinRef| {
        let path = listed.path.clone();
        call(
            Request::LoadAddin {
                path: listed.path,
                expected_hash: Some(listed.hash),
            },
            Box::new(move |reply| on_addins.run((reply, format!("Loaded {path}.")))),
        );
    });
    // Every listed add-in that is not loaded, in the order the session lists them; each answer
    // comes back in that order.
    let load_all_listed = move |_| {
        let running = loaded_addins.get_untracked();
        let offered: Vec<AddinRef> = addins.with_untracked(|listed| {
            listed
                .iter()
                .filter(|addin| !running.iter().any(|r| r.path == addin.path))
                .cloned()
                .collect()
        });
        for listed in offered {
            load_listed.run(listed);
        }
    };
    // The add-in process (when the host runs one): stop it, or start a new one with nothing loaded.
    let stop_addin_process = move |_| {
        call(
            Request::StopAddinProcess,
            Box::new(move |reply| {
                on_addins.run((reply, "Stopped the add-in process.".to_owned()))
            }),
        );
    };
    let restart_addin_process = move |_| {
        call(
            Request::RestartAddinProcess,
            Box::new(move |reply| {
                on_addins.run((
                    reply,
                    "Restarted the add-in process; nothing that ran before ran again.".to_owned(),
                ))
            }),
        );
    };
    let unload_addin = Callback::new(move |path: String| {
        call(
            Request::UnloadAddin { path: path.clone() },
            Box::new(move |reply| on_addins.run((reply, format!("Unloaded {path}.")))),
        );
    });
    Effect::new(move |_| {
        call(
            Request::Addins,
            Box::new(move |reply| {
                if let Reply::Addins(list) = reply {
                    loaded_addins.set(list);
                }
            }),
        );
    });
    let on_reply = Callback::new(move |reply: Reply| match reply {
        Reply::Opened(opened) => {
            refused_file.set(false);
            apply_opened(*opened);
            refresh_recent();
        }
        Reply::NotASession { reason, offer } => {
            refused_file.set(true);
            file_status.set(format!(
                "This file is outside what a Formula Explorer session holds: {reason}. {offer}."
            ))
        }
        Reply::Cancelled => {}
        Reply::MacroPolicy(policy) => {
            macro_policy.set(policy);
            // At another level the formula may reach more, or less.
            vba_generation.update(|generation| *generation += 1);
        }
        Reply::Refused { message } => file_status.set(message),
        other => file_status.set(format!("Unexpected answer: {other:?}")),
    });
    let run_pending = move |what: Pending| match what {
        Pending::New => call(Request::New, Box::new(move |reply| on_reply.run(reply))),
        Pending::Open { name, bytes } => call(
            Request::Open {
                name,
                bytes,
                origin: crate::FileOrigin::Unknown,
            },
            Box::new(move |reply| on_reply.run(reply)),
        ),
        Pending::OpenNative => call(
            Request::OpenNative,
            Box::new(move |reply| on_reply.run(reply)),
        ),
        Pending::OpenRecent(path) => call(
            Request::OpenRecent { path },
            Box::new(move |reply| on_reply.run(reply)),
        ),
        Pending::Example(state) => apply(*state),
    };
    // Unsaved changes are never replaced without asking.
    let request = Callback::new(move |what: Pending| {
        if dirty() {
            pending.set(Some(what));
        } else {
            run_pending(what);
        }
    });
    Effect::new(move |_| {
        let waiting = pending.get().is_some();
        if let Some(dialog) = file_dialog.get() {
            if waiting && !dialog.open() {
                let _ = dialog.show_modal();
            } else if !waiting && dialog.open() {
                dialog.close();
            }
        }
    });
    let keep = move || {
        pending.set(None);
        file_status.set("Current session kept; nothing was replaced.".to_owned());
        if let Some(dialog) = file_dialog.get_untracked() {
            dialog.close();
        }
        if let Some(field) = assist.field.get_untracked() {
            let _ = field.focus();
        }
    };
    let replace = move || {
        if let Some(what) = pending.get_untracked() {
            pending.set(None);
            if let Some(dialog) = file_dialog.get_untracked() {
                dialog.close();
            }
            run_pending(what);
            if let Some(field) = assist.field.get_untracked() {
                let _ = field.focus();
            }
        }
    };
    let open_file = move |_| {
        if native {
            request.run(Pending::OpenNative);
        } else if let Some(input) = file_input.get_untracked() {
            input.click();
        }
    };
    // A file the page has: chosen in the file input or dropped on the page.
    let read_file = move |file: web_sys::File| {
        dna_formula_ui::web::read_file(file, Some(MAX_FILE_BYTES), move |read| match read {
            Ok((name, bytes)) => request.run(Pending::Open { name, bytes }),
            Err(message) => file_status.set(message),
        });
    };
    let save_with = move |request: Request| {
        let saved = authored.get_untracked();
        call(
            request,
            Box::new(move |reply| match reply {
                Reply::File { name, bytes } => {
                    let mime = if name.ends_with(".xlsm") {
                        "application/vnd.ms-excel.sheet.macroEnabled.12"
                    } else {
                        XLSX_TYPE
                    };
                    match dna_formula_ui::web::download_bytes(&name, mime, &bytes) {
                        Ok(()) => {
                            baseline.set(Some(saved));
                            file_status.set(format!(
                                "Download started: {name}. Keep the file before leaving."
                            ));
                        }
                        Err(message) => file_status.set(message),
                    }
                }
                Reply::Saved { path } => {
                    baseline.set(Some(saved));
                    if let Some(name) = path.rsplit(['\\', '/']).next().filter(|n| !n.is_empty()) {
                        file_name.set(name.to_owned());
                    }
                    file_status.set(format!("Saved {path}."));
                    refresh_recent();
                }
                Reply::Cancelled => {}
                Reply::Refused { message } => file_status.set(message),
                other => file_status.set(format!("Unexpected answer: {other:?}")),
            }),
        );
    };
    let save_file = move |_| {
        save_with(if native {
            Request::SaveNative
        } else {
            Request::Save
        })
    };
    let save_file_as = move |_| save_with(Request::SaveAsNative);
    // The desktop app's keys: Ctrl+O opens, Ctrl+S saves, Ctrl+Shift+S saves as.
    if native {
        let shortcut = window_event_listener(leptos::ev::keydown, move |ev| {
            if !(ev.ctrl_key() || ev.meta_key()) || ev.alt_key() {
                return;
            }
            match ev.key().to_ascii_lowercase().as_str() {
                "o" if !ev.shift_key() => {
                    ev.prevent_default();
                    request.run(Pending::OpenNative);
                }
                "s" => {
                    ev.prevent_default();
                    save_with(if ev.shift_key() {
                        Request::SaveAsNative
                    } else {
                        Request::SaveNative
                    });
                }
                _ => {}
            }
        });
        std::mem::forget(shortcut);
    }
    let open_in_dna_calc = move |_| {
        call(
            Request::OpenInDnaCalc,
            Box::new(move |reply| match reply {
                Reply::Accepted => file_status.set("Opened the file in DNA Calc.".to_owned()),
                Reply::Refused { message } => file_status.set(message),
                other => file_status.set(format!("Unexpected answer: {other:?}")),
            }),
        );
    };
    let on_key = Callback::new(move |ev: leptos::ev::KeyboardEvent| {
        help_key(&ev);
        if ev.key() == "Enter" && (ev.ctrl_key() || ev.meta_key()) && ev.shift_key() {
            ev.prevent_default();
            array_entry.set(Some(formula.get_untracked()));
        }
    });

    let filter = RwSignal::new(String::new());
    let functions = Memo::new(move |_| filter.with(|filter| browse(filter)));
    let function_list = move || {
        functions.with(|found| {
            let total = found.len();
            let items = found
                .iter()
                .take(MAX_LISTED_FUNCTIONS)
                .map(|target| {
                    let name = target.spelling();
                    let signature = target.signature_help().display;
                    // Our own description; Microsoft's article is linked in the function help panel.
                    let description = match help::help(*target) {
                        Some(h) => h.description().to_owned(),
                        None => String::new(),
                    };
                    view! {
                        <li>
                            <button
                                type="button"
                                class="oc-fn"
                                data-onecalc="function-entry"
                                data-name=name
                                title=description.clone()
                                on:mousedown=move |ev| ev.prevent_default()
                                on:click=move |_| assist.insert_function(name)
                            >
                                <code>{signature}</code>
                            </button>
                            <small>{description}</small>
                        </li>
                    }
                })
                .collect_view();
            let count = if total > MAX_LISTED_FUNCTIONS {
                format!("{total} functions; the first {MAX_LISTED_FUNCTIONS} listed")
            } else {
                format!("{total} functions")
            };
            view! {
                <p class="oc-prov" data-onecalc="function-count">
                    {count}
                </p>
                <ul class="oc-fns" data-onecalc="functions">
                    {items}
                </ul>
            }
        })
    };

    // The result view is rebuilt only when the kind of result changes; an array result's panel stays
    // mounted while the formula is edited, so that the person keeps their place in it.
    let view_kind = Memo::new(move |_| {
        shown.with(|shown| match &shown.view {
            ViewWire::NoFormula => 0u8,
            ViewWire::Value { .. } => 1,
            ViewWire::Error { .. } => 2,
            ViewWire::Array { .. } => 3,
            ViewWire::NotCalculated => 4,
        })
    });
    let look_attributes = |look: &Option<LookWire>| {
        let fill = look
            .as_ref()
            .map(|look| look.fill.clone())
            .unwrap_or_default();
        let color = look
            .as_ref()
            .map(|look| look.color.clone())
            .unwrap_or_default();
        let bar = look
            .as_ref()
            .and_then(|look| look.bar)
            .map(|bar| format!("{:.0}", bar * 100.0))
            .unwrap_or_default();
        (fill, color, bar)
    };
    // The result's looks are applied after each draw, through the CSS object model (the page's
    // content policy refuses inline style attributes).
    let primary = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| {
        shown.track();
        view_kind.track();
        if let Some(root) = primary.get() {
            panels::apply_data_css_soon(root.into());
        }
    });
    let result_view = move || match view_kind.get() {
        0 => view! {
            <div class="oc-empty">
                <p>"Start with one Excel formula and supply the inputs it reads."</p>
                <button
                    data-onecalc="try-example"
                    on:click=move |_| {
                        request.run(Pending::Example(Box::new(Authored::example_sum())))
                    }
                >
                    "Try SUM with two inputs"
                </button>
            </div>
        }
        .into_any(),
        1 => (move || {
            shown.with(|shown| {
                let ViewWire::Value {
                    kind,
                    text,
                    exact,
                    look,
                } = &shown.view
                else {
                    return ().into_any();
                };
                let (kind, text) = (kind.clone(), text.clone());
                let exact = exact.clone().map(|exact| {
                    view! {
                        <details class="oc-exact">
                            <summary>"Exact value"</summary>
                            <span class="oc-prov" data-onecalc="result-exact">
                                {format!(" exactly {exact}")}
                            </span>
                        </details>
                    }
                });
                let (fill, color, bar) = look_attributes(look);
                let style_text = format!(
                    "{}{}",
                    shown.style_css,
                    look.as_ref().map(LookWire::css).unwrap_or_default()
                );
                let icon = look.as_ref().and_then(|look| {
                    look.icon_index.map(|_| {
                        view! {
                            <span
                                class="oc-icon"
                                data-onecalc="cell-icon"
                                aria-hidden="true"
                                data-css=format!("color:{}", look.icon_color)
                            >
                                {look.icon_glyph.clone()}
                            </span>
                        }
                    })
                });
                view! {
                    <div>
                        <span class="oc-kind" data-onecalc="result-type">
                            {kind}
                        </span>
                        <span
                            class="oc-value"
                            data-onecalc="result-value"
                            data-css=style_text
                            data-fill=fill
                            data-color=color
                            data-bar=bar
                        >
                            {icon}
                            {text}
                        </span>
                        {exact}
                    </div>
                }
                .into_any()
            })
        })
        .into_any(),
        2 => (move || {
            shown.with(|shown| {
                let ViewWire::Error {
                    code,
                    meaning,
                    look,
                } = &shown.view
                else {
                    return ().into_any();
                };
                let (code, meaning) = (code.clone(), meaning.clone());
                let (fill, color, bar) = look_attributes(look);
                let style_text = format!(
                    "{}{}",
                    shown.style_css,
                    look.as_ref().map(LookWire::css).unwrap_or_default()
                );
                view! {
                    <div>
                        <span class="oc-kind" data-onecalc="result-type">
                            "error"
                        </span>
                        <span
                            class="oc-value oc-err"
                            data-onecalc="result-value"
                            data-css=style_text
                            data-fill=fill
                            data-color=color
                            data-bar=bar
                        >
                            {code}
                        </span>
                        " "
                        <span class="oc-err" data-onecalc="result-error">
                            {meaning}
                        </span>
                    </div>
                }
                .into_any()
            })
        })
        .into_any(),
        3 => panels::array_panel(shown, array_scroll).into_any(),
        _ => view! {
            <div>
                <span class="oc-kind" data-onecalc="result-type">
                    "no value"
                </span>
                <span class="oc-err">"The formula was not calculated; see below."</span>
            </div>
        }
        .into_any(),
    };

    let grid_header = (1..=grid::COLUMNS)
        .map(|column| view! { <th>{grid::column_letter(column).to_string()}</th> })
        .collect_view();
    let grid_body = (1..=grid::ROWS)
        .map(|row| {
            let cells = (1..=grid::COLUMNS)
                .map(|column| {
                    let index = ((row - 1) * grid::COLUMNS + (column - 1)) as usize;
                    let address = grid::address(row, column);
                    let cell = move || shown.with(|shown| shown.cell(index));
                    let class = move || {
                        let pointed = assist.pointed_cells().is_some_and(|(r1, c1, r2, c2)| {
                            (r1..=r2).contains(&row) && (c1..=c2).contains(&column)
                        });
                        let base = match cell().kind.as_str() {
                            "formula" => "oc-formula",
                            "refused" => "oc-refused",
                            _ => "",
                        };
                        if pointed {
                            format!("{base} oc-pointed")
                        } else {
                            base.to_owned()
                        }
                    };
                    let value = move || {
                        let shown = cell();
                        if shown.kind == "formula" {
                            shown.value
                        } else {
                            entries.with(|entries| entries.get(index).cloned().unwrap_or_default())
                        }
                    };
                    view! {
                        <td class=class>
                            <input
                                type="text"
                                data-onecalc="grid-cell"
                                on:mousedown=move |ev: leptos::ev::MouseEvent| {
                                    let gesture = if ev.shift_key() { PointClick::Extend } else { PointClick::Replace };
                                    if assist.point_click(row, column, gesture) {
                                        ev.prevent_default();
                                    }
                                }
                                data-cell=address.clone()
                                aria-label=address
                                data-kind=move || cell().kind
                                title=move || cell().note
                                readonly=move || cell().kind == "formula"
                                prop:value=value
                                on:input=move |ev| {
                                    let text = event_target_value(&ev);
                                    entries
                                        .update(|entries| {
                                            if let Some(entry) = entries.get_mut(index) {
                                                *entry = text;
                                            }
                                        });
                                }
                            />
                        </td>
                    }
                })
                .collect_view();
            view! {
                <tr>
                    <th>{row}</th>
                    {cells}
                </tr>
            }
        })
        .collect_view();

    let addin_list = move || {
        addins.with(|listed| {
            listed
                .iter()
                .map(|addin| {
                    let running = loaded.with(|loaded| loaded.contains(&addin.path));
                    view! {
                        <li data-onecalc="file-addin">
                            {format!(
                                "{}: {} ({}) - {}",
                                addin.kind,
                                addin.path,
                                addin.hash,
                                if running { "loaded" } else { "listed, not loaded" },
                            )}
                        </li>
                    }
                })
                .collect_view()
        })
    };

    view! {
        <section
            class="oc"
            data-onecalc="surface"
            on:dragover=move |ev: leptos::ev::DragEvent| ev.prevent_default()
            on:drop=move |ev: leptos::ev::DragEvent| {
                ev.prevent_default();
                if let Some(file) = ev
                    .data_transfer()
                    .and_then(|t| t.files())
                    .and_then(|f| f.get(0))
                {
                    read_file(file);
                }
            }
        >
            <header class="oc-head">
                <h1>"DNA Calc - Formula Explorer"</h1>
                <select
                    class="oc-theme"
                    data-onecalc="theme"
                    aria-label="Theme"
                    on:change=move |ev| theme::set(&event_target_value(&ev))
                    prop:value=theme::current()
                >
                    {theme::CHOICES
                        .iter()
                        .map(|(id, label)| view! { <option value=*id>{*label}</option> })
                        .collect_view()}
                </select>
            </header>
            <p class="oc-sub">"One Excel formula, with the inputs it needs."</p>
            <details
                class="oc-fixtures"
                data-onecalc="addin-controls"
                prop:open=move || addins_open.get()
                on:toggle=move |ev| {
                    addins_open.set(event_target::<web_sys::HtmlElement>(&ev).has_attribute("open"))
                }
            >
                <summary data-onecalc="addin-tools">
                    "Add-ins · "
                    <span data-onecalc="addin-count">
                        {move || loaded_addins.with(|list| format!("{} loaded", list.len()))}
                    </span>
                </summary>
                <p>
                    "Excel add-ins (.xll, and VBA add-ins in .xlam files) register worksheet functions the formula can call, with the argument names and help they carry. Loading an .xlam installs it, as Excel's Add-ins dialog does: its Workbook_Open and Workbook_AddinInstall run. A saved session lists the add-ins loaded, with the hash of each file; reopening it offers to load them again (an .xlam is then opened, not installed), and loads nothing by itself."
                </p>
                <p data-onecalc="addin-browser-note" hidden=native>
                    "Add-ins load in the desktop app; this page runs without a host that can load them."
                </p>
                <div class="oc-session-actions" hidden=!native>
                    <button data-onecalc="addin-load" on:click=load_addin_native>
                        "Load add-in…"
                    </button>
                    <input
                        data-onecalc="addin-path"
                        type="text"
                        size="40"
                        placeholder="Path of an .xll or .xlam file"
                        aria-label="Path of an add-in"
                        prop:value=move || addin_path.get()
                        on:input=move |ev| addin_path.set(event_target_value(&ev))
                    />
                    <button data-onecalc="addin-load-path" on:click=load_addin_path>
                        "Load path"
                    </button>
                </div>
                <div class="oc-session-actions" hidden=move || !addin_process.get()>
                    <button data-onecalc="addin-process-stop" on:click=stop_addin_process>
                        "Stop add-in process"
                    </button>
                    <button data-onecalc="addin-process-restart" on:click=restart_addin_process>
                        "Restart add-in process"
                    </button>
                </div>
                <p role="status" data-onecalc="addin-status">
                    {move || addin_status.get()}
                </p>
                <ul data-onecalc="addins-loaded">
                    {move || {
                        loaded_addins
                            .with(|list| {
                                list.iter()
                                    .map(|addin| {
                                        let path = addin.path.clone();
                                        let functions = if addin.functions.is_empty() {
                                            "no worksheet functions".to_owned()
                                        } else {
                                            addin.functions.join(", ")
                                        };
                                        let notes = if addin.notes.is_empty() {
                                            String::new()
                                        } else {
                                            format!(" ({})", addin.notes.join("; "))
                                        };
                                        view! {
                                            <li
                                                data-onecalc="addin-loaded"
                                                data-path=addin.path.clone()
                                            >
                                                <strong>{addin.kind.clone()}</strong>
                                                " "
                                                {addin.path.clone()}
                                                " ("
                                                {addin.hash.clone()}
                                                ") - "
                                                {functions}
                                                {notes}
                                                " "
                                                <button
                                                    data-onecalc="addin-unload"
                                                    on:click=move |_| unload_addin.run(path.clone())
                                                >
                                                    "Unload"
                                                </button>
                                            </li>
                                        }
                                    })
                                    .collect_view()
                            })
                    }}
                </ul>
                <p hidden=move || !native || addins.with(|listed| listed.is_empty())>
                    <button data-onecalc="addin-load-all" on:click=load_all_listed>
                        "Load all the add-ins the session lists"
                    </button>
                </p>
                <ul data-onecalc="addins-offered">
                    {move || {
                        let running = loaded_addins.get();
                        addins
                            .with(|listed| {
                                listed
                                    .iter()
                                    .filter(|addin| !running.iter().any(|r| r.path == addin.path))
                                    .map(|addin| {
                                        let offered = addin.clone();
                                        view! {
                                            <li
                                                data-onecalc="addin-offered"
                                                data-path=addin.path.clone()
                                            >
                                                {format!(
                                                    "{}: {} ({}) - listed by the session, not loaded ",
                                                    addin.kind,
                                                    addin.path,
                                                    addin.hash,
                                                )}
                                                <button
                                                    data-onecalc="addin-load-listed"
                                                    hidden=!native
                                                    on:click=move |_| load_listed.run(offered.clone())
                                                >
                                                    "Load"
                                                </button>
                                            </li>
                                        }
                                    })
                                    .collect_view()
                            })
                    }}
                </ul>
            </details>
            <details class="oc-fixtures" data-onecalc="file-controls">
                <summary data-onecalc="file-tools">
                    "Session file · "
                    <span data-onecalc="file-state">
                        {move || {
                            if dirty() {
                                "Unsaved changes"
                            } else {
                                "Unchanged since opened or saved"
                            }
                        }}
                    </span>
                </summary>
                <p>
                    "A session is an Excel workbook (.xlsx) with one sheet, the formula in its cell and the grid's constants; with a VBA project it is an .xlsm, whose project loads when it opens and is saved back with it. Open one, drop one on this page, or save the session as one; Excel opens it as it is."
                </p>
                <div class="oc-session-actions">
                    <button data-onecalc="file-new" on:click=move |_| request.run(Pending::New)>
                        "New session"
                    </button>
                    <button data-onecalc="file-open" on:click=open_file>
                        "Open…"
                    </button>
                    <button data-onecalc="file-save" on:click=save_file>
                        "Save…"
                    </button>
                    <button data-onecalc="file-save-as" hidden=!native on:click=save_file_as>
                        "Save as…"
                    </button>
                    <button
                        data-onecalc="open-in-dna-calc"
                        hidden=move || !(native && refused_file.get())
                        on:click=open_in_dna_calc
                    >
                        "Open in DNA Calc"
                    </button>
                </div>
                <div hidden=move || !native || recent.with(Vec::is_empty)>
                    <strong>"Recent files"</strong>
                    <ul data-onecalc="recent-files">
                        {move || {
                            recent
                                .with(|list| {
                                    list.iter()
                                        .map(|path| {
                                            let path = path.clone();
                                            let label = path.clone();
                                            view! {
                                                <li>
                                                    <button
                                                        data-onecalc="recent-open"
                                                        data-path=path.clone()
                                                        on:click=move |_| {
                                                            request.run(Pending::OpenRecent(path.clone()))
                                                        }
                                                    >
                                                        {label}
                                                    </button>
                                                </li>
                                            }
                                        })
                                        .collect_view()
                                })
                        }}
                    </ul>
                </div>
                <input
                    node_ref=file_input
                    data-onecalc="file-input"
                    type="file"
                    accept=SESSION_FILE_TYPES
                    hidden
                    aria-label="Open a session workbook"
                    on:change=move |ev| {
                        let input = event_target::<web_sys::HtmlInputElement>(&ev);
                        if let Some(file) = input.files().and_then(|files| files.get(0)) {
                            read_file(file);
                        }
                        input.set_value("");
                    }
                />
                <p role="status" data-onecalc="file-status">
                    {move || file_status.get()}
                </p>
                <p data-onecalc="file-name">{move || file_name.get()}</p>
                <ul data-onecalc="file-addins">{addin_list}</ul>
                <div class="oc-examples">
                    <strong>"Examples"</strong>
                    <button
                        data-onecalc="example-sum"
                        on:click=move |_| {
                            request.run(Pending::Example(Box::new(Authored::example_sum())))
                        }
                    >
                        "SUM & blank input"
                    </button>
                    <button
                        data-onecalc="example-array"
                        on:click=move |_| {
                            request
                                .run(
                                    Pending::Example(
                                        Box::new(Authored {
                                            formula: "=SEQUENCE(3,2)".to_owned(),
                                            ..Authored::default()
                                        }),
                                    ),
                                )
                        }
                    >
                        "Array"
                    </button>
                    <button
                        data-onecalc="example-lambda"
                        on:click=move |_| {
                            request
                                .run(
                                    Pending::Example(
                                        Box::new(Authored {
                                            formula: "=LAMBDA(x,x*2)(21)".to_owned(),
                                            ..Authored::default()
                                        }),
                                    ),
                                )
                        }
                    >
                        "LAMBDA"
                    </button>
                    <button
                        data-onecalc="example-missing"
                        on:click=move |_| {
                            request
                                .run(
                                    Pending::Example(
                                        Box::new(Authored {
                                            formula: "=Z99+1".to_owned(),
                                            ..Authored::default()
                                        }),
                                    ),
                                )
                        }
                    >
                        "Missing input"
                    </button>
                </div>
            </details>
            // Outside the collapsed file panel: a person who opens a macro file sees at once that its
            // VBA does not run until enabled.
            <Show when=move || {
                macros_view.get() != MacrosView::Enabled || !macro_notice.get().is_empty()
            }>
                <p role="alert" data-onecalc="macros-bar">
                    {move || {
                        match macros_view.get() {
                            MacrosView::Enabled => macro_notice.get(),
                            MacrosView::Blocked => format!(
                                "Macros are blocked. {}; its VBA project is held and not run. Warning: unblocking lets its macros run with your access to files and the network; unblock only a file you trust.",
                                block_reason.get()
                            ),
                            MacrosView::Disabled => format!(
                                "Macros are disabled for this file: its VBA project is kept and saved, but nothing in it runs."
                            ),
                        }
                    }}
                    " "
                    <Show when=move || macros_view.get() == MacrosView::Disabled>
                        <button
                            data-onecalc="macros-enable"
                            type="button"
                            on:click=move |_| call(
                                Request::EnableMacros,
                                Box::new(move |reply| on_reply.run(reply)),
                            )
                        >
                            "Enable macros"
                        </button>
                    </Show>
                    <Show when=move || macros_view.get() == MacrosView::Blocked>
                        <button
                            data-onecalc="macros-unblock"
                            type="button"
                            on:click=move |_| call(
                                Request::UnblockMacros,
                                Box::new(move |reply| on_reply.run(reply)),
                            )
                        >
                            "Unblock and enable"
                        </button>
                    </Show>
                </p>
            </Show>
            // A file's formula names the program that gives it live data. Nothing starts that before the person says so.
            <Show when=move || shown.with(|shown| !shown.held_servers.is_empty())>
                <p role="alert" data-onecalc="rtd-bar">
                    {move || format!(
                        "Live data is held back. This file's formula asks to start {}, which runs a program on this computer.",
                        shown.with(|shown| shown.held_servers.join(", ")),
                    )}
                    " "
                    <button
                        data-onecalc="rtd-allow"
                        type="button"
                        on:click=move |_| call(
                            Request::AllowRtd,
                            Box::new(move |reply| match reply {
                                Reply::Accepted => vba_generation.update(|generation| *generation += 1),
                                other => on_reply.run(other),
                            }),
                        )
                    >
                        "Allow"
                    </button>
                </p>
            </Show>
            // The macro security level, always visible and changeable here (dc-15dk); a level pinned
            // by --trust-macros or DNACALC_TRUST_ALL_MACROS says so and cannot change.
            <p data-onecalc="macro-security-line">
                {move || {
                    let policy = macro_policy.get();
                    if policy.pinned().is_some() {
                        policy.summary()
                    } else {
                        "Macro security: ".to_owned()
                    }
                }}
                <select
                    data-onecalc="macro-security"
                    aria-label="Macro security level"
                    hidden=move || macro_policy.get().pinned().is_some()
                    prop:value=move || macro_policy.get().level().key()
                    on:change=move |ev| {
                        if let Some(level) =
                            crate::MacroSecurity::parse(&event_target_value(&ev))
                        {
                            call(
                                Request::SetMacroSecurity { level },
                                Box::new(move |reply| on_reply.run(reply)),
                            );
                        }
                    }
                >
                    <option value="off">"Off"</option>
                    <option value="guarded">"Guarded"</option>
                    <option value="unguarded">"Unguarded"</option>
                </select>
            </p>
            <dialog
                class="oc-session-dialog"
                node_ref=file_dialog
                data-onecalc="file-dialog"
                aria-labelledby="oc-replace-title"
                on:cancel=move |ev: leptos::ev::Event| {
                    ev.prevent_default();
                    keep();
                }
            >
                <h2 id="oc-replace-title">"Replace unsaved changes?"</h2>
                <p>"Save this session first to keep its formula and inputs."</p>
                <button data-onecalc="file-keep" autofocus on:click=move |_| keep()>
                    "Keep editing"
                </button>
                <button data-onecalc="file-replace" on:click=move |_| replace()>
                    "Replace session"
                </button>
            </dialog>

            <div class="oc-row">
                <div class="oc-col">
                    {assist
                        .anchored_field(
                            Signal::derive(move || {
                                shown
                                    .with(|shown| {
                                        shown
                                            .diagnostic_spans
                                            .iter()
                                            .map(|&(start, len)| TextSpan::new(start, len))
                                            .collect()
                                    })
                            }),
                            Some(on_key),
                            2,
                            "=SUM(A1:A3)",
                        )} <p class="oc-prov" role="status" data-onecalc="part-status">
                        {move || assist.part_status().get()}
                    </p> {move || {
                        match detach::offer(&formula.get()) {
                            detach::Offer::Nothing => ().into_any(),
                            detach::Offer::Refused(why) => view! {
                                <div class="oc-prov" role="status" data-onecalc="detach-refused">
                                    <p>"This formula refers to cells outside the grid, and cannot be detached:"</p>
                                    <ul>
                                        {why.into_iter().map(|line| view! { <li>{line}</li> }).collect_view()}
                                    </ul>
                                </div>
                            }
                            .into_any(),
                            detach::Offer::Rewrite(rewrite) => {
                                let text = rewrite.formula.clone();
                                view! {
                                    <div data-onecalc="detach-offer">
                                        <p>
                                            "This formula refers to cells outside the grid. Detach turns each distinct reference into a named input to fill in:"
                                        </p>
                                        <pre data-onecalc="detach-rewrite">{rewrite.formula.clone()}</pre>
                                        <ul data-onecalc="detach-inputs">
                                            {rewrite
                                                .inputs
                                                .iter()
                                                .map(|input| {
                                                    view! {
                                                        <li>
                                                            {format!(
                                                                "{} = {} {} (was {}, used {}x)",
                                                                input.name,
                                                                if input.array { "an array" } else { "a value" },
                                                                input.placeholder,
                                                                input.reference,
                                                                input.uses,
                                                            )}
                                                        </li>
                                                    }
                                                })
                                                .collect_view()}
                                        </ul>
                                        <ul data-onecalc="detach-notes">
                                            {rewrite
                                                .notes
                                                .iter()
                                                .map(|note| view! { <li>{note.clone()}</li> })
                                                .collect_view()}
                                        </ul>
                                        <button
                                            data-onecalc="detach-apply"
                                            on:click=move |_| {
                                                batch(|| {
                                                    array_entry.set(None);
                                                    plain_entry.set(false);
                                                    formula.set(text.clone());
                                                    assist.start_edit(text.clone());
                                                });
                                            }
                                        >
                                            "Detach: apply this rewrite"
                                        </button>
                                    </div>
                                }
                                .into_any()
                            }
                        }
                    }} <p>
                        <span class="oc-prov" data-onecalc="array-formula" hidden=move || !braces()>
                            {move || format!("{{{}}}", formula.get())}
                        </span>
                        <span
                            class="oc-prov"
                            data-onecalc="plain-formula"
                            hidden=move || !plain_entry.get()
                        >
                            "A plain formula from a file: the legacy form, with implicit intersection. Editing it enters it in the dynamic form."
                        </span>
                        " entered in "
                        <input
                            data-onecalc="formula-cell"
                            type="text"
                            size="10"
                            aria-label="Formula cell"
                            prop:value=move || formula_cell.get()
                            on:input=move |ev| formula_cell.set(event_target_value(&ev))
                        />
                        " "
                        <span data-onecalc="formula-cell-status">
                            {move || shown.with(|shown| shown.formula_cell.clone())}
                        </span>
                    </p>
                    <section
                        class="oc-result"
                        data-onecalc="result-panel"
                        aria-labelledby="oc-result-title"
                    >
                        <header>
                            <h2 id="oc-result-title">"Result"</h2>
                            <span class="oc-result-state" data-onecalc="result-state">
                                {move || shown.with(|s| s.state.clone())}
                            </span>
                        </header>
                        <div
                            class="oc-primary-result"
                            data-onecalc="primary-result"
                            aria-live="polite"
                            node_ref=primary
                        >
                            {result_view}
                        </div>
                        <p class="oc-format-note" data-onecalc="format-note">
                            {move || shown.with(|s| s.format_note.clone())}
                        </p>
                        <ul class="oc-diags" data-onecalc="diagnostics">
                            {move || {
                                shown
                                    .with(|s| s.diagnostics.clone())
                                    .into_iter()
                                    .map(|line| view! { <li>{line}</li> })
                                    .collect_view()
                            }}
                        </ul>
                        <details class="oc-calculation-details" data-onecalc="result-details">
                            <summary>"Calculation details"</summary>
                            <p>
                                "Raw result: "
                                <output data-onecalc="result">
                                    {move || shown.with(|s| s.result.clone())}
                                </output>
                            </p>
                            <p class="oc-prov" data-onecalc="provenance">
                                {move || shown.with(|s| s.provenance.clone())}
                            </p>
                            <p class="oc-prov" data-onecalc="environment">
                                {move || {
                                    format!(
                                        "Dates use the {} system; {} numbers in {} format. NOW and TODAY read the page's clock. Evaluation uses calc-fml and calc-func.",
                                        if date_1904.get() { "1904" } else { "1900" },
                                        locale.get(),
                                        number_format.get(),
                                    )
                                }}
                            </p>
                            <ol class="oc-reads" data-onecalc="reads">
                                {move || {
                                    shown
                                        .with(|s| s.reads.clone())
                                        .into_iter()
                                        .map(|line| view! { <li>{line}</li> })
                                        .collect_view()
                                }}
                            </ol>
                        </details>
                    </section> {panels::effective_panel(shown)}
                    {trace_panel.view(assist, trace_identity, trace_start)}
                    <details class="oc-format-controls" data-onecalc="format-controls">
                        <summary data-onecalc="format-tools">"Format & locale"</summary>
                        <label>
                            "Locale"
                            <select
                                data-onecalc="locale"
                                prop:value=move || locale.get()
                                on:change=move |ev| locale.set(event_target_value(&ev))
                            >
                                {SessionOptions::LOCALES
                                    .into_iter()
                                    .map(|name| view! { <option value=name>{name}</option> })
                                    .collect_view()}
                            </select>
                        </label>
                        <label>
                            "Format"
                            <select
                                data-onecalc="format-picker"
                                prop:value=move || {
                                    let current = number_format.get();
                                    let profile = FormatProfile::for_culture(&locale.get())
                                        .expect("listed locale");
                                    if dna_formula_ui::result::format_choices(&profile)
                                        .iter()
                                        .any(|choice| choice.code == current)
                                    {
                                        current
                                    } else {
                                        "custom".to_owned()
                                    }
                                }
                                on:change=move |ev| {
                                    let code = event_target_value(&ev);
                                    if code != "custom" {
                                        number_format.set(code);
                                    }
                                }
                            >
                                <option value="custom" disabled=true>
                                    "Custom (type it below)"
                                </option>
                                {move || {
                                    let profile = FormatProfile::for_culture(&locale.get())
                                        .expect("listed locale");
                                    dna_formula_ui::result::format_choices(&profile)
                                        .into_iter()
                                        .map(|choice| {
                                            let text = format!(
                                                "{}: {} ({})",
                                                choice.group,
                                                choice.label,
                                                choice.code,
                                            );
                                            view! { <option value=choice.code>{text}</option> }
                                        })
                                        .collect_view()
                                }}
                            </select>
                        </label>
                        <label>
                            "Date system"
                            <select
                                data-onecalc="date-system"
                                prop:value=move || if date_1904.get() { "1904" } else { "1900" }
                                on:change=move |ev| date_1904.set(event_target_value(&ev) == "1904")
                            >
                                <option value="1900">
                                    "1900 (Excel for Windows, and the default)"
                                </option>
                                <option value="1904">"1904 (older Excel for Mac)"</option>
                            </select>
                        </label>
                        <label>
                            "Number format (selected locale)"
                            <input
                                data-onecalc="number-format"
                                list="oc-number-formats"
                                prop:value=move || number_format.get()
                                on:input=move |ev| number_format.set(event_target_value(&ev))
                            />
                        </label>
                        <datalist id="oc-number-formats">
                            {move || {
                                let p = FormatProfile::for_culture(&locale.get())
                                    .expect("listed locale");
                                [
                                    "General".to_owned(),
                                    format!("0{}00", p.decimal_separator),
                                    format!(
                                        "#{}##0{}00",
                                        p.thousands_separator,
                                        p.decimal_separator,
                                    ),
                                    format!("0{}00%", p.decimal_separator),
                                    "yyyy-mm-dd".to_owned(),
                                ]
                                    .into_iter()
                                    .map(|code| view! { <option value=code /> })
                                    .collect_view()
                            }}
                        </datalist>
                        <p class="oc-prov">
                            {move || {
                                let p = FormatProfile::for_culture(&locale.get())
                                    .expect("listed locale");
                                format!(
                                    "Number formats use the selected locale's separators, for example 0{}00. Changing locale keeps your format text; adjust its separators when needed.",
                                    p.decimal_separator,
                                )
                            }}
                        </p>
                        <p class="oc-prov">
                            "Formulas use English function names, commas between arguments and a dot for decimals. Numeric inputs also use a dot. Ctrl+Shift+Enter enters the formula as a legacy array formula, {=...}, as in Excel."
                        </p>
                    </details> {panels::formatting_panel(style)} {panels::cf_panel(cf_rules)} {panels::rule_lab_panel(shown)}
                    {panels::specimen_panel(specimen_codes, shown)}
                    {panels::colour_list()}
                    <details
                        class="oc-help-details"
                        data-onecalc="function-help-details"
                        prop:open=move || function_help_open.get()
                        on:toggle=move |ev| {
                            function_help_open
                                .set(
                                    event_target::<web_sys::HtmlElement>(&ev).has_attribute("open"),
                                )
                        }
                    >
                        <summary data-onecalc="function-help-tools">
                            "Function help · F1 in the formula"
                        </summary>
                        <p class="oc-prov">
                            "Help for the function the caret is in, or for the one chosen in the completion list."
                        </p>
                        {assist.help()}
                    </details>
                </div>
                <div class="oc-col">
                    <details
                        class="oc-panel oc-inputs-panel"
                        data-onecalc="inputs"
                        prop:open=move || inputs_open.get()
                        on:toggle=move |ev| {
                            inputs_open
                                .set(
                                    event_target::<web_sys::HtmlElement>(&ev).has_attribute("open"),
                                )
                        }
                    >
                        <summary data-onecalc="inputs-tools">
                            "Inputs · "
                            <span data-onecalc="inputs-count">
                                {move || {
                                    let filled = entries
                                        .with(|entries| {
                                            entries
                                                .iter()
                                                .filter(|entry| !entry.trim().is_empty())
                                                .count()
                                        });
                                    if filled == 0 {
                                        "no values entered".to_owned()
                                    } else {
                                        format!("{filled} cell(s) with values")
                                    }
                                }}
                            </span>
                        </summary>
                        <p class="oc-prov" data-onecalc="inputs-note">
                            {format!(
                                "The cells your formula can read: Sheet1!A1:{}. Type constants here, then refer to them, for example =SUM(A1:A3). With the caret in the formula, arrow keys or a click on a cell here put its reference in the formula. These cells are saved with the session file.",
                                grid::address(grid::ROWS, grid::COLUMNS),
                            )}
                        </p>
                        <div class="oc-gridwrap">
                            <table class="oc-grid" data-onecalc="grid">
                                <thead>
                                    <tr>
                                        <th></th>
                                        {grid_header}
                                    </tr>
                                </thead>
                                <tbody>{grid_body}</tbody>
                            </table>
                        </div>
                    </details>
                    <details class="oc-panel oc-vba-panel">
                        <summary data-onecalc="vba-tools">"VBA functions"</summary>
                        <textarea
                            data-onecalc="vba-source"
                            aria-label="VBA standard module"
                            rows="8"
                            class="oc-vba-source"
                            prop:value=move || vba_source.get()
                            on:input=move |ev| vba_source.set(event_target_value(&ev))
                        />
                        <button data-onecalc="vba-load" type="button" on:click=load_vba>
                            "Load module"
                        </button>
                        " "
                        <button data-onecalc="vba-clear" type="button" on:click=clear_vba>
                            "Unload module"
                        </button>
                        <p data-onecalc="vba-status">{move || vba_status.get()}</p>
                        <p
                            data-onecalc="vba-portability"
                            hidden=move || vba_portability.with(String::is_empty)
                        >
                            {move || vba_portability.get()}
                        </p>
                        <p class="oc-prov">
                            "Load the example, enter 40 in A1, then try =Module1.Add2(A1,2). Module state lasts until reload or unload. Each call stops at its execution budget. References can supply values, arrays or read-only Excel Range arguments; a write to a cell raises VBA error 1004, as in Excel, and calculation commands remain unsupported. Saving with a loaded module creates an .xlsm session. In an existing .xlsm session, the module updates the file’s VBA project."
                        </p>
                    </details>
                    <div class="oc-panel oc-catalogue" data-onecalc="catalogue-panel">
                        <h2>"Functions"</h2>
                        <input
                            type="search"
                            data-onecalc="function-filter"
                            placeholder="Find a function by name or description"
                            aria-label="Find a function"
                            size="34"
                            on:input=move |ev| filter.set(event_target_value(&ev))
                        />
                        {function_list}
                    </div>
                </div>
            </div>
        </section>
    }
}
