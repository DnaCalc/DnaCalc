use calc_skin::grid::Sheet;
use calc_skin::{Batch, Change, ModelChange, Stamp};
use dna_kit::{InputMode, Session};
use leptos::{leptos_dom::helpers::request_animation_frame, prelude::*, wasm_bindgen::JsCast};

pub(super) const COMMAND: &str = "sheet.rename";

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    sheet: Sheet,
    stamp: Stamp,
}

#[derive(Clone, Copy, Default)]
pub(super) struct SheetRename {
    target: RwSignal<Option<Target>>,
    text: RwSignal<String>,
}

impl SheetRename {
    pub(super) fn open(self, session: Session, sheet: Sheet) -> Result<(), String> {
        let context = session.context();
        if !session.layout().places("grid") || context.read_only
            || !matches!(context.mode, InputMode::Ready | InputMode::KeyTips)
        {
            return Err("Select an editable sheet to rename.".into());
        }
        if dna_kit::dialogs::protection::structure_protected(session) {
            return Err(dna_kit::dialogs::protection::STRUCTURE_LOCKED.into());
        }
        let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
        let name = session.summary().and_then(|book| {
            book.sheets.into_iter().find(|entry| entry.sheet == sheet)
        }).ok_or("The sheet is unavailable.")?.name;
        session.dismiss_key_tips();
        self.text.set(name);
        self.target.set(Some(Target { sheet, stamp }));
        Ok(())
    }

    pub(super) fn showing(self, session: Session, sheet: Sheet) -> bool {
        self.target.get().is_some_and(|target| {
            target.sheet == sheet && session.stamp().is_some_and(|stamp| stamp.workbook == target.stamp.workbook)
        })
    }

    pub(super) fn input(self, session: Session, stage: NodeRef<leptos::html::Main>) -> impl IntoView {
        let field = NodeRef::<leptos::html::Input>::new();
        Effect::new(move |_| {
            if let Some(field) = field.get() {
                request_animation_frame(move || {
                    if field.is_connected() {
                        let _ = field.focus();
                        let _ = field.set_selection_range(0, field.value().encode_utf16().count() as u32);
                    }
                });
            }
        });
        view! {
            <input node_ref=field type="text" data-dnacalc="sheet-rename-name" aria-label="Sheet name"
                prop:value=move || self.text.get()
                on:input=move |event| self.text.set(event_target_value(&event))
                on:keydown=move |event: leptos::ev::KeyboardEvent| {
                    event.stop_propagation();
                    if event.is_composing() {
                        return;
                    }
                    let Some(target) = self.target.get_untracked() else { return };
                    match event.key().as_str() {
                        "Escape" => {
                            event.prevent_default();
                            self.close(target, stage);
                        }
                        "Enter" => {
                            event.prevent_default();
                            self.commit(session, target, stage);
                        }
                        _ => {}
                    }
                } />
        }
    }

    fn commit(self, session: Session, target: Target, stage: NodeRef<leptos::html::Main>) {
        session.submit_then(Batch {
            id: String::new(),
            workbook: Some(target.stamp.workbook),
            base: Some(target.stamp.model),
            expects: Vec::new(),
            selection_seq: None,
            label: Some("Rename Sheet".into()),
            changes: vec![Change::Model(ModelChange::RenameSheet {
                sheet: target.sheet,
                name: self.text.get_untracked(),
            })],
        }, move || self.close(target, stage));
    }

    fn close(self, target: Target, stage: NodeRef<leptos::html::Main>) {
        if self.target.get_untracked() != Some(target) {
            return;
        }
        self.target.set(None);
        request_animation_frame(move || {
            if self.target.get_untracked().is_none() && let Some(stage) = stage.get_untracked() {
                let grid = stage.query_selector("[data-dnacalc=grid]").ok().flatten()
                    .and_then(|element| element.dyn_into::<leptos::web_sys::HtmlElement>().ok());
                if let Some(grid) = grid {
                    let _ = grid.focus();
                } else {
                    let _ = stage.focus();
                }
            }
        });
    }
}
