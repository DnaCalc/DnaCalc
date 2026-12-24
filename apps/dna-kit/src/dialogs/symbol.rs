//! Symbol: a table of characters to put in the entry being typed, or at the end of the active cell's entry.

use crate::dialog::piece::Piece;
use crate::dialog::{self, Choice, Commit, Family, Field, FieldId, Kind, Own, Spec, State, Tab, Target, Value};
use crate::Live;
use dna_forms::{Captions, Event, Kind as Drawn, MenuItem, MenuRow};

const SUBSET: FieldId = "symbol.subset";
const TABLE: FieldId = "symbol.table";
const CODE: FieldId = "symbol.code";

/// Blocks of the Unicode Standard: name, first and last code point.
/// <https://www.unicode.org/Public/UCD/latest/ucd/Blocks.txt>
const SUBSETS: [(&str, u32, u32); 16] = [
    ("Basic Latin", 0x0020, 0x007E),
    ("Latin-1 Supplement", 0x00A1, 0x00FF),
    ("Latin Extended-A", 0x0100, 0x017F),
    ("Greek and Coptic", 0x0391, 0x03CE),
    ("Cyrillic", 0x0400, 0x045F),
    ("General Punctuation", 0x2010, 0x2027),
    ("Superscripts and Subscripts", 0x2070, 0x208E),
    ("Currency Symbols", 0x20A0, 0x20BF),
    ("Letterlike Symbols", 0x2100, 0x214B),
    ("Number Forms", 0x2150, 0x2189),
    ("Arrows", 0x2190, 0x21FF),
    ("Mathematical Operators", 0x2200, 0x22FF),
    ("Box Drawing", 0x2500, 0x257F),
    ("Geometric Shapes", 0x25A0, 0x25FF),
    ("Miscellaneous Symbols", 0x2600, 0x26FF),
    ("Dingbats", 0x2701, 0x27BF),
];

pub(super) static FAMILY: Family = Family {
    id: "symbol",
    command: "classic.symbol",
    label: "Symbol",
    chords: &[],
    when: super::insert_function::WHEN,
    target: Target::selection,
    spec: |_| Spec {
        id: "symbol",
        title: "Symbol",
        accept: "Insert",
        tabs: vec![Tab {
            id: "symbol",
            label: "Symbols",
            fields: vec![
                Field::new(SUBSET, "S&ubset:", Kind::DropDown(SUBSETS.iter().map(|(name, ..)| Choice::new(*name, *name)).collect())),
                Field::new(TABLE, "", Kind::Own(&CHARACTERS)),
                Field::new(CODE, "&Character code (hex):", Kind::Edit { max_length: 6 }),
            ],
        }],
    },
    begin: |_, _| {},
    poll: |_, _, state: &mut State| {
        state.set_choice(SUBSET, "Latin-1 Supplement");
        state.set_text(CODE, "00A9");
        Live::Ready(())
    },
    end: |_| {},
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: |_, _, _| {},
    commit: |state, _| chosen(state).map(|one| Commit::Symbol(one.into())).ok_or_else(|| "Enter the code of a character.".into()),
    done: Family::no_done,
    modal: true,
};

fn chosen(state: &State) -> Option<char> {
    let code = u32::from_str_radix(state.text(CODE).trim().trim_start_matches("U+"), 16).ok()?;
    char::from_u32(code).filter(|one| !one.is_control())
}

static CHARACTERS: Own = Own {
    hear: |session, event| if let Event::Chosen { row, .. } = event {
        dialog::change(session, CODE, Value::Text(row.clone()));
    },
    ..Own::drawn(|session| {
        const COLUMNS: usize = 16;
        const SIDE: f64 = 18.;
        let subset = dialog::read(session, |state| state.choice(SUBSET).map(str::to_owned)).flatten();
        let current = dialog::read(session, chosen).flatten();
        let mut piece = Piece::default();
        let Some((_, first, last)) = SUBSETS.iter().find(|(known, ..)| Some(*known) == subset.as_deref()) else { return piece };
        let rows: Vec<_> = (*first..=*last).filter_map(char::from_u32).map(|one| {
            let code = format!("{:04X}", one as u32);
            MenuRow::Picture(MenuItem {
                checked: current == Some(one),
                marks: vec![("data-symbol".into(), one.into()), ("aria-label".into(), format!("U+{code}"))],
                ..MenuItem::new(code, one)
            })
        }).collect();
        let kind = Drawn::Gallery { columns: COLUMNS, width: SIDE, height: SIDE, captions: Captions::Over };
        // Every subset gets the same room, and the longer ones scroll.
        let (width, _) = dna_forms::gallery_size(&rows, COLUMNS, SIDE, SIDE);
        let table = piece.put("table", kind, 0., 0., width + dna_forms::SCROLL_BAR, 160.);
        table.marks = vec![("aria-label".into(), "Characters".into())];
        table.menu = rows;
        piece
    })
};
