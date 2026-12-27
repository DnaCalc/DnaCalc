//! Text to Columns: where the texts of one column are cut, how each field is read, and where the fields go.
//!
//! Excel asks this in three steps. Here one dialog holds them, over a preview of the first rows.

use crate::dialog::piece::{BOX, Piece, known, picked};
use crate::dialog::{self, Choice, Commit, Family, Field, FieldId, Kind, Picks, Own, Spec, State, Tab, Target};
use crate::{Live, Session, Watch};
use calc_skin::grid::{Area, Key};
use calc_skin::{DateOrder, Interest, ModelChange, SplitColumn, TextSplit, query};
use dna_forms::{Choose, Event, Kind as Drawn, Value as Shown};
use leptos::prelude::*;

const TYPE: FieldId = "text-to-columns.type";
const TAB: FieldId = "text-to-columns.tab";
const SEMICOLON: FieldId = "text-to-columns.semicolon";
const COMMA: FieldId = "text-to-columns.comma";
const SPACE: FieldId = "text-to-columns.space";
const OTHER: FieldId = "text-to-columns.other";
const JOIN: FieldId = "text-to-columns.join";
const QUALIFIER: FieldId = "text-to-columns.qualifier";
const BREAKS: FieldId = "text-to-columns.breaks";
const PREVIEW: FieldId = "text-to-columns.preview";
const DESTINATION: FieldId = "text-to-columns.destination";
const REPLACE: FieldId = "text-to-columns.replace";
const FINISH: FieldId = "text-to-columns.finish";
const FIXED: &str = "fixed";
/// The rows of the preview.
const ROWS: u32 = 12;

pub(super) static FAMILY: Family = Family {
    id: "text-to-columns",
    command: "classic.text-to-columns",
    label: "Text to Columns",
    chords: &[],
    when: "mode:ready && writable",
    target,
    spec: |_| Spec {
        id: "text-to-columns",
        title: "Convert Text to Columns",
        accept: "Finish",
        tabs: vec![Tab {
            id: "text-to-columns",
            label: "Text to Columns",
            fields: vec![
                Field::new(TYPE, "Original data type", Kind::Options(vec![
                    Choice::new("delimited", "&Delimited"),
                    Choice::new(FIXED, "Fixed &width"),
                ])),
                Field::new(TAB, "&Tab", Kind::Check).in_group("Delimiters"),
                Field::new(SEMICOLON, "Se&micolon", Kind::Check).in_group("Delimiters"),
                Field::new(COMMA, "&Comma", Kind::Check).in_group("Delimiters"),
                Field::new(SPACE, "&Space", Kind::Check).in_group("Delimiters"),
                Field::new(OTHER, "&Other:", Kind::Edit { max_length: 1 }).in_group("Delimiters"),
                Field::new(JOIN, "T&reat consecutive delimiters as one", Kind::Check),
                Field::new(QUALIFIER, "Text &qualifier:", Kind::DropDown(vec![
                    Choice::new("\"", "\""),
                    Choice::new("'", "'"),
                    Choice::new("", "{none}"),
                ])),
                Field::new(BREAKS, "Cut after these num&bers of characters:", Kind::Edit { max_length: 255 }),
                Field::new(PREVIEW, "", Kind::Own(&CUT)),
                Field::new(DESTINATION, "D&estination:", Kind::Edit { max_length: 255 }).picks(Picks::Cells),
                Field::new(REPLACE, "Re&place what is already there", Kind::Check),
            ],
        }],
    },
    begin,
    poll,
    end,
    enabled: Family::always,
    shown: |state, field| match field {
        TAB | SEMICOLON | COMMA | SPACE | OTHER | JOIN | QUALIFIER => state.choice(TYPE) != Some(FIXED),
        BREAKS => state.choice(TYPE) == Some(FIXED),
        _ => true,
    },
    changed: Family::unlinked,
    press: Family::unlinked,
    act: |session, state, field| {
        if field == FINISH
            && let Err(reason) = finish(session, state)
        {
            dialog::say(session, reason);
        }
    },
    commit: |_, _| Ok(Commit::Press(FINISH)),
    done: Family::no_done,
    modal: true,
};

#[derive(Clone, Copy, Default)]
struct Local {
    rows: RwSignal<Option<Watch<query::Cells>>>,
    /// How each field is read, the rest being general.
    reads: RwSignal<Vec<SplitColumn>>,
    /// The first column in view.
    from: RwSignal<usize>,
}

fn target(session: Session) -> Result<Target, String> {
    let target = Target::selection(session)?;
    match target.areas.as_slice() {
        [Area(first, last)] if first.3 == last.3 => Ok(target),
        _ => Err("Select cells of one column. They are split one column at a time.".into()),
    }
}

fn begin(session: Session, target: &Target) {
    let local = session.local::<Local>();
    local.reads.set(Vec::new());
    local.from.set(0);
    let Area(first, last) = target.areas[0];
    let last = Key(last.0, last.1, last.2.min(first.2 + ROWS - 1), last.3);
    local.rows.set(Some(session.watch(query::Cells { interest: Interest::Area(Area(first, last)) })));
}

/// What the first rows show.
fn texts(session: Session) -> Live<Vec<String>> {
    let Some(watch) = session.local::<Local>().rows.get() else { return Live::Loading };
    match session.read(watch) {
        Live::Ready(answer) => {
            let mut cells = answer.body.cells;
            cells.sort_by_key(|cell| cell.at.2);
            Live::Ready(cells.into_iter().map(|cell| cell.text).filter(|text| !text.is_empty()).collect())
        }
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

fn poll(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let texts = match texts(session) {
        Live::Ready(texts) => texts,
        Live::Refused(reason) => return Live::Refused(reason),
        _ => return Live::Loading,
    };
    state.set_choice(TYPE, "delimited");
    state.set_flag(TAB, true);
    for field in [SEMICOLON, COMMA, SPACE, JOIN, REPLACE] {
        state.set_flag(field, false);
    }
    state.set_choice(QUALIFIER, "\"");
    let breaks = TextSplit::lined_up(texts.iter().map(String::as_str));
    state.set_text(BREAKS, breaks.iter().map(u16::to_string).collect::<Vec<_>>().join(", "));
    let first = target.areas[0].0;
    state.set_text(DESTINATION, super::absolute_area(Area(first, first)));
    Live::Ready(())
}

fn end(session: Session) {
    if let Some(watch) = session.local::<Local>().rows.try_update(Option::take).flatten() {
        session.unwatch(watch);
    }
}

fn split(state: &State) -> Result<TextSplit, String> {
    if state.choice(TYPE) == Some(FIXED) {
        let numbers = state.text(BREAKS).split([',', ';', ' ']).filter(|part| !part.is_empty());
        let mut breaks = numbers.map(|part| part.parse::<u16>().ok().filter(|at| *at > 0))
            .collect::<Option<Vec<_>>>()
            .ok_or("Enter whole numbers of characters, with commas between them.")?;
        breaks.sort_unstable();
        breaks.dedup();
        return Ok(TextSplit::Fixed { breaks });
    }
    let mut delimiters: String = [(TAB, '\t'), (SEMICOLON, ';'), (COMMA, ','), (SPACE, ' ')].into_iter()
        .filter(|(field, _)| state.flag(field) == Some(true)).map(|(_, delimiter)| delimiter).collect();
    delimiters.push_str(state.text(OTHER));
    Ok(TextSplit::Delimited {
        delimiters,
        join: state.flag(JOIN) == Some(true),
        qualifier: state.choice(QUALIFIER).and_then(|choice| choice.chars().next()),
    })
}

fn finish(session: Session, state: &State) -> Result<(), String> {
    let Some(target) = dialog::target(session) else { return Ok(()) };
    let split = split(state)?;
    let to = super::parse_range(state.text(DESTINATION), target.sheet).ok_or("Reference isn't valid.")?.0;
    let reads = session.local::<Local>().reads.get_untracked();
    let change = ModelChange::SplitText { column: target.areas[0], to, split, reads, replace: state.flag(REPLACE) == Some(true) };
    dialog::complete(session, Commit::Edit(target.batch("Text to Columns", change)))
}

fn read_name(read: SplitColumn) -> &'static str {
    match read {
        SplitColumn::General => "General",
        SplitColumn::Text => "Text",
        SplitColumn::Date(order) => DateOrder::ALL.iter().find(|(known, _)| *known == order).map_or("", |(_, name)| name),
        SplitColumn::Skip => "Skip",
    }
}

fn reads() -> impl Iterator<Item = (SplitColumn, String)> {
    [(SplitColumn::General, "General".to_owned()), (SplitColumn::Text, "Text".to_owned())].into_iter()
        .chain(DateOrder::ALL.iter().map(|(order, name)| (SplitColumn::Date(*order), format!("Date: {name}"))))
        .chain([(SplitColumn::Skip, "Do not import (skip)".to_owned())])
}

/// How many columns are in view.
const SHOWN: usize = 4;

/// The first rows as they will be cut, under a choice for each column.
static CUT: Own = Own {
    hear: |session, event| {
        let local = session.local::<Local>();
        match event {
            Event::Pressed { id } => local.from.update(|from| *from = if id == "later" { *from + SHOWN } else { from.saturating_sub(SHOWN) }),
            event => {
                let Some((id, row)) = picked(event) else { return };
                let column = id.strip_prefix("read").and_then(|column| column.parse::<usize>().ok());
                if let Some((column, (read, _))) = column.zip(reads().nth(row)) {
                    local.reads.update(|reads| {
                        if reads.len() <= column {
                            reads.resize(column + 1, SplitColumn::General);
                        }
                        reads[column] = read;
                    });
                }
            }
        }
    },
    ..Own::drawn(|session| {
        const WIDTH: f64 = 90.;
        let mut piece = Piece::default();
        let local = session.local::<Local>();
        let split = dialog::read(session, split).and_then(Result::ok);
        let rows: Vec<Vec<String>> = match (split, texts(session)) {
            (Some(split), Live::Ready(texts)) => texts.iter().map(|text| split.fields(text)).collect(),
            _ => Vec::new(),
        };
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        // Another separator can leave fewer columns than the one in view.
        let from = local.from.get().min(columns.saturating_sub(1) / SHOWN * SHOWN);
        let chosen = local.reads.get();
        let choices: Vec<_> = reads().collect();
        for column in from..columns.min(from + SHOWN) {
            let read = chosen.get(column).copied().unwrap_or_default();
            let place = 3. + (column - from) as f64 * WIDTH;
            let choice = piece.put(format!("read{column}"), Drawn::Drop, place, 0., WIDTH - 3., BOX);
            choice.items = choices.iter().map(|(_, label)| vec![label.clone()]).collect();
            choice.names = choices.iter().map(|(read, _)| read_name(*read).to_owned()).collect();
            choice.value = Shown::Rows(choices.iter().position(|(one, _)| *one == read).into_iter().collect());
            choice.marks = known("split-column");
            choice.marks.push(("data-column".into(), (column + 1).to_string()));
            choice.marks.push(("aria-label".into(), format!("Format of column {}", column + 1)));
        }
        let kind = Drawn::List { columns: vec![WIDTH; SHOWN], choose: Choose::One, marks: false };
        let list = piece.put("rows", kind, 0., BOX + 3., SHOWN as f64 * WIDTH + dna_forms::SCROLL_BAR + 6., dna_forms::list_height(9));
        list.items = rows.iter().map(|row| (from..from + SHOWN).map(|at| row.get(at).cloned().unwrap_or_default()).collect()).collect();
        list.tab_stop = false;
        list.marks = known("split-preview");
        list.marks.push(("aria-label".into(), "Data preview".into()));
        if columns > SHOWN {
            let (mut x, y) = (0., BOX + 105.);
            piece.button("earlier", "Earlier columns", &mut x, y).enabled = from > 0;
            piece.button("later", "Later columns", &mut x, y).enabled = from + SHOWN < columns;
            piece.text("which", &format!("Columns {} to {} of {columns}", from + 1, columns.min(from + SHOWN)), x, y + 4., false, 140.);
        }
        piece
    })
};
