//! Circle Invalid Data: a red circle around every cell of the worksheet that breaks its data validation rule. A circle
//! goes when its cell keeps the rule, or with Clear Validation Circles. The window keeps them; the workbook does not.

use calc_skin::{WorkbookId, address, grid::{Area, Key, Sheet}, query};
use dna_kit::{Session, ViewCommand};
use leptos::{leptos_dom::helpers::request_animation_frame, prelude::*, wasm_bindgen::JsCast};

#[derive(Clone, Copy, Default)]
struct Circles(RwSignal<Vec<(WorkbookId, Key)>>);

fn on(sheet: Sheet) -> impl Fn(&(WorkbookId, Key)) -> bool {
    move |(_, at)| Sheet(at.0, at.1) == sheet
}

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> [ViewCommand; 2] {
    let circles = session.mounted::<Circles>().0;
    [
        ViewCommand::new(view, "grid.circle-invalid-data", "Circle Invalid Data", &[], move |_| {
            let (stamp, at) = session.stamp().zip(session.active()).ok_or("Open a worksheet first.")?;
            let sheet = Sheet(at.0, at.1);
            session.ask_once(query::InvalidCellsOf { sheet }, move |answer| match answer {
                Ok(answer) => {
                    circles.update(|circles| {
                        circles.retain(|circle| circle.0 == stamp.workbook && !on(sheet)(circle));
                        circles.extend(answer.body.cells.iter().map(|at| (stamp.workbook, *at)));
                    });
                    if answer.body.truncated {
                        session.say("Only the first 10,000 cells with data validation were checked.");
                    }
                }
                Err(refusal) => session.refuse(refusal),
            });
            Ok(())
        })
        .when("mode:ready"),
        ViewCommand::new(view, "grid.clear-validation-circles", "Clear Validation Circles", &[], move |_| {
            let at = session.active().ok_or("Open a worksheet first.")?;
            circles.update(|circles| circles.retain(|circle| !on(Sheet(at.0, at.1))(circle)));
            Ok(())
        })
        .when("mode:ready"),
    ]
}

/// The circles of the cells that are drawn.
pub(super) fn layer(
    session: Session,
    content: NodeRef<leptos::html::Div>,
    page: Memo<Option<Area>>,
    worksheet: Memo<Option<super::VisibleWorksheet>>,
) -> impl IntoView {
    let circles = session.mounted::<Circles>().0;
    let drawn = RwSignal::new(Vec::<(String, [f64; 4])>::new());
    // A change of the workbook can put a circled cell right.
    let stamp = Memo::new(move |_| session.stamp());
    Effect::new(move |last: Option<Option<calc_skin::Stamp>>| {
        let now = stamp.get();
        let held = circles.get_untracked();
        if let (Some(Some(last)), Some(now)) = (last, now)
            && last != now
        {
            circles.update(|circles| circles.retain(|(book, _)| *book == now.workbook));
            let sheets: std::collections::BTreeSet<_> = held.iter().map(|(_, at)| Sheet(at.0, at.1)).collect();
            for sheet in sheets {
                session.ask_once(query::InvalidCellsOf { sheet }, move |answer| {
                    let Ok(answer) = answer else { return };
                    circles.update(|circles| {
                        circles.retain(|circle| !on(sheet)(circle) || answer.body.cells.contains(&circle.1));
                    });
                });
            }
        }
        now
    });
    Effect::new(move |_| {
        page.track();
        worksheet.track();
        session.mounted::<super::rows::Filled>().0.track();
        let sheet = session.active().map(|at| Sheet(at.0, at.1));
        let cells: Vec<Key> = circles.with(|circles| {
            circles.iter().filter(|circle| sheet.is_some_and(|sheet| on(sheet)(circle))).map(|circle| circle.1).collect()
        });
        if cells.is_empty() && drawn.with_untracked(Vec::is_empty) {
            return;
        }
        request_animation_frame(move || {
            let Some(content) = content.try_get_untracked().flatten() else { return };
            let _ = drawn.try_set(cells.into_iter().filter_map(|at| {
                let name = format!("{}{}", address::column_letters(at.3), at.2);
                let cell = content.query_selector(&format!("[data-cell='{name}']")).ok().flatten()?
                    .dyn_into::<leptos::web_sys::HtmlElement>().ok()?;
                let (width, height) = (f64::from(cell.offset_width()), f64::from(cell.offset_height()));
                let (left, top) = super::offset_within(cell, &content)?;
                Some((name, [left, top, width, height]))
            }).collect());
        });
    });
    view! {
        <div class="dna-invalid-circles">
            {move || drawn.get().into_iter().map(|(name, [left, top, width, height])| view! {
                <span class="dna-invalid-circle" role="img" data-circled=name.clone() aria-label=format!("Invalid data in {name}")
                    style:left=format!("{}px", left - 3.0) style:top=format!("{}px", top - 3.0)
                    style:width=format!("{}px", width + 6.0) style:height=format!("{}px", height + 6.0)/>
            }).collect_view()}
        </div>
    }
}
