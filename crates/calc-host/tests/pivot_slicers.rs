//! Slicers of PivotTables against Excel 16.0.20729 (`fixtures/pivot/slicers`, dc-p1ef1.17): its workbooks show the same
//! buttons and cells here, and every step from one of them to the next does too.

// Case names are fixed identities of the form `<bead>__<case>`.
#![allow(non_snake_case)]

use super::pivot_filters::cell;
use super::pivot_m5::{commit, refresh, saved, set_layout, set_layout_full};
use calc_doc_model::pivot::PivotTable;
use calc_doc_model::Slicer;
use calc_host::value::{CellKey, GridArea};
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, PackageRead, SkinIntent};
use std::collections::BTreeMap;
use std::sync::Arc;

const EXCEL: &str = include_str!("fixtures/pivot/slicers/excel.tsv");

macro_rules! files {
    ($($name:literal),* $(,)?) => { &[$(($name, include_bytes!(concat!("fixtures/pivot/slicers/", $name, ".xlsx")).as_slice())),*] };
}

const FILES: &[(&str, &[u8])] = files![
    "absent-cleared",
    "absent-comes-to-the-filters",
    "absent-comes-to-the-rows",
    "absent-leaves-again",
    "absent-made",
    "absent-one",
    "absent-other-choice",
    "gone-a-second-slicer-of-the-field",
    "gone-sheet-copied",
    "gone-slicers-deleted",
    "gone-table-cleared-away",
    "groups-months",
    "groups-one-month",
    "kinds-a-day",
    "kinds-a-number-that-is-a-value-too",
    "kinds-blank",
    "kinds-made",
    "page-one",
    "page-other-page",
    "refresh-a-new-region",
    "refresh-hide-gone",
    "refresh-show-gone",
    "refresh-the-chosen-are-gone",
    "rows-a-click-over-the-value-filter",
    "rows-cleared",
    "rows-label-filter",
    "rows-made",
    "rows-one",
    "rows-renamed-item",
    "rows-two",
    "rows-value-filter",
    "shared-after-that",
    "shared-both",
    "shared-first-disconnected",
    "shared-second-connected",
    "two-Bolts",
    "two-Region-data-first",
    "two-Region-down",
    "two-Region-in-place",
    "two-Region-up",
    "two-Region-without-a-mark",
    "two-and-East",
    "two-made",
    "two-without-data",
];

fn open(bytes: &[u8]) -> HostSession {
    let locale = calc_func::locale::format_profile(calc_func::locale::LocaleId::EnZa).with_separators(".", ",");
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes.to_vec()));
    HostSession::open(source, &OpenPolicy::default(), HostOptions { locale, ..HostOptions::default() }).unwrap()
}

fn file(name: &str) -> HostSession {
    open(FILES.iter().find(|file| file.0 == name).unwrap_or_else(|| panic!("no file {name}")).1)
}

/// The slicers of the workbook in the order of their caches' names, one for each cache.
fn slicers(book: &HostSession) -> BTreeMap<String, Slicer> {
    book.host().model().definitions().all_shapes().flat_map(|(_, shapes)| shapes)
        .filter_map(|shape| shape.slicer.as_deref()).map(|slicer| (slicer.cache.clone(), slicer.clone())).collect()
}

fn tables(book: &HostSession) -> Vec<PivotTable> {
    book.host().model().definitions().pivots().tables().cloned().collect()
}

/// What `book` shows, in the words of the script that asked Excel. The files of the grouped and the copied sheets are in
/// the same form.
fn shown(book: &HostSession) -> BTreeMap<String, String> {
    let mut all = BTreeMap::new();
    for (cache, slicer) in slicers(book) {
        let (items, filtered) = calc_host::pivot_slicer_items(book.host(), &slicer).unwrap();
        let words: Vec<String> = items.iter().map(|(_, item)| {
            let name = if item.value.is_none() { "(blank)" } else { &item.label };
            format!("{name}[{}{}]", if item.chosen { "S" } else { "" }, if item.has_data { "D" } else { "" })
        }).collect();
        let field = &slicer.pivot.as_ref().unwrap().field;
        let cleared = if filtered { "False" } else { "True" };
        all.insert(format!("cache {cache}"), format!("source {field}, filter cleared {cleared}, items {}: {}", items.len(), words.join(" ")));
    }
    for table in tables(book) {
        // The report filters stand above, with an empty row between.
        let (first, last) = (table.area.first(), table.area.last());
        let top = first.row().saturating_sub(table.page_fields.len() as u32 + 1).max(1);
        let rows = if table.page_fields.is_empty() { first.row() } else { top }..=last.row();
        let mut cells = Vec::new();
        for row in rows {
            for column in first.column()..=last.column() {
                let text = cell(book, CellKey::new(first.sheet(), row, column).unwrap());
                if !text.is_empty() {
                    cells.push(format!("{}{row}={text}", char::from(b'A' + column as u8 - 1)));
                }
            }
        }
        all.insert(format!("cells {}", table.name), cells.join(";"));
    }
    all
}

/// What Excel showed after `step`; names of cases and steps are joined as in the names of the files.
fn excel(step: &str) -> BTreeMap<String, String> {
    EXCEL.lines().map(|line| line.split('\t').collect::<Vec<_>>())
        .filter(|words| format!("{}-{}", words[0], words[1].replace(' ', "-")) == step)
        .map(|words| (words[2].to_owned(), words[3].to_owned())).collect()
}

fn compare(what: &str, step: &str, book: &HostSession, wrong: &mut Vec<String>) {
    let ours = shown(book);
    let theirs = excel(step);
    assert!(!theirs.is_empty(), "{step}");
    for (part, text) in &theirs {
        let own = ours.get(part).map_or("nothing", String::as_str);
        if own != text {
            wrong.push(format!("{what} {step}: {part}\n  Excel {text}\n  ours  {own}"));
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1_17__workbooks_of_excel_show_its_buttons_and_stay_so_when_read_again_and_saved() {
    let mut wrong = Vec::new();
    for (name, bytes) in FILES {
        // The lines of this one are of another form, and of a CrossFilterType that shows no marks at all.
        if matches!(*name, "gone-table-cleared-away" | "two-Region-without-a-mark") {
            continue;
        }
        let mut book = open(bytes);
        compare("opened", name, &book, &mut wrong);
        let before = slicers(&book);
        let again = open(&saved(&mut book));
        if slicers(&again) != before {
            wrong.push(format!("{name}: saved\n  {:?}\n  {before:?}", slicers(&again)));
        }
        if let Err(why) = refresh(&mut book) {
            wrong.push(format!("{name}: {why}"));
            continue;
        }
        compare("refreshed", name, &book, &mut wrong);
        let again = open(&saved(&mut book));
        compare("refreshed and saved", name, &again, &mut wrong);
        if slicers(&again) != slicers(&book) || tables(&again).iter().zip(tables(&book)).any(|(now, old)| now.slicers != old.slicers) {
            wrong.push(format!("{name}: refreshed and saved\n  {:?}\n  {:?}", slicers(&again), slicers(&book)));
        }
    }
    assert!(wrong.is_empty(), "{} differ\n{}", wrong.len(), wrong.join("\n"));
}

/// Shows the items with these names alone; all when there is none.
fn choose(book: &mut HostSession, field: &str, names: &[&str]) {
    let cache = format!("Slicer_{field}");
    let (items, _) = calc_host::pivot_slicer_items(book.host(), &slicers(book)[&cache]).unwrap();
    let chosen: Vec<u32> = items.iter().filter(|(_, item)| names.contains(&if item.value.is_none() { "(blank)" } else { item.label.as_str() })).map(|item| item.0).collect();
    assert_eq!(chosen.len(), names.len(), "{names:?}");
    let edits = calc_host::prepare_slicer_choice(book.host(), &cache, &chosen).unwrap();
    commit(book, edits);
}

fn connect(book: &mut HostSession, table: &str, connected: bool) {
    let part = tables(book).into_iter().find(|held| held.name == table).unwrap().part;
    let edits = calc_host::prepare_slicer_connection(book.host(), "Slicer_Region", &part, connected).unwrap();
    commit(book, edits);
    assert_eq!(calc_host::pivot_slicer_tables(book.host(), "Slicer_Region").any(|held| held.part == part), connected);
}

fn enter(book: &mut HostSession, row: u32, text: &str) {
    let sheet = book.host().model().sheets().iter().find(|sheet| sheet.name().text().to_string_lossy() == "Data").unwrap().id();
    assert!(book.dispatch(SkinIntent::EnterCell { at: CellKey::new(sheet, row, 1).unwrap(), text: text.into() }).accepted());
}

/// Insert > Slicer in the first PivotTable, for the fields at these places of its data.
fn insert(book: &mut HostSession, fields: &[u32]) -> Result<(), String> {
    let at = tables(book)[0].area.first();
    let corner = CellKey::new(at.sheet(), 2, 8).unwrap();
    let edits = book.prepare_new_slicers(at, fields, corner)?;
    commit(book, edits);
    Ok(())
}

fn delete(book: &mut HostSession) {
    let (sheet, id) = book.host().model().definitions().all_shapes().find_map(|(sheet, shapes)| Some((sheet, shapes.iter().find(|shape| shape.slicer.is_some())?.id))).unwrap();
    super::report_objects::shape(book, sheet, calc_host::ShapeChange::Delete { id });
}

type Step = (&'static str, &'static str, fn(&mut HostSession));

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1_17__clicks_and_changes_of_the_table_do_what_excel_does() {
    // The workbook a step begins with, the step whose answers it must give, and the step.
    let steps: &[Step] = &[
        ("rows-made", "rows-one", |book| choose(book, "Region", &["East"])),
        ("rows-one", "rows-two", |book| choose(book, "Region", &["East", "West"])),
        ("rows-two", "rows-none-left", |book| choose(book, "Region", &[])),
        ("rows-two", "rows-cleared", |book| choose(book, "Region", &["East", "West", "North", "South"])),
        ("rows-label-filter", "rows-a-click-over-the-label-filter", |book| choose(book, "Region", &["North"])),
        ("rows-value-filter", "rows-a-click-over-the-value-filter", |book| choose(book, "Region", &["South"])),
        ("rows-made", "rows-hidden-in-the-table", |book| {
            let at = tables(book)[0].area.first();
            let west = CellKey::new(at.sheet(), 10, 1).unwrap();
            let edits = calc_host::prepare_pivot_items(book.host(), west, &[GridArea::cell(west)], calc_host::PivotItemEdit::Hide).unwrap().unwrap();
            commit(book, edits);
        }),
        ("absent-made", "absent-one", |book| choose(book, "Product", &["Bolts"])),
        ("absent-one", "absent-refreshed", |book| refresh(book).unwrap()),
        ("absent-one", "absent-comes-to-the-rows", |book| set_layout(book, vec![0, 1], vec![2]).unwrap()),
        ("absent-comes-to-the-rows", "absent-leaves-again", |book| set_layout(book, vec![0], vec![2]).unwrap()),
        ("absent-leaves-again", "absent-comes-to-the-filters", |book| set_layout_full(book, vec![0], vec![2], vec![1], None).unwrap()),
        ("absent-comes-to-the-filters", "absent-other-choice", |book| choose(book, "Product", &["Nuts"])),
        ("absent-other-choice", "absent-cleared", |book| choose(book, "Product", &[])),
        ("page-one", "page-other-page", |book| choose(book, "Product", &["Nuts"])),
        ("page-other-page", "page-one", |book| choose(book, "Product", &["Bolts"])),
        ("page-other-page", "page-all-pages", |book| choose(book, "Product", &[])),
        ("two-made", "two-Bolts", |book| choose(book, "Product", &["Bolts"])),
        ("two-Bolts", "two-and-East", |book| choose(book, "Region", &["East"])),
        ("two-and-East", "two-without-data", |book| choose(book, "Region", &["North"])),
        ("two-Region-up", "two-all-cleared", |book| for field in ["Region", "Product", "Quarter"] { choose(book, field, &[]) }),
        ("shared-second-connected", "shared-both", |book| choose(book, "Region", &["West"])),
        ("shared-both", "shared-first-disconnected", |book| connect(book, "PTest", false)),
        ("shared-first-disconnected", "shared-after-that", |book| choose(book, "Region", &["South"])),
        ("shared-first-disconnected", "shared-both", |book| connect(book, "PTest", true)),
        ("rows-two", "refresh-a-new-region", |book| { enter(book, 8, "Center"); refresh(book).unwrap() }),
        ("refresh-hide-gone", "refresh-the-chosen-are-gone", |book| {
            for row in [2, 3, 4, 6, 7] { enter(book, row, "North") }
            refresh(book).unwrap();
        }),
        ("kinds-made", "kinds-blank", |book| choose(book, "Region", &["(blank)"])),
        ("kinds-blank", "kinds-a-number-that-is-a-value-too", |book| { choose(book, "Region", &[]); choose(book, "Amount", &["10"]) }),
        ("kinds-a-number-that-is-a-value-too", "kinds-a-day", |book| { choose(book, "Amount", &[]); choose(book, "Day", &["2024-01-15"]) }),
        ("groups-months", "groups-one-month", |book| choose(book, "Day", &["2024-01-15"])),
        ("gone-a-second-slicer-of-the-field", "gone-slicers-deleted", |book| { delete(book); delete(book); assert!(slicers(book).is_empty()) }),
        ("gone-slicers-deleted", "gone-made-again", |book| insert(book, &[0]).unwrap()),
        ("gone-slicers-deleted", "two-made", |book| {
            insert(book, &[0, 1, 2]).unwrap();
            choose(book, "Region", &[]);
        }),
        ("rows-made", "two-and-East", |book| {
            insert(book, &[1, 2]).unwrap();
            choose(book, "Product", &["Bolts"]);
            choose(book, "Region", &["East"]);
        }),
    ];
    let mut wrong = Vec::new();
    for (from, step, act) in steps {
        let mut book = file(from);
        act(&mut book);
        compare("after", step, &book, &mut wrong);
        let again = open(&saved(&mut book));
        compare("saved after", step, &again, &mut wrong);
        if slicers(&again) != slicers(&book) || tables(&again).iter().zip(tables(&book)).any(|(now, old)| now.slicers != old.slicers) {
            wrong.push(format!("{step}: saved\n  {:?}\n  {:?}", slicers(&again), slicers(&book)));
        }
    }
    assert!(wrong.is_empty(), "{} differ\n{}", wrong.len(), wrong.join("\n"));
}

/// What Excel does with a table that is cleared away, and what else can go under a slicer.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1_17__a_slicer_stays_with_its_choice_when_its_table_goes() {
    let text = |book: &HostSession| shown(book)["cache Slicer_Region"].clone();
    let mut book = file("rows-one");
    let edits = calc_host::prepare_pivot_delete(book.host(), tables(&book)[0].area.first()).unwrap();
    commit(&mut book, edits);
    assert!(tables(&book).is_empty());
    assert_eq!(text(&book), "source Region, filter cleared False, items 4: East[SD] North[D] South[D] West[D]");
    choose(&mut book, "Region", &["West"]);
    let west = "source Region, filter cleared False, items 4: East[D] North[D] South[D] West[SD]";
    assert_eq!(text(&book), west);
    let again = open(&saved(&mut book));
    assert_eq!(text(&again), west);
    assert_eq!(slicers(&again), slicers(&book));

    // A new slicer needs an item field, and a name of its own beside one of another table.
    let mut book = file("rows-one");
    assert_eq!(insert(&mut book, &[9]), Err("The PivotTable has no such field".into()));
    insert(&mut book, &[0]).unwrap();
    let names: Vec<_> = book.host().model().definitions().all_shapes().flat_map(|(_, shapes)| shapes)
        .filter_map(|shape| shape.slicer.as_ref()).map(|slicer| (slicer.name.clone(), slicer.cache.clone())).collect();
    assert_eq!(names, [("Region".to_owned(), "Slicer_Region".to_owned()), ("Region 1".to_owned(), "Slicer_Region".to_owned())]);
    // A click goes to both, and to the one table once.
    choose(&mut book, "Region", &["South"]);
    assert_eq!(shown(&book)["cells PTest"], "A5=Sum of Amount;B5=Column Labels;A6=Row Labels;B6=Q1;C6=Grand Total;A7=South;B7=9;C7=9;A8=Grand Total;B8=9;C8=9");
}
