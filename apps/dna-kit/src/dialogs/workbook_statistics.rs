//! Workbook Statistics: what the active worksheet and the workbook hold.

use crate::dialog::{Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session, Watch};
use calc_skin::grid::Sheet;
use calc_skin::{ContentCounts, address, query};
use leptos::prelude::*;

const COUNTS: FieldId = "workbook-statistics.counts";

pub(super) static FAMILY: Family = Family {
    id: "workbook-statistics",
    command: "classic.workbook-statistics",
    label: "Workbook Statistics",
    chords: &["Ctrl+Shift+G"],
    when: "mode:ready",
    target: Target::selection,
    spec: |_| Spec {
        id: "workbook-statistics",
        title: "Workbook Statistics",
        accept: "OK",
        tabs: vec![Tab {
            id: "workbook-statistics",
            label: "Workbook Statistics",
            fields: vec![Field::new(COUNTS, "", Kind::Custom)],
        }],
    },
    begin: |session, target| {
        let Sheet(book, sheet) = target.sheet;
        session.local::<Local>().0.set(Some(session.watch(query::StatisticsOf { sheet: Sheet(book, sheet) })));
    },
    poll: |session, _, _: &mut State| match read(session) {
        Live::Ready(_) => Live::Ready(()),
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    },
    end: |session| {
        if let Some(watch) = session.local::<Local>().0.try_update(Option::take).flatten() {
            session.unwatch(watch);
        }
    },
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: |_, _, _| {},
    custom: counts,
    commit: |_, _| Ok(Commit::Nothing),
    done: Family::no_done,
    modal: true,
};

#[derive(Clone, Copy, Default)]
struct Local(RwSignal<Option<Watch<query::StatisticsOf>>>);

fn read(session: Session) -> Live<calc_skin::WorkbookStatistics> {
    match session.local::<Local>().0.get().map(|watch| session.read(watch)) {
        Some(Live::Ready(answer)) => Live::Ready(answer.body),
        Some(Live::Refused(reason)) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

/// The lines of one section. Cells, tables and formulas always have theirs; the rest only when there are some.
fn lines(counts: &ContentCounts) -> Vec<(&'static str, String)> {
    let always = ["Number of cells with data", "Number of tables", "Number of formulas"];
    [
        (always[0], counts.cells),
        (always[1], counts.tables),
        ("Number of PivotTables", counts.pivots),
        (always[2], counts.formulas),
        ("Number of charts", counts.charts),
        ("Number of images", counts.images),
        ("Number of form controls", counts.controls),
        ("Number of objects", counts.objects),
        ("Number of comments", counts.comments),
        ("Number of notes", counts.notes),
    ]
    .into_iter()
    .filter(|(name, count)| *count > 0 || always.contains(name))
    .map(|(name, count)| (name, count.to_string()))
    .collect()
}

fn counts(session: Session, _: FieldId) -> AnyView {
    let section = |name: &'static str, lines: Vec<(&'static str, String)>| view! {
        <section>
            <h3>{name}</h3>
            <dl>{lines.into_iter().map(|(name, value)| view! { <dt>{name}</dt><dd>{value}</dd> }).collect_view()}</dl>
        </section>
    };
    (move || match read(session) {
        Live::Ready(found) => {
            let end = found.end.map_or("A1".into(), |at| format!("{}{}", address::column_letters(at.3), at.2));
            let mut sheet = vec![("End of sheet", end)];
            sheet.extend(lines(&found.sheet));
            let mut book = vec![("Number of sheets", found.sheets.to_string())];
            book.extend(lines(&found.book));
            Some(view! {
                <div class="dna-statistics" data-dnacalc="statistics">
                    {section("Current Sheet", sheet)}
                    {section("Workbook", book)}
                </div>
            })
        }
        _ => None,
    })
    .into_any()
}
