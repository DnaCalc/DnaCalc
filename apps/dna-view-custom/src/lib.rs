//! Custom: the view a `dna.view/1` document describes.
//!
//! It draws the document's work areas and panels from the public blocks, each as the document placed it. The
//! chrome around them is the shell's to draw, for whichever view has the focus.

use calc_skin::{BlockRef, PanelSide, ViewId};
use dna_kit::view::{Definition, PartContext, View};
use dna_kit::{Fit, Located, MountedView, Registry, Session, Slot, ViewSpec, dialog, dock};
use leptos::prelude::*;
use std::rc::Rc;

struct Custom(Rc<Definition>);

/// The part a block is given, as its document wrote it.
fn part(session: Session, block: &BlockRef) -> PartContext {
    let label = block.props.get("label").and_then(|label| label.as_str());
    PartContext {
        session,
        id: block.id.clone(),
        label: label.unwrap_or(&block.id).to_owned(),
        bind: block.bind.clone(),
        props: block.props.clone(),
    }
}

impl Custom {
    fn block(&self, session: Session, block: &BlockRef) -> AnyView {
        dock::view_block(&self.0, &block.block, part(session, block))
    }

    fn area(&self, session: Session, name: &'static str, block: &BlockRef) -> AnyView {
        view! { <div class="dna-custom-area" data-area=name data-part=block.id.clone()>{self.block(session, block)}</div> }
            .into_any()
    }

    fn panels(&self, session: Session, side: PanelSide) -> Vec<AnyView> {
        self.0.manifest.panels.iter().filter(|panel| panel.side == side).map(|panel| {
            let width = panel.width_px.map(|width| format!("{width}px"));
            view! {
                <aside class="dna-custom-panel" data-part=panel.id.clone() style:width=width>
                    {self.block(session, &panel.content)}
                </aside>
            }
            .into_any()
        }).collect()
    }
}

impl View for Custom {
    fn spec(&self) -> ViewSpec {
        let keymap = self.0.manifest.keymap.as_ref().map(|keymap| keymap.profile.clone());
        ViewSpec {
            id: self.0.id().clone(),
            title: self.0.manifest.name.clone().into(),
            profile: keymap.map_or("excel-365-win-en-us".into(), Into::into),
        }
    }

    fn cell_editor(&self) -> bool {
        self.0.places("grid")
    }

    fn fit(&self, _census: &calc_skin::query::Census) -> Fit {
        Fit::Whole
    }

    fn cancel_interaction(&self, session: Session) -> bool {
        session.cancel_stage()
    }

    fn mount(&self, session: Session) -> MountedView {
        let view = &self.0.manifest;
        // Beside another view it shows its main area alone.
        let companion = view.companion.as_ref().filter(|_| session.slot() == Slot::Stage);
        let ViewId(id) = view.id.clone();
        let areas: Vec<BlockRef> = std::iter::once(&view.stage).chain(companion).cloned().collect();
        let worksheet = if companion.is_some() || view.companion.is_none() { &self.0.stage } else { &self.0.alone }
            .iter().any(|block| block == "grid");
        // The worksheet brings its docked dialogs and its print preview, as it does in Classic.
        let docked = worksheet.then(|| view! {
            <Show when=move || session.has_focus()>{dialog::mount_docked(session)}</Show>
        });
        let print = (worksheet && view.stage.block != "print-preview").then(|| {
            session.blocks().get("print-preview").map(|_| {
                let block = BlockRef {
                    id: "print-preview".into(), block: "print-preview".into(),
                    props: Default::default(), bind: Default::default(),
                };
                self.block(session, &block)
            })
        });
        let body = view! {
            <div class="dna-custom-view" data-dnacalc="custom-view" data-view=id>
                {docked}
                <div class="dna-custom-areas">
                    {self.area(session, "stage", &view.stage)}
                    {companion.map(|block| self.area(session, "companion", block))}
                    {self.panels(session, PanelSide::Right)}
                </div>
                {self.panels(session, PanelSide::Bottom)}
                {print}
            </div>
        };
        let shown: Vec<String> = areas.iter().map(|block| block.block.clone()).collect();
        MountedView {
            body: body.into_any(),
            locate: Box::new(move |selection| {
                areas.iter()
                    .map(|block| session.located_in(&part(session, block), &block.block, selection))
                    .find(|located| *located != Located::Absent)
                    .unwrap_or(Located::Absent)
            }),
            reveal: Box::new(move |target| shown.iter().for_each(|block| session.reveal_in(block, target))),
        }
    }
}

/// Lets a window open view documents.
pub fn install(registry: &mut Registry) {
    registry.custom_view(|definition| Rc::new(Custom(definition)));
}
