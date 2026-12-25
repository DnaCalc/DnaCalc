//! The skin a window has on, a trial of another, and the text of a skin or a view.

use super::{arranging, command_button};
use dna_kit::ribbon;
use dna_kit::arrange::{self, suggest};
use calc_skin::{
    Batch, Change, Coverage, Level, Page, PresentationChange, SkinManifest, TryOnPayload, ViewId, ViewManifest, WorkbookId,
};
use dna_kit::{DockSide, dock, Invocation, Live, Seam, Session, ViewCommand, commands::CommandId};
use dna_skin_runtime::commands::takes_skin;
use dna_skin_runtime::skin::{self, Document};
use dna_skin_runtime::starters::{self, Starter};
use leptos::prelude::*;

pub(super) const OPEN: &str = "studio.open";
pub(super) const NEW_VIEW: &str = "studio.new-view";
const NAME_VIEW: &str = "studio.name-view";
pub(super) const EDIT_VIEW: &str = "studio.edit-view";
pub(super) const COPY_VIEW: &str = "studio.copy-view";
pub(super) const RENEW_RIBBON: &str = "studio.renew-ribbon";
pub(super) const TRY: &str = "studio.try-on";
const SUGGEST: &str = "studio.apply-accessible-colours";
const TRY_FILE: &str = "studio.try-file";
const TRY_AGENT: &str = "studio.try-agent";
const DISCARD_AGENT: &str = "studio.discard-agent";
const KEEP_FILE: &str = "studio.keep-file";
const KEEP_ME: &str = "studio.keep-me";
pub(super) const CLEAR_PROFILE: &str = "studio.clear-personal-skin";
#[cfg(target_arch = "wasm32")]
const PROFILE_STORAGE: &str = "dna.workbook-skin/1";
#[cfg(target_arch = "wasm32")]
const COLORS_STORAGE: &str = "dna.workbook-colors/1";
const DISCARD: &str = "studio.discard";
const MAKE_VIEW: &str = "studio.make-view";
const CLOSE: &str = "studio.close";
const RESTORE_CLASSIC: &str = "studio.restore-classic";
pub(super) const PAGES: &str = "studio.pages";
const OPEN_PAGE: &str = "studio.open-page";
const CLOSE_PAGES: &str = "studio.close-pages";

#[derive(Clone, PartialEq)]
struct Appearance {
    manifest: Box<SkinManifest>,
    style: String,
}

impl Appearance {
    fn parse(source: &str) -> Result<Self, String> {
        Self::from_skin(skin::validate(source)?)
    }

    fn from_skin(validated: skin::Validated) -> Result<Self, String> {
        let style = validated
            .inline_style()
            .ok_or("Choose a dna.skin/1 declaration")?;
        let Document::Skin(manifest) = validated.document else {
            return Err("Choose a dna.skin/1 declaration".into());
        };
        if manifest.level != Level::Workbook {
            return Err("Choose a workbook skin in this Studio".into());
        }
        Ok(Self { manifest, style })
    }
}

/// A view the person has just begun, until they try it on. Its ID follows its name for that long.
#[derive(Clone, PartialEq)]
struct Fresh {
    starter: Starter,
    /// The name the person gave it, which another starting point keeps.
    name: Option<String>,
    /// The text before any change by hand. Such a change ends the choice of a starting point.
    source: String,
}

/// The view that a text describes, when it is one.
fn read_view(source: &str) -> Option<ViewManifest> {
    serde_json::from_str(source).ok()
}

pub(super) fn write_view(view: &ViewManifest) -> String {
    serde_json::to_string_pretty(view).expect("a view is plain data")
}

fn begin(session: Session, starter: Starter, name: Option<String>) -> Result<Fresh, String> {
    let wanted = starters::wanted_id(name.as_deref().unwrap_or(starter.label()));
    let mut view = starter.view(arrange::free_view_id(session, &wanted.0)?);
    if let Some(name) = &name {
        view.name.clone_from(name);
    }
    Ok(Fresh { starter, name, source: write_view(&view) })
}

/// Tries on a view that has everything of the skin that a view can have.
fn make_view(session: Session, skin: &SkinManifest) -> Result<(), String> {
    let id = arrange::free_view_id(session, &format!("custom.{}", skin.id))?;
    let (view, lost) = skin::as_view(skin, id);
    suggest::try_view(session, view, lost)
}

#[derive(Clone, PartialEq)]
struct Preview {
    workbook: WorkbookId,
    appearance: Appearance,
}

#[derive(Clone, PartialEq)]
struct FileSkin {
    workbook: WorkbookId,
    declaration: Option<SkinManifest>,
    issue: Option<String>,
}

#[derive(Clone, Copy)]
pub(super) struct Studio {
    editor: RwSignal<bool>,
    /// How wide the panel is, in CSS pixels. It keeps its width while the window is open.
    width: RwSignal<f64>,
    source: RwSignal<String>,
    fresh: RwSignal<Option<Fresh>>,
    error: RwSignal<Option<String>>,
    pages: RwSignal<Option<(WorkbookId, Option<String>)>>,
    offer: RwSignal<Option<FileSkin>>,
    preview: RwSignal<Option<Preview>>,
    kept_file: RwSignal<Option<Preview>>,
    personal: RwSignal<Option<Appearance>>,
    /// The colors the person chose in Customize. They stand over a kept skin until another skin is kept.
    colors: RwSignal<Option<Appearance>>,
    /// What was said about the Excel settings file whose changes the view being begun has taken.
    excel_file: RwSignal<Option<Vec<String>>>,
}

impl Studio {
    pub(super) fn new() -> Self {
        Self {
            editor: RwSignal::new(false),
            width: RwSignal::new(512.0),
            source: RwSignal::new(String::new()),
            fresh: RwSignal::new(None),
            error: RwSignal::new(None),
            pages: RwSignal::new(None),
            offer: RwSignal::new(None),
            preview: RwSignal::new(None),
            kept_file: RwSignal::new(None),
            personal: RwSignal::new(None),
            colors: RwSignal::new(None),
            excel_file: RwSignal::new(None),
        }
    }

    pub(super) fn follow_workbook(self, session: Session) {
        let workbook = Memo::new(move |_| session.stamp().map(|stamp| stamp.workbook));
        Effect::new(move |previous: Option<Option<WorkbookId>>| {
            let workbook = workbook.get();
            if previous.is_none() {
                self.personal.set(read_profile().ok().flatten());
                self.colors.set(read_colors().and_then(|base| plain_colors(&base).ok()));
            }
            if previous.flatten() != workbook {
                self.pages.set(None);
                self.preview.set(None);
                self.kept_file.set(None);
                self.offer.update(|offer| {
                    if offer
                        .as_ref()
                        .is_some_and(|offer| Some(offer.workbook) != workbook)
                    {
                        *offer = None;
                    }
                });
                self.source.set(String::new());
                self.editor.set(false);
                self.error.set(None);
                if workbook.is_some()
                    && let Err(error) = self.restore_chords(session)
                {
                    self.personal.set(None);
                    self.error.set(Some(error));
                }
            }
            workbook
        });
    }

    pub(super) fn follow_file_skin(self, session: Session) {
        Effect::new(move |previous: Option<Option<FileSkin>>| {
            let previous = previous.flatten();
            let Some(workbook) = session.stamp().map(|stamp| stamp.workbook) else {
                return previous;
            };
            let Live::Ready(answer) = session.view_part() else {
                return previous;
            };
            if answer.stamp.workbook != workbook || answer.coverage != Coverage::Complete {
                return previous;
            }
            let file = FileSkin {
                workbook,
                declaration: answer.body.skin,
                issue: answer.body.skin_issue,
            };
            if previous.as_ref() != Some(&file) {
                let kept = self.kept_file.get_untracked();
                let active = kept.as_ref().is_some_and(|kept| {
                    kept.workbook == workbook
                        && file.declaration.as_ref() == Some(&*kept.appearance.manifest)
                });
                if !active && kept.is_some() {
                    self.kept_file.set(None);
                    if self.preview.with_untracked(Option::is_none) {
                        let _ = self.restore_chords(session);
                    }
                }
                self.offer.set(
                    (!active && (file.declaration.is_some() || file.issue.is_some()))
                        .then(|| file.clone()),
                );
            }
            Some(file)
        });
    }

    pub(super) fn install(self, session: Session) {
        session.install(vec![
            ViewCommand::global(OPEN, "Edit colors as text", &[], move |_| {
                // The button that opens the panel closes it too. Its text stays.
                if self.editor.get_untracked() {
                    self.close(session);
                } else {
                    self.editor.set(true);
                }
                Ok(())
            }),
            ViewCommand::global(NEW_VIEW, "New Custom view", &[], move |invocation| {
                let starter = match invocation.args.as_str() {
                    Some(key) => Starter::named(key).ok_or_else(|| format!("A view cannot start from {key}"))?,
                    None => Starter::ALL[0],
                };
                // Another starting point for the view that is being begun keeps its name.
                let name = self.fresh.get_untracked().filter(|_| self.editor.get_untracked()).and_then(|fresh| fresh.name);
                let fresh = begin(session, starter, name)?;
                self.open(fresh.source.clone());
                self.fresh.set(Some(fresh));
                self.excel_file.set(None);
                Ok(())
            })
            .args(dna_kit::commands::Args::Schema(serde_json::json!({
                "type": ["null", "string"],
                "enum": std::iter::once(serde_json::Value::Null).chain(Starter::ALL.map(|starter| starter.key().into())).collect::<Vec<_>>(),
            }))),
            ViewCommand::global(NAME_VIEW, "Name the view in the Studio", &[], move |invocation| {
                self.name_view(session, invocation.args.as_str().unwrap_or_default())
            })
            .args(dna_kit::commands::Args::Schema(serde_json::json!({ "type": "string" }))),
            ViewCommand::global(EDIT_VIEW, "Edit this view", &[], move |invocation| {
                let view = invocation.args.as_str().map_or_else(|| untrack(|| session.view()), |id| ViewId(id.into()));
                // A view of DNA Calc's own that nobody changed yet starts from what it is as it came.
                let document = untrack(|| session.view_document(&view)).map(|document| document.source.clone())
                    .or_else(|| arrange::as_it_came(session, &view))
                    .ok_or_else(|| format!("{} is part of DNA Calc and has no document to edit", untrack(|| session.view_name(&view))))?;
                self.open(write_view(&document));
                Ok(())
            })
            .args(dna_kit::commands::Args::Schema(serde_json::json!({ "type": ["null", "string"] }))),
            ViewCommand::global(COPY_VIEW, "New view that starts as this view", &[], move |_| {
                let view = untrack(|| session.view());
                let document = untrack(|| session.view_document(&view)).map(|document| document.source.clone())
                    .or_else(|| arrange::as_it_came(session, &view));
                let Some(document) = document else {
                    // The grid with its ribbon is a starting point already. The other views that came with
                    // DNA Calc have no document yet.
                    if view.0 == calc_skin::Arrangement::CLASSIC {
                        return session.run(&Invocation { command: CommandId::new(NEW_VIEW), args: Starter::ExcelRibbon.key().into() })
                            .map_err(|_| session.notice().into());
                    }
                    return Err(format!("{} cannot be copied yet", untrack(|| session.view_name(&view))).into());
                };
                let mut copy = document;
                copy.name = format!("{} copy", copy.name);
                copy.id = arrange::free_view_id(session, &starters::wanted_id(&copy.name).0)?;
                self.open(write_view(&copy));
                Ok(())
            }),
            ViewCommand::global(RENEW_RIBBON, "Take the new Excel ribbon", &[], move |_| {
                if !self.editor.get_untracked() {
                    session.command(EDIT_VIEW).map_err(|_| session.notice())?;
                }
                let mut view = read_view(&self.source.get_untracked()).ok_or("Open a view first")?;
                let new = view.chrome.ribbon.as_ref().and_then(ribbon::renewal).ok_or("This view has the newest Excel ribbon")?;
                view.chrome.ribbon = Some(new.ribbon);
                self.source.set(write_view(&view));
                Ok(())
            }),
            ViewCommand::global(SUGGEST, "Apply suggested accessible values", &[], move |_| {
                let source = self.source.get_untracked();
                let revised = skin::accessible_draft(&source).ok_or("There is no checked replacement for this draft")?;
                self.source.set(revised);
                self.error.set(None);
                Ok(())
            }),
            ViewCommand::global(TRY, "Try on a skin", &[], move |invocation| {
                let source = match &invocation.args {
                    serde_json::Value::Null => self.source.get_untracked(),
                    serde_json::Value::String(source) => source.clone(),
                    source => {
                        serde_json::to_string_pretty(source).map_err(|error| error.to_string())?
                    }
                };
                self.preview_source(session, source)
            })
            .args(dna_kit::commands::Args::Any)
            .when("!editing"),
            ViewCommand::global(TRY_FILE, "Try on the workbook skin", &[], move |_| {
                let workbook = session
                    .stamp()
                    .ok_or("The workbook is unavailable")?
                    .workbook;
                let skin = self
                    .offer
                    .get_untracked()
                    .filter(|offer| offer.workbook == workbook)
                    .and_then(|offer| offer.declaration)
                    .ok_or("There is no workbook skin to try")?;
                let source =
                    serde_json::to_string_pretty(&skin).map_err(|error| error.to_string())?;
                self.preview_source(session, source)?;
                self.offer.set(None);
                Ok(())
            })
            .when("!editing"),
            ViewCommand::global(TRY_AGENT, "Try on the agent proposal", &[], move |_| {
                let offer = session
                    .take_look_offer()
                    .ok_or("There is no agent proposal to try")?;
                match offer.look {
                    TryOnPayload::Skin(skin) => {
                        let source = serde_json::to_string_pretty(&skin)
                            .map_err(|error| error.to_string())?;
                        self.preview_source(session, source)
                    }
                    TryOnPayload::Page(page) => self.preview_app_page(session, &page),
                }
            })
            .when("!editing"),
            ViewCommand::global(
                DISCARD_AGENT,
                "Discard the agent proposal",
                &[],
                move |_| {
                    session.take_look_offer();
                    Ok(())
                },
            ),
            ViewCommand::global(KEEP_FILE, "Keep skin for file", &[], move |_| {
                self.keep_file(session)
            })
            .when("!editing && writable"),
            ViewCommand::global(KEEP_ME, "Keep skin for me", &[], move |_| {
                self.keep_personal(session)
            })
            .when("!editing"),
            ViewCommand::global(CLEAR_PROFILE, "Clear my saved skin", &[], move |_| {
                write_profile(None)?;
                self.personal.set(None);
                if self.preview.with_untracked(Option::is_none) {
                    self.restore_chords(session)?;
                }
                Ok(())
            })
            .when("!editing"),
            ViewCommand::global(DISCARD, "Discard the skin preview", &[], move |_| {
                self.discard(session)
            }),
            ViewCommand::global(MAKE_VIEW, "Make a view of the skin", &[], move |_| {
                let skin = self.appearance_untracked().ok_or("Try on a skin first")?;
                make_view(session, &skin)?;
                // The skin stays where it is kept, and a trial of it stays in the editor's text.
                self.discard(session)
            }).when("!editing"),
            ViewCommand::global(PAGES, "Workbook pages", &[], move |_| {
                let workbook = session.stamp().ok_or("Open a workbook first")?.workbook;
                self.pages.set(Some((workbook, None)));
                Ok(())
            }).when("!editing"),
            ViewCommand::global(OPEN_PAGE, "Open a workbook page", &[], move |invocation| {
                let workbook = session.stamp().ok_or("Open a workbook first")?.workbook;
                let id = invocation.args.as_str().ok_or("Choose a workbook page")?;
                if !session.skin_pages().contains_key(id) {
                    return Err("The workbook page is unavailable".into());
                }
                self.pages.set(Some((workbook, Some(id.into()))));
                Ok(())
            })
            .args(dna_kit::commands::Args::Schema(serde_json::json!({ "type": "string" }))).when("!editing"),
            ViewCommand::global(CLOSE_PAGES, "Close workbook pages", &[], move |_| {
                self.pages.set(None);
                Ok(())
            }),
            ViewCommand::global(RESTORE_CLASSIC, "Restore Classic", &[], move |_| {
                if untrack(|| suggest::trial(session)).is_some() {
                    suggest::discard(session);
                }
                session.set_skin_layer(None)?;
                self.preview.set(None);
                self.kept_file.set(None);
                self.personal.set(None);
                self.offer.set(None);
                self.editor.set(false);
                let classic = ViewId(calc_skin::Arrangement::CLASSIC.into());
                if session.offers(&classic) {
                    session.show(classic);
                }
                Ok(())
            }).when("!editing"),
            ViewCommand::global(CLOSE, "Close the text", &[], move |_| {
                self.close(session);
                Ok(())
            }),
        ]);
    }

    /// Closes the panel and gives the keys back to the sheet. The text stays for the next time.
    pub(super) fn close(self, session: Session) {
        self.editor.set(false);
        if let Some(stage) = session.local::<super::sheet_tabs::StageNode>().0.get_untracked() {
            let _ = stage.focus();
        }
    }

    /// Shows a text to edit. It is no longer the view that was being begun.
    fn open(self, source: String) {
        self.source.set(source);
        self.fresh.set(None);
        self.error.set(None);
        self.editor.set(true);
    }

    /// Asks the host to read a person's Excel settings file and gives the view being begun its changes.
    fn include_excel(self, session: Session, name: &str, bytes: Vec<u8>) {
        let exported = name.rsplit('.').next().is_some_and(|ending| ending.eq_ignore_ascii_case("exportedUI"));
        let format = if exported { calc_skin::CustomizationFormat::ExportedUi } else { calc_skin::CustomizationFormat::OfficeUi };
        session.read_customization(format, bytes, move |result| {
            let taken = result.map_err(dna_kit::refusal_text).and_then(|file| self.take_excel(&file));
            self.error.set(taken.err());
        });
    }

    /// Puts the Excel ribbon as a settings file changes it into the view that is being begun from the Excel
    /// ribbon. The copy starts from Excel's ribbon again, so a second file replaces the first.
    fn take_excel(self, file: &calc_skin::UiCustomization) -> Result<(), String> {
        let mut fresh = self.fresh.get_untracked().filter(|fresh| fresh.starter == Starter::ExcelRibbon)
            .ok_or("Start a new view from the Excel ribbon first")?;
        if fresh.source != self.source.get_untracked() {
            return Err("The view's text was changed by hand; start the view again to take a settings file".into());
        }
        let mut view = read_view(&fresh.source).ok_or("The text is not a view yet")?;
        let (ribbon, notes) = ribbon::settings::excel_with(file);
        view.chrome.ribbon = Some(ribbon);
        fresh.source = write_view(&view);
        self.source.set(fresh.source.clone());
        self.fresh.set(Some(fresh));
        self.excel_file.set(Some(notes));
        Ok(())
    }

    /// Gives the view in the text a name. Until a new view is tried on its ID follows; later it stays.
    fn name_view(self, session: Session, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("A view needs a name".into());
        }
        let mut view = read_view(&self.source.get_untracked()).ok_or("The text is not a view yet")?;
        let mut fresh = self.fresh.get_untracked();
        view.name = name.into();
        if fresh.is_some() {
            view.id = arrange::free_view_id(session, &starters::wanted_id(name).0)?;
        }
        let source = write_view(&view);
        if let Some(fresh) = &mut fresh {
            fresh.name = Some(name.into());
            if fresh.source == self.source.get_untracked() {
                fresh.source.clone_from(&source);
            }
        }
        self.source.set(source);
        self.fresh.set(fresh);
        Ok(())
    }

    fn preview_source(self, session: Session, source: String) -> Result<(), String> {
        self.try_on(session, source).inspect_err(|reason| {
            self.error.set(Some(reason.clone()));
            self.editor.set(true);
        })
    }

    fn try_on(self, session: Session, source: String) -> Result<(), String> {
        let workbook = session
            .stamp()
            .ok_or("Open a workbook to try on a skin")?
            .workbook;
        self.source.set(source.clone());
        let validated = session.validate_declaration(&source)?;
        if let Document::Page(page) = &validated.document {
            return self.preview_app_page(session, page);
        }
        if let Document::View(view) = &validated.document {
            self.source.set(serde_json::to_string_pretty(view).map_err(|error| error.to_string())?);
            suggest::try_view(session, (**view).clone(), Vec::new())?;
            self.fresh.set(None);
            self.error.set(None);
            self.editor.set(false);
            return Ok(());
        }
        let appearance = Appearance::from_skin(validated)?;
        session.set_skin_layer(Some(&appearance.manifest))?;
        self.preview.set(Some(Preview {
            workbook,
            appearance,
        }));
        self.error.set(None);
        self.editor.set(false);
        Ok(())
    }

    fn preview_app_page(self, session: Session, page: &Page) -> Result<(), String> {
        let args = serde_json::to_value(page).map_err(|error| error.to_string())?;
        session
            .run(&Invocation {
                command: CommandId::new(dna_kit::page::TRY_APP_PAGE),
                args,
            })
            .map_err(|_| session.notice())?;
        self.error.set(None);
        self.editor.set(false);
        Ok(())
    }

    fn keep_file(self, session: Session) -> Result<(), String> {
        if !matches!(session.seam(), Seam::Idle) {
            return Err("Finish the current change before keeping the skin".into());
        }
        let stamp = session.stamp().ok_or("The workbook is unavailable")?;
        let preview = self
            .preview
            .get_untracked()
            .filter(|preview| preview.workbook == stamp.workbook)
            .ok_or("Try on a skin before keeping it")?;
        let skin = preview.appearance.manifest.clone();
        if matches!(session.view_part(), Live::Ready(answer)
            if answer.stamp.workbook == stamp.workbook
                && answer.stamp.view == stamp.view
                && answer.coverage == Coverage::Complete
                && answer.body.skin.as_ref() == Some(&*skin))
        {
            self.accept_file(preview);
            return Ok(());
        }
        let change = Batch {
            id: String::new(),
            workbook: Some(stamp.workbook),
            base: Some(stamp.model),
            expects: Vec::new(),
            selection_seq: None,
            label: Some(format!("Kept skin {} for file", skin.name)),
            changes: vec![Change::Presentation(PresentationChange::KeepSkin {
                skin,
                expect_view_rev: stamp.view,
            })],
        };
        session.submit_then(change, move || self.accept_file(preview));
        Ok(())
    }

    fn accept_file(self, preview: Preview) {
        self.colors.set(None);
        let _ = write_colors(None);
        self.kept_file.set(Some(preview.clone()));
        if self
            .preview
            .with_untracked(|current| current.as_ref() == Some(&preview))
        {
            self.preview.set(None);
        }
        self.offer.set(None);
    }

    fn keep_personal(self, session: Session) -> Result<(), String> {
        let workbook = session
            .stamp()
            .ok_or("The workbook is unavailable")?
            .workbook;
        let preview = self
            .preview
            .get_untracked()
            .filter(|preview| preview.workbook == workbook)
            .ok_or("Try on a skin before keeping it")?;
        if !preview.appearance.manifest.pages.is_empty() {
            return Err("Keep pages with the workbook that owns their bindings".into());
        }
        write_profile(Some(&preview.appearance.manifest))?;
        self.personal.set(Some(preview.appearance));
        self.colors.set(None);
        let _ = write_colors(None);
        self.kept_file.set(None);
        self.preview.set(None);
        self.offer.set(None);
        Ok(())
    }

    /// Reinstall the appearance underneath the temporary trial.
    fn restore_chords(self, session: Session) -> Result<(), String> {
        let file = self.kept_file.get_untracked();
        let personal = self.personal.get_untracked();
        let baseline = file
            .as_ref()
            .map(|skin| &skin.appearance)
            .or(personal.as_ref());
        session
            .set_skin_layer(baseline.map(|skin| &*skin.manifest))
    }

    fn discard(self, session: Session) -> Result<(), String> {
        if self.preview.with_untracked(Option::is_some) {
            self.restore_chords(session)?;
            self.preview.set(None);
            self.error.set(None);
        }
        self.offer.set(None);
        Ok(())
    }

    pub(super) fn escape(self, session: Session) -> bool {
        if self.editor.get_untracked() {
            self.close(session);
            return true;
        }
        if self.pages.with_untracked(Option::is_some) {
            self.pages.set(None);
            return true;
        }
        if self.preview.with_untracked(Option::is_none)
            && untrack(|| session.look_offer().is_some())
        {
            let _ = session.command(DISCARD_AGENT);
            return true;
        }
        if self.offer.with_untracked(Option::is_some)
            || self.preview.with_untracked(Option::is_some)
        {
            let _ = session.command(DISCARD);
            return true;
        }
        false
    }

    fn appearance<T>(self, read: impl Fn(&Appearance) -> T) -> Option<T> {
        self.preview
            .with(|preview| preview.as_ref().map(|trial| read(&trial.appearance)))
            .or_else(|| {
                self.kept_file
                    .with(|file| file.as_ref().map(|kept| read(&kept.appearance)))
            })
            .or_else(|| self.personal.with(|personal| personal.as_ref().map(&read)))
    }

    /// The skin the window has on, for the person or for the file, when Classic leaves out a part of it.
    pub(super) fn cut_skin(self) -> Option<SkinManifest> {
        self.appearance(|skin| (*skin.manifest).clone()).filter(|skin| !skin::left_out(skin).is_empty())
    }

    fn appearance_untracked(self) -> Option<SkinManifest> {
        untrack(|| self.appearance(|skin| (*skin.manifest).clone()))
    }

    /// What a skin says of the colors: the one that is tried on, else the person's plain choice, else a kept one.
    fn coloring<T>(self, read: impl Fn(&Appearance) -> T) -> Option<T> {
        self.preview.with(|preview| preview.as_ref().map(|trial| read(&trial.appearance)))
            .or_else(|| self.colors.with(|colors| colors.as_ref().map(&read)))
            .or_else(|| self.appearance(read))
    }

    pub(super) fn style(self) -> Option<String> {
        self.coloring(|skin| skin.style.clone())
    }

    pub(super) fn theme(self) -> Option<String> {
        self.coloring(|skin| skin.manifest.theme.base.clone())
    }

    /// The theme the person chose in Customize, or none for the computer's own setting or a kept skin.
    pub(super) fn colors(self) -> Option<String> {
        self.colors.with(|colors| colors.as_ref().map(|colors| colors.manifest.theme.base.clone()))
    }

    /// Chooses the colors of the window, from now on.
    pub(super) fn choose_colors(self, base: Option<&str>) -> Result<(), String> {
        if untrack(|| self.trying()) {
            return Err("Keep or discard the skin you are trying on first.".into());
        }
        let colors = base.map(plain_colors).transpose()?;
        write_colors(base)?;
        self.colors.set(colors);
        Ok(())
    }

    /// The name of the skin that was kept for the workbook or for the person.
    pub(super) fn kept_skin(self) -> Option<String> {
        self.kept_file.with(|file| file.as_ref().map(|kept| kept.appearance.manifest.name.clone()))
            .or_else(|| self.personal.with(|personal| personal.as_ref().map(|skin| skin.manifest.name.clone())))
    }

    pub(super) fn has_personal_skin(self) -> bool {
        self.personal.with(Option::is_some)
    }

    pub(super) fn density(self) -> Option<String> {
        self.appearance(|skin| skin.manifest.theme.density.clone())
    }

    pub(super) fn compact_deck(self, session: Session) -> bool {
        takes_skin(&session.view()) && self.appearance(|skin| skin.manifest.shell.deck.as_deref() == Some("compact"))
            .unwrap_or(false)
    }

    pub(super) fn editing(self) -> bool {
        self.editor.get()
    }

    pub(super) fn trying(self) -> bool {
        self.preview.with(Option::is_some)
    }

    pub(super) fn banner(self, session: Session) -> impl IntoView {
        move || {
            if let Some(preview) = self.preview.get() {
                let left_out = skin::left_out(&preview.appearance.manifest);
                let more = !left_out.is_empty();
                let classic = if more {
                    format!("Classic takes its look and leaves out {}", left_out.join(", "))
                } else {
                    "Changes the look alone".into()
                };
                view! {
                    <aside class="dna-skin-banner" data-dnacalc="skin-try-on" aria-label="Skin preview">
                        <strong>{format!("Trying {}", preview.appearance.manifest.name)}</strong>
                        <span>{classic}</span>
                        <small>"Presentation only · 0 cells, formulas or names changed"</small>
                        {command_button(session, KEEP_FILE, "Keep for file")}
                        {command_button(session, KEEP_ME, "Keep for me")}
                        {more.then(|| command_button(session, MAKE_VIEW, "Make a view of it"))}
                        {command_button(session, OPEN, "Edit")}
                        {command_button(session, DISCARD, "Discard")}
                        {command_button(session, RESTORE_CLASSIC, "Restore Classic")}
                    </aside>
                }.into_any()
            } else if let Some(offer) = session.look_offer() {
                let title = match offer.look {
                    TryOnPayload::Skin(manifest) => manifest.name.clone(),
                    TryOnPayload::Page(page) => page.title.clone(),
                };
                view! {
                    <aside class="dna-skin-banner" data-dnacalc="agent-look-offer" aria-label="Agent proposal">
                        <strong>{title}</strong>
                        <span>{offer.agent}</span>
                        {command_button(session, TRY_AGENT, "Try on")}
                        {command_button(session, DISCARD_AGENT, "Discard")}
                    </aside>
                }.into_any()
            } else if let Some(offer) = self.offer.get() {
                let name = offer.declaration.as_ref().map(|skin| skin.name.clone());
                view! {
                    <aside class="dna-skin-banner" data-dnacalc="skin-offer" aria-label="Workbook skin">
                        <strong>{name.clone().unwrap_or_else(|| "Workbook skin".into())}</strong>
                        {offer.issue.map(|issue| view! { <span role="alert">{issue}</span> })}
                        {name.map(|_| command_button(session, TRY_FILE, "Try on"))}
                        {command_button(session, DISCARD, "Discard")}
                    </aside>
                }.into_any()
            } else {
                ().into_any()
            }
        }
    }

    pub(super) fn page_drawer(self, session: Session) -> impl IntoView {
        let open = Memo::new(move |_| {
            self.pages.get().filter(|(workbook, _)| {
                session.stamp().is_some_and(|stamp| stamp.workbook == *workbook)
            })
        });
        let declarations = Memo::new(move |_| {
            open.with(Option::is_some).then(|| session.skin_pages())
        });
        view! {
            <Show when=move || open.with(Option::is_some)>
                <aside class="dna-book-details dna-book-page-drawer" aria-label="Workbook pages">
                    <header>
                        <h2>"Workbook pages"</h2>
                        {command_button(session, CLOSE_PAGES, "Close")}
                    </header>
                    {move || declarations.get().into_iter().flatten().map(|(id, page)| {
                        let selected = id.clone();
                        view! {
                            <button type="button" data-command=OPEN_PAGE data-page=id
                                on:click=move |_| {
                                    let _ = session.run(&Invocation {
                                        command: CommandId::new(OPEN_PAGE),
                                        args: serde_json::Value::String(selected.clone()),
                                    });
                                }>{page.title}</button>
                        }
                    }).collect_view()}
                    {move || {
                        let (_, Some(id)) = open.get()? else { return None };
                        let page = declarations.with(|pages| pages.as_ref()?.get(&id).cloned())?;
                        Some(view! {
                            <button type="button" data-command=dock::PLACE on:click=move |_| {
                                let _ = session.run(&Invocation {
                                    command: CommandId::new(dock::PLACE),
                                    args: serde_json::json!({ "panel": id, "side": "right" }),
                                });
                            }>"Dock on the right"</button>
                            {render_skin_page(session, page)}
                        })
                    }}
                </aside>
            </Show>
        }
    }

    pub(super) fn dock_pages(self, session: Session, side: DockSide) -> impl IntoView {
        let pages = Memo::new(move |_| {
            session.skin_pages().into_iter().filter_map(|(id, page)| {
                let placed = dock::placed(session, &id).filter(|placed| placed.side == side)?;
                Some((id, page, placed))
            }).collect::<Vec<_>>()
        });
        move || pages.get().into_iter().map(|(id, page, placed)| view! {
            <aside class="dna-skin-docked-page" data-panel=id.clone() style:width=placed.width_style()>
                {dock::controls(session, &id, side)}
                {render_skin_page(session, page)}
            </aside>
        }).collect_view()
    }

    pub(super) fn editor(self, session: Session) -> impl IntoView {
        let source_field = NodeRef::<leptos::html::Textarea>::new();
        let sizing = RwSignal::new(None::<(f64, f64)>);
        let draft = Memo::new(move |_| self.source.with(|source| read_view(source).map(|_| ())));
        Effect::new(move |_| {
            if let Some(field) = source_field.get() {
                let _ = field.focus();
            }
        });
        view! {
            <Show when=move || self.editor.get()>
                <aside class="dna-book-details dna-skin-studio" data-dnacalc="skin-studio" aria-label="Edit as text"
                    class:is-sizing=move || sizing.with(Option::is_some)
                    style:flex-basis=move || format!("{}px", self.width.get())
                    on:keydown=move |event: leptos::ev::KeyboardEvent| {
                        // A text field keeps its keys, so the window never hears Escape from one.
                        if event.key() == "Escape" && !event.is_composing() {
                            event.prevent_default();
                            event.stop_propagation();
                            self.close(session);
                        }
                    }>
                    {dna_kit::office_panes::pane_edge("studio-edge", self.width, sizing, || {})}
                    <header>
                        <h2>{move || if draft.with(Option::is_some) { "View as text" } else { "Colors as text" }}</h2>
                        <button type="button" data-command=CLOSE on:click=move |_| { let _ = session.command(CLOSE); }>
                            {move || if self.fresh.with(Option::is_some) { "Cancel" } else { "Close" }}
                        </button>
                    </header>
                    <div class="dna-skin-studio-body">
                    {self.starting_point(session)}
                    {self.view_details(session)}
                    <label>{move || if draft.with(Option::is_some) { "View JSON" } else { "Skin JSON" }}
                        <textarea data-dnacalc="skin-source" data-dna-action-field
                            node_ref=source_field spellcheck="false" rows="16"
                            prop:value=move || self.source.get()
                            on:input=move |event| {
                                                        self.source.set(event_target_value(&event));
                            }>
                        </textarea>
                    </label>
                    <p role="alert">{move || self.error.get()}</p>
                    {move || {
                        let source = self.source.get();
                        skin::review_theme(&source).ok().map(|report| {
                            let suggest = report.contrast.iter().any(|reading| !reading.passes())
                                && skin::accessible_draft(&source).is_some();
                            view! {
                                {contrast_review(report)}
                                {suggest.then(|| command_button(session, SUGGEST, "Apply suggested accessible values"))}
                            }
                        })
                    }}
                    {key_trial(session, self.source)}
                    {command_button(session, TRY, "Try on")}
                    {command_button(session, "proposal.open", "Agent trail")}
                    {move || self.personal.with(Option::is_some).then(|| {
                        command_button(session, CLEAR_PROFILE, "Clear my saved skin")
                    })}
                    </div>
                </aside>
            </Show>
        }
    }

    /// What a view that is being begun starts from. A change of its text by hand settles that.
    fn starting_point(self, session: Session) -> impl IntoView {
        let chosen = Memo::new(move |_| self.fresh.with(|fresh| fresh.as_ref().map(|fresh| fresh.starter)));
        let settled = Memo::new(move |_| self.fresh.with(|fresh| fresh.as_ref().is_some_and(|fresh| self.source.with(|source| *source != fresh.source))));
        move || chosen.get().map(|chosen| view! {
            <fieldset data-dnacalc="view-starters" disabled=move || settled.get()>
                <legend>"New Custom view: start from"</legend>
                {Starter::ALL.map(|starter| view! {
                    <label>
                        <input type="radio" name="dna-view-starter" data-dna-action-field data-starter=starter.key()
                            prop:checked=starter == chosen
                            on:change=move |_| {
                                let _ = session.run(&Invocation { command: CommandId::new(NEW_VIEW), args: starter.key().into() });
                            }/>
                        <strong>{starter.label()}</strong>" "<small>{starter.about()}</small>
                    </label>
                })}
                {(chosen == Starter::ExcelRibbon).then(|| view! {
                    <label>
                        "Include my Excel customizations "
                        <input type="file" accept=".officeUI,.exportedUI" data-dnacalc="include-excel-customizations"
                            on:change=move |event| arranging::read_bytes(&event, move |name, bytes| self.include_excel(session, &name, bytes))/>
                        <small>"Choose Excel.officeUI or a file exported from Excel's options. Its tabs, groups and names are taken; its toolbar is not."</small>
                    </label>
                    {move || self.excel_file.get().map(|notes| view! {
                        <div role="status" data-dnacalc="excel-customizations">
                            {if notes.is_empty() { "The file's changes are in this view." } else { "The file's changes are in this view, except:" }}
                            <ul>{notes.into_iter().map(|note| view! { <li>{note}</li> }).collect_view()}</ul>
                        </div>
                    })}
                })}
            </fieldset>
        })
    }

    /// The name of the view in the text, its file, and whether Excel's ribbon has changed since it was copied.
    fn view_details(self, session: Session) -> impl IntoView {
        let view = Memo::new(move |_| self.source.with(|source| read_view(source)));
        let named = Memo::new(move |_| view.with(|view| view.as_ref().map(|view| (view.id.0.clone(), view.name.clone()))));
        let renewal = Memo::new(move |_| view.with(|view| view.as_ref()?.chrome.ribbon.as_ref().and_then(ribbon::renewal).map(|new| new.edited)));
        view! {
            {move || named.get().map(|(id, name)| view! {
                <label>"Name "
                    <input type="text" data-dnacalc="view-name" data-dna-action-field prop:value=name
                        on:change=move |event| {
                            let _ = session.run(&Invocation { command: CommandId::new(NAME_VIEW), args: event_target_value(&event).into() });
                        }/>
                </label>
                <p><small data-dnacalc="view-id">{id.clone()}</small>" "
                    {move || arranging::download(&format!("{id}.dnaview.json"), &self.source.get(), "Export")}</p>
            })}
            {move || renewal.get().map(|edited| view! {
                <p role="status" data-dnacalc="ribbon-renewal">
                    "The Excel ribbon has changed since this view copied it. "
                    {edited.then_some("Taking the new one replaces the changes you made to yours. ")}
                    {command_button(session, RENEW_RIBBON, "Take the new Excel ribbon")}
                </p>
            })}
            <label>"Open a file "
                <input type="file" accept=".json,application/json" data-dnacalc="studio-file"
                    on:change=move |event| arranging::read_file(&event, move |text| self.open(text))/>
            </label>
        }
    }
}

fn render_skin_page(session: Session, page: Page) -> AnyView {
    if let Err(reason) = session.validate_page(&page) {
        return view! { <p role="alert">{reason}</p> }.into_any();
    }
    view! {
        <div data-dnacalc="skin-page">
            <dna_kit::page::PageRenderer session=session document=page/>
        </div>
    }.into_any()
}

fn key_trial(session: Session, draft: RwSignal<String>) -> impl IntoView {
    use dna_kit::InputMode;
    let mode = RwSignal::new(InputMode::Ready);
    let text = RwSignal::new(String::new());
    let result = RwSignal::new(None::<String>);
    view! {
        <details open>
            <summary>"Trial one cell's keys"</summary>
            <label>
                "Trial cell"
                <input data-dnacalc="skin-key-trial" data-dna-action-field
                    readonly=move || mode.get() == InputMode::Ready
                    prop:value=move || {
                        if mode.get() == InputMode::Ready { session.entry() } else { text.get() }
                    }
                    on:input=move |event| text.set(event_target_value(&event))
                    on:keydown=move |event: leptos::ev::KeyboardEvent| {
                        event.stop_propagation();
                        let input = super::key_input(&event);
                        let now = mode.get_untracked();
                        if now == InputMode::Edit && matches!(input.key.as_str(), "Escape" | "Enter") {
                            mode.set(InputMode::Ready);
                            result.set(None);
                            event.prevent_default();
                            return;
                        }
                        let trial = skin::validate(&draft.get_untracked()).and_then(|candidate| {
                            let view = match candidate.document {
                                // Classic keeps its own keys, so a skin's are tried in the view it can become.
                                Document::Skin(skin) => skin::as_view(&skin, ViewId("custom.trial".into())).0,
                                Document::View(view) => *view,
                                _ => return Err("Use a dna.skin/1 or dna.view/1 declaration for the key trial".into()),
                            };
                            session.trial_key(&view, &input, now)
                        });
                        match trial {
                            Ok(Some((command, _))) if command.as_str() == "grid.edit-cell" => {
                                text.set(untrack(|| session.entry()));
                                mode.set(InputMode::Edit);
                                result.set(None);
                                event.prevent_default();
                            }
                            Ok(Some((_, label))) => {
                                result.set(Some(label));
                                event.prevent_default();
                            }
                            Ok(None) if now == InputMode::Ready => result.set(None),
                            Ok(None) => (),
                            Err(reason) => result.set(Some(reason)),
                        }
                    }/>
            </label>
            <output data-dnacalc="skin-key-trial-mode">{move || mode.get().label()}</output>
            <p role="status">{move || result.get()}</p>
        </details>
    }
}

fn contrast_review(report: skin::ThemeReview) -> impl IntoView {
    let count = report.contrast.len();
    let failing = report
        .contrast
        .iter()
        .filter(|reading| !reading.passes())
        .count();
    let rows = report
        .contrast
        .into_iter()
        .filter(|reading| {
            !reading.passes()
                || (reading.theme == report.theme
                    && matches!(
                        (reading.foreground, reading.background),
                        ("ink" | "ink-2" | "ink-3", "paper" | "paper-2")
                            | ("accent-ink", "paper")
                            | ("chrome-ink" | "amber", "chrome")
                    ))
        })
        .map(|reading| {
            let pair = format!("{} on {}", reading.foreground, reading.background);
            let label = pair.clone();
            view! {
                <tr data-skin-contrast=pair data-contrast-pass=reading.passes().to_string()>
                    <th scope="row">{label}</th>
                    <td>{format!("{:.4}:1", reading.ratio)}</td>
                    <td>{format!("{:.1}:1", reading.minimum)}</td>
                    <td>{if reading.passes() { "Pass" } else { "Fail" }}</td>
                </tr>
            }
        })
        .collect_view();
    view! {
        <details class="dna-skin-contrast" open={failing > 0}>
            <summary>{format!("Contrast · {} of {count} pass", count - failing)}</summary>
            <table>
                <thead><tr><th>"Pair"</th><th>"Ratio"</th><th>"Minimum"</th><th>"Result"</th></tr></thead>
                <tbody>{rows}</tbody>
            </table>
        </details>
    }
}

/// One of the three sets of colors that DNA Calc has, as a skin that says nothing else.
fn plain_colors(base: &str) -> Result<Appearance, String> {
    let skin = serde_json::json!({
        "schema": "dna.skin/1", "id": "colors", "name": "Colors", "level": "workbook",
        "theme": { "base": base, "density": "working" },
    });
    Appearance::parse(&skin.to_string())
}

fn read_colors() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    return profile_storage().ok()?.get_item(COLORS_STORAGE).ok()?;
    #[cfg(not(target_arch = "wasm32"))]
    None
}

fn write_colors(base: Option<&str>) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        let storage = profile_storage()?;
        return match base {
            Some(base) => storage.set_item(COLORS_STORAGE, base),
            None => storage.remove_item(COLORS_STORAGE),
        }
        .map_err(|_| "Cannot save the colors".into());
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = base;
        Ok(())
    }
}

fn read_profile() -> Result<Option<Appearance>, String> {
    #[cfg(target_arch = "wasm32")]
    {
        let source = profile_storage()?
            .get_item(PROFILE_STORAGE)
            .map_err(|_| "Cannot read your saved skin")?;
        return source.as_deref().map(Appearance::parse).transpose();
    }
    #[cfg(not(target_arch = "wasm32"))]
    Ok(None)
}

fn write_profile(manifest: Option<&SkinManifest>) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        let storage = profile_storage()?;
        return match manifest {
            Some(manifest) => {
                let source = serde_json::to_string(manifest).map_err(|error| error.to_string())?;
                storage
                    .set_item(PROFILE_STORAGE, &source)
                    .map_err(|_| "Cannot save your skin".into())
            }
            None => storage
                .remove_item(PROFILE_STORAGE)
                .map_err(|_| "Cannot clear your saved skin".into()),
        };
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = manifest;
        Err("This carrier has no personal skin storage".into())
    }
}

#[cfg(target_arch = "wasm32")]
fn profile_storage() -> Result<web_sys::Storage, String> {
    window()
        .local_storage()
        .ok()
        .flatten()
        .ok_or_else(|| "Personal skin storage is unavailable".into())
}
