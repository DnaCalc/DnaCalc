use calc_host::{HostSession, MemorySource, SavePolicy};
use calc_skin::{SelectionCause, grid::Key};
use dna_kit::Focus;
use page::Page;
use std::sync::Arc;

fn command(page: &Page, name: &'static str) {
    page.session.command(name).unwrap();
    page.settle();
}

fn start(page: &Page, text: &str) -> Key {
    command(page, "view.notebook");
    command(page, "notebook.new-formula");
    page.session.run(&dna_kit::Invocation {
        command: dna_kit::commands::CommandId::new("notebook.author"),
        args: serde_json::json!(text),
    }).unwrap();
    page.settle();
    let at = page.session.active().unwrap();
    assert_eq!(page.shown(at), "42");
    at
}

fn write(page: &Page, at: Key, text: &str) {
    page.session.select_cell(at);
    page.settle();
    page.session.edit_text(text.into());
    page.session.commit_edit();
    page.settle();
}

fn replace(page: &Page, at: Key, text: &str) {
    command(page, "view.notebook");
    assert!(page.press("Enter", Focus::Stage));
    assert_eq!(page.session.edit().unwrap().at, at);
    page.session.edit_text(text.into());
    assert!(page.press("Ctrl+Enter", Focus::Editor));
    page.settle();
    assert!(page.session.edit().is_none(), "{}", page.session.notice());
}

fn reopen(page: &Page) -> Page {
    let mut bytes = Vec::new();
    page.host.with_session(SelectionCause::History, |book| book.save(&SavePolicy::default(), &mut bytes).unwrap());
    let source = Arc::new(MemorySource::new(bytes));
    Page::from_workbook(HostSession::open(source, &Default::default(), Default::default()).unwrap())
}

fn input(page: &Page, at: Key) -> String {
    use calc_skin::{Interest, WorkbookPort, query::{Cells, Query}};
    let read = Cells { interest: Interest::Area(dna_grid::page_of(at)) };
    let cells = Cells::decode(page.port.ask(read.request(), page::BUDGET).unwrap()).unwrap();
    cells.body.cells.into_iter().find(|cell| cell.at == at).map(|cell| cell.input).unwrap_or_default()
}

#[test]
fn inserted_column() {
    for (original, edit) in [("Quotes = 7*6", "=7*8"), ("=7*6", "=SEQUENCE(2)"), ("Quotes = 7*6", "=SEQUENCE(2)")] {
        let page = Page::open();
        let b2 = start(&page, original);
        let at = |r, c| Key(b2.0, b2.1, r, c);
        assert_eq!(b2, at(2, 2));
        command(&page, "notebook.show-sheet");
        command(&page, "view.classic");
        page.session.select_cell(b2);
        page.settle();
        command(&page, "classic.insert-columns");
        let label = if original.starts_with('=') { "" } else { "Quotes" };
        assert_eq!([at(2, 1), b2, at(2, 3)].map(|k| page.shown(k)), [label, "", "42"]);
        write(&page, b2, "=17+8");
        write(&page, at(2, 4), "=B2+3");
        let amounts = |p: &Page| [p.shown(b2), p.shown(at(2, 4))];
        assert_eq!(amounts(&page), ["25", "28"]);
        assert_eq!(input(&page, b2), "=17+8");
        replace(&page, at(2, 3), edit);
        if edit == "=7*8" {
            assert_eq!(page.shown(at(2, 3)), "56");
        } else {
            assert_eq!([at(2, 3), at(10, 1), at(11, 1)].map(|k| page.shown(k)), ["", "1", "2"]);
        }
        let after = amounts(&page);
        let formula = input(&page, b2);
        command(&page, "edit.undo");
        assert_eq!(amounts(&page), ["25", "28"]);
        assert_eq!(input(&page, b2), "=17+8");
        assert_eq!(page.shown(at(2, 3)), "42");
        command(&page, "edit.redo");
        assert_eq!(amounts(&page), after);
        assert_eq!(input(&page, b2), formula);
        let saved = reopen(&page);
        assert_eq!(amounts(&saved), after);
        assert_eq!(input(&saved, b2), formula);
        assert_eq!(input(&saved, at(2, 4)), "=B2+3");
        println!("{original} to {edit}: B2 and D2 after edit, Redo and XLSX reopen: {after:?}; B2 input: {formula:?}; A2: {:?}", saved.shown(at(2, 1)));
        assert_eq!(after, ["25", "28"], "the new B2 was never the label of C2");
    }
}
