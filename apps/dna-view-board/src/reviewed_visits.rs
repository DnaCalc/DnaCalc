//! What the reviewer of docs/reviews/codex found wrong in card-visits.md, with the button, the name and the rows of the
//! Row panel.

use super::*;
use crate::{page::Page, reviewed::{fill, open}, sources};
use any_spawner::Executor;
use calc_skin::{ModelChange, Operation, Provenance, RawValue, SelectionCause, WorkbookPort, query::{Cells, Query}};
use dna_kit::Focus;
use std::cell::RefCell;

type Button = Box<dyn Fn(bool) -> (String, Vec<u32>)>;
thread_local! { static BUTTON: RefCell<Option<Button>> = const { RefCell::new(None) }; }

pub(super) fn capture(enabled: Memo<bool>, label: impl Fn() -> String + 'static,
    add: impl Fn() + 'static, found: Memo<Option<(Key, u32, Vec<Card>)>>) {
    BUTTON.replace(Some(Box::new(move |click| untrack(|| {
        let ready = enabled.get();
        let name = label();
        let rows = found.get().map(|(_, _, rows)| rows.into_iter().map(|card| card.row).collect());
        if click {
            assert!(ready);
            add();
        }
        (name, rows.unwrap_or_default())
    }))));
}

fn panel(p: &Page, row: u32, click: bool) -> Option<(String, Vec<u32>)> {
    let s = p.session;
    s.select_cell(p.at(row, 1));
    p.settle();
    let lists = sources::lists(s);
    let all = Memo::new(move |_| lists.get().map(|x| x.all).unwrap_or_default());
    let own = Memo::new(move |_| all.get().into_iter().find(|x| x.name == "Tags"));
    let place = Memo::new(move |_| own.get().map(|x| (x, row)));
    let links = of_rows(s, all, own);
    let link = Memo::new(move |_| links.get().into_iter().find(|x| x.list.name == "Visits"));
    let _view = belonging(s, place, link);
    let button = BUTTON.take().unwrap();
    for _ in 0..20 {
        Executor::poll_local();
        button(false);
        p.settle();
    }
    let link = link.get_untracked()?;
    assert_eq!((link.own, link.column), (0, 0));
    Some(button(click))
}

#[test]
fn a_row_added_for_a_card_belongs_to_it() {
    let _ = Executor::init_futures_executor();
    let mut wrong = Vec::new();
    for (tag, other, expected) in [("'007", "7", "007"), ("=\"A07\"", "7", "A07"),
        ("=\"007\"", "7", "007"), ("=TEXT(7,\"000\")", "7", "007"),
        ("'007", "'008", "007"), ("=\"007\"", "=\"008\"", "007")] {
        let p = open();
        let s = p.session;
        let at = |r, c| p.at(r, c);
        fill(&p, at(1, 1), &[["Tag", "Stage"], [tag, "Seen"], [other, "New"], ["Owl", "New"]]);
        fill(&p, at(7, 1), &[["Tag", "Birds"], ["Owl", "3"], ["Owl", "5"]]);
        for (name, top, end) in [("Tags", 1, 4), ("Visits", 7, 9)] {
            let table = ModelChange::CreateTable {
                selected: Area(at(top, 1), at(end, 2)), headers: true, style: None, name: Some(name.into()),
            };
            submit(s, "Table", vec![Change::Model(table)], || {}).unwrap();
            p.settle();
        }
        let sums = (2..=4).map(|r| enter(at(r, 4), format!("=SUM(IF(Visits[Tag]=A{r},Visits[Birds],0))")));
        submit(s, "Totals", sums.collect(), || {}).unwrap();
        p.settle();
        let (name, before) = panel(&p, 2, true).unwrap();
        assert_eq!(name, expected);
        assert!(before.is_empty());
        p.settle();
        assert_eq!(s.active(), Some(at(10, 2)));
        fill(&p, at(10, 2), &[["11"]]);
        assert!(p.press("Ctrl+z", Focus::Stage));
        assert!(p.press("Ctrl+y", Focus::Stage));
        let bytes = p.host.with_session(SelectionCause::Open, |book| {
            let mut bytes = Vec::new();
            book.save_copy(&Default::default(), &mut bytes).unwrap();
            bytes
        });
        s.open("Survey.xlsx".into(), bytes);
        p.settle();
        p.port.run(Operation::CalculateFull).unwrap();
        p.settle();
        let q = Cells { interest: Interest::Area(Area(at(1, 1), at(10, 4))) };
        let cells = Cells::decode(p.port.ask(q.request(), crate::page::BUDGET).unwrap()).unwrap().body.cells;
        let cell = |r, c| cells.iter().find(|x| x.at == at(r, c)).unwrap();
        let key = &cell(10, 1).shown.value;
        assert!(matches!(cell(2, 1).shown.value, RawValue::Text(_)));
        assert_eq!(cell(10, 2).shown.value.display(), "11");
        let sums = [2, 3, 4].map(|r| {
            let shown = &cell(r, 4).shown;
            assert!(matches!(shown.provenance, Provenance::Calculated { .. }));
            shown.value.display().parse::<u32>().unwrap()
        });
        let rows = [2, 3, 4].map(|r| panel(&p, r, false).unwrap().1);
        println!("{tag} beside {other}: Add one for {name} wrote {key:?}; rows {rows:?}, sums {sums:?}");
        let mut lost = false;
        if other != "7" {
            assert_eq!(panel(&p, 3, true).unwrap().0, "008");
            p.settle();
            assert_eq!(s.active(), Some(at(11, 2)));
            let owl = || panel(&p, 4, false).map(|(_, rows)| rows);
            let after = owl();
            assert!(p.press("Ctrl+z", Focus::Stage));
            assert_eq!(owl(), Some(vec![8, 9]));
            assert!(p.press("Ctrl+y", Focus::Stage));
            assert_eq!(owl(), after);
            let query = Cells { interest: Interest::Area(Area(at(8, 1), at(11, 2))) };
            let visits = Cells::decode(p.port.ask(query.request(), crate::page::BUDGET).unwrap()).unwrap().body.cells;
            let value = |r, c| &visits.iter().find(|x| x.at == at(r, c)).unwrap().shown.value;
            assert_eq!([8, 9].map(|r| value(r, 1).display()), ["Owl", "Owl"]);
            assert_eq!([8, 9].map(|r| value(r, 2).display()), ["3", "5"]);
            println!("Owl's visits after Add one for 008: {after:?}, new key {:?}", value(11, 1));
            lost = after != Some(vec![8, 9]) || *value(11, 1) != cell(3, 1).shown.value;
        }
        if lost || *key != cell(2, 1).shown.value || rows != [vec![10], vec![], vec![8, 9]] || sums != [11, 0, 8] {
            wrong.push((tag, other));
        }
    }
    assert!(wrong.is_empty(), "Added visit does not belong to the selected card: {wrong:?}");
}
