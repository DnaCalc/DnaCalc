//! Grouped PivotTables of Excel 16.0.20729 (`fixtures/pivot/groups`, dc-2y7n7): what the file holds stays the same when
//! the source is read again.

// Case names are fixed identities of the form `<bead>__<case>`.
#![allow(non_snake_case)]

use super::pivot_filters::cell;
use calc_doc_model::pivot::PivotItem;
use calc_host::value::{CellKey, GridArea};
use calc_host::{GroupUnit, HostOptions, HostSession, MemorySource, OpenPolicy, PackageRead, PivotGroupEdit, PivotRanges, SessionCommand, SkinIntent, WorkbookCommand};
use std::sync::Arc;

use super::pivot_m5::saved;

fn open(bytes: &[u8]) -> HostSession {
    let locale = calc_func::locale::format_profile(calc_func::locale::LocaleId::EnZa).with_separators(".", ",");
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes.to_vec()));
    HostSession::open(source, &OpenPolicy::default(), HostOptions { locale, ..HostOptions::default() }).unwrap()
}

/// The cells of every PivotTable, and its lists of items.
fn shown(book: &HostSession) -> Vec<String> {
    let state = book.host().model().definitions().pivots();
    state.tables().flat_map(|table| {
        let (first, last) = (table.area.first(), table.area.last());
        let cells = (first.row()..=last.row()).map(move |row| {
            let line: Vec<_> = (first.column()..=last.column()).map(|column| cell(book, CellKey::new(first.sheet(), row, column).unwrap())).collect();
            format!("{row}: {}", line.join("|"))
        });
        let items = table.fields.iter().enumerate().filter(|(_, field)| !field.items.is_empty() && field.attributes.contains_key("axis")).map(|(at, field)| {
            format!("field {at}: {:?}", field.items.iter().map(|item| (item.index, item.hidden)).collect::<Vec<_>>())
        });
        cells.chain(items.collect::<Vec<_>>()).collect::<Vec<_>>()
    }).collect()
}

fn check(name: &str, bytes: &[u8]) -> Result<(), String> {
    let mut book = open(bytes);
    let before = shown(&book);
    let state = book.host().model().definitions().pivots();
    let (cache, table) = {
        let table = state.tables().next().unwrap();
        (state.caches.caches[&table.cache_id].clone(), table.clone())
    };
    if !cache.unsupported.is_empty() {
        return Err(format!("{name}: {:?}", cache.unsupported));
    }
    let receipt = book.dispatch(SkinIntent::Command(WorkbookCommand::PivotRefresh {
        sheet: table.area.sheet(), revision: book.host().revision().get(), part: table.part,
    }));
    if !receipt.accepted() {
        return Err(format!("{name}: {:?}", receipt.error));
    }
    let after = shown(&book);
    if before != after {
        let first = before.iter().zip(&after).find(|(a, b)| a != b);
        return Err(format!("{name}: {} lines, now {}: {first:?}", before.len(), after.len()));
    }
    let state = book.host().model().definitions().pivots();
    for (was, now) in cache.fields.iter().zip(&state.caches.caches[&table.cache_id].fields) {
        if was.group != now.group || was.group.as_ref().is_some_and(|group| group.base().is_some()) && was.items != now.items {
            return Err(format!("{name}: the group of {} is another", was.name));
        }
    }
    Ok(())
}

macro_rules! files {
    ($($name:literal),* $(,)?) => { [$(($name, include_bytes!(concat!("fixtures/pivot/groups/", $name, ".xlsx")).as_slice())),*] };
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2y7n7__groups_that_excel_saved_stay_when_the_source_is_read_again() {
    let wrong: Vec<String> = files![
        "date-days-7-grouped",
        "date-days-months-quarters-years-1-grouped",
        "date-with-empty-grouped",
        "time-seconds-minutes-hours-days-months-quarters-years-1-grouped",
        "bounds-3-grouped",
        "number-04-grouped",
        "number-14-grouped",
        "number-with-empty-grouped",
        "items-caption",
        "items-group-of-groups",
        "items-numbers-grouped",
        "items-two-fields-regions",
        "items-compact-date-too",
        "refresh-auto-days-7-refreshed",
        "refresh-auto-months-years-refreshed",
        "refresh-fixed-number-refreshed",
        "refresh-items-refreshed",
        "date-autogroup-grouped",
        "shared-grouped",
        "apart-months-by-value",
        "apart-months-years-to-columns",
        "after-hidden-grouped",
    ].into_iter().filter_map(|(name, bytes)| check(name, bytes).err()).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What the groups of the only cache are: the fields with their groups and the items of the grouped ones.
fn groups(book: &HostSession) -> Vec<String> {
    let state = book.host().model().definitions().pivots();
    let cache = &state.caches.caches[&state.tables().next().unwrap().cache_id];
    cache.fields.iter().map(|field| {
        let group = field.group.as_ref();
        let texts = |items: &[PivotItem]| items.iter().map(|item| match item {
            PivotItem::Text(text) => text.clone(),
            item => format!("{item:?}"),
        }).collect::<Vec<_>>().join(",");
        let own = group.and_then(|group| group.numeric_items.as_deref()).or_else(|| field.is_grouped().then_some(&field.items[..]));
        format!("{} {:?} {:?} {:?} {}", field.name, group.map(|group| &group.attributes), group.and_then(|group| group.range()), group.and_then(|group| group.discrete.clone()), own.map(texts).unwrap_or_default())
    }).collect()
}

/// Groups made here are saved as Excel saves its own, and are still there after reading them and the source again.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2y7n7__groups_made_here_are_saved_as_excels() {
    let [dates, dated, numbers, numbered, items, grouped] = files![
        "date-months-1-ungrouped", "date-months-years-1-grouped", "number-01-ungrouped", "number-01-grouped", "items-one", "items-two",
    ].map(|(_, bytes)| bytes);
    let periods = PivotRanges { periods: Some(vec![GroupUnit::Months, GroupUnit::Years]), ..PivotRanges::default() };
    for (name, before, rows, edit, excel) in [
        ("months and years", dates, (7, 7), PivotGroupEdit::Ranges(periods), dated),
        ("numbers by ten", numbers, (7, 7), PivotGroupEdit::Ranges(PivotRanges { step: Some(10.), ..PivotRanges::default() }), numbered),
        ("two regions", items, (7, 8), PivotGroupEdit::Items, grouped),
    ] {
        let mut book = open(before);
        let sheet = book.host().model().definitions().pivots().tables().next().unwrap().area.sheet();
        let at = |row| CellKey::new(sheet, row, 1).unwrap();
        let edits = calc_host::prepare_pivot_group(book.host(), &[GridArea::new(at(rows.0), at(rows.1)).unwrap()], &edit).unwrap();
        assert_eq!(book.execute(SessionCommand::Edit { edits }).error, None, "{name}");
        let excel = open(excel);
        assert_eq!((shown(&book), groups(&book)), (shown(&excel), groups(&excel)), "{name}");
        let file = saved(&mut book);
        let again = open(&file);
        assert_eq!((shown(&again), groups(&again)), (shown(&excel), groups(&excel)), "{name}, saved");
        check(name, &file).unwrap();
    }
}

/// The selection that Group leaves: the new item, and a line under it that shows nothing.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2y7n7__lines_under_an_item_belong_to_it() {
    let [(_, before), (_, after)] = files!["items-one", "items-two"];
    let mut book = open(after);
    let sheet = book.host().model().definitions().pivots().tables().next().unwrap().area.sheet();
    let area = |first, last| GridArea::new(CellKey::new(sheet, first, 1).unwrap(), CellKey::new(sheet, last, 1).unwrap()).unwrap();
    let lines = shown(&book);
    assert!(lines.iter().any(|line| line.contains("Group1")), "{lines:?}");
    assert!(calc_host::prepare_pivot_group(book.host(), &[area(9, 9)], &PivotGroupEdit::Items).is_err());
    let edits = calc_host::prepare_pivot_group(book.host(), &[area(8, 9)], &PivotGroupEdit::Ungroup).unwrap();
    assert_eq!(book.execute(SessionCommand::Edit { edits }).error, None);
    assert_eq!(shown(&book), shown(&open(before)));
}
