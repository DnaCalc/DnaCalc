//! Replay VisibleRows.tla against two tables, then a table beside a range.
use super::super::enter;
use super::*;
use calc_host::{FilterChange, FilterCriteria, OutlineChange, TableChange, WorkbookCommand as Cmd};
use std::collections::BTreeMap;

fn command(book: &mut HostSession, make: impl FnOnce(&HostSession) -> Cmd) {
    let cmd = make(book);
    send(book, SkinIntent::Command(cmd));
    settle(book);
}

fn copy(book: &mut HostSession) -> Vec<u8> {
    let mut bytes = Vec::new();
    book.save_copy(&Default::default(), &mut bytes).unwrap();
    bytes
}

fn example(offset: u32, range: bool) -> Vec<u8> {
    let mut b = session(blank_package(), 1, true);
    let sheet = b.host().sheets()[0].id();
    let key = |r, c| CellKey::new(sheet, r, c).unwrap();
    for (col, top, name) in [(1, 1, "Woods"), (3, 1 + offset, "Meadow")] {
        enter(&mut b, key(top, col), "Bird");
        for row in top + 1..=top + 4 {
            let robin = (row % 2 == 1) == (col == 1);
            enter(&mut b, key(row, col), if robin { "Robin" } else { "Wren" });
        }
        let area = GridArea::new(key(top, col), key(top + 4, col)).unwrap();
        command(&mut b, |b| {
            let revision = b.host().revision().get();
            if range && col == 3 {
                Cmd::AutoFilter {
                    sheet,
                    revision,
                    change: FilterChange::Enable { area },
                }
            } else {
                Cmd::Table {
                    revision,
                    change: TableChange::Create {
                        area,
                        name: name.into(),
                    },
                }
            }
        });
    }
    for row in 2..=9 {
        enter(&mut b, key(row, 5), &(1u32 << (row - 2)).to_string());
    }
    for (col, text) in [
        (6, "=SUBTOTAL(109,E2:E9)"),
        (7, "=AGGREGATE(9,5,E2:E9)"),
        (8, "=SUM(E2:E9)"),
        (9, "=F1*2+G1"),
    ] {
        enter(&mut b, key(1, col), text);
    }
    command(&mut b, |b| Cmd::Outline {
        sheet,
        rows: true,
        revision: b.host().revision().get(),
        change: OutlineChange::Group { first: 3, last: 4 },
    });
    copy(&mut b)
}

#[test]
fn shared_rows() {
    let dump = std::fs::read_to_string(std::env::var("VISIBLE_ROWS").unwrap()).unwrap();
    let mut plans = BTreeMap::new();
    for block in dump.trim().split("\n\n") {
        let field = |name: &str| {
            let prefix = format!("/\\ {name} = ");
            block.lines().find_map(|l| l.strip_prefix(&prefix)).unwrap()
        };
        let offset = field("offset").parse::<u32>().unwrap();
        let path = field("path").replace(['<', '>', '"', ',', ' '], "");
        let hidden = field("hidden")
            .trim_matches(['{', '}'])
            .split(", ")
            .filter(|r| !r.is_empty())
            .map(|r| r.parse::<u32>().unwrap())
            .fold(0u32, |sum, row| sum | (1 << (row - 2)));
        let paths = plans.entry(offset).or_insert_with(BTreeMap::new);
        // TLC can emit the same state more than once. Require the same prediction.
        assert_eq!(*paths.entry(path).or_insert(hidden), hidden);
    }
    assert_eq!(plans.len(), 5);
    let (mut trials, mut saves) = (0, 0);
    for (offset, paths) in plans {
        assert_eq!(paths.len(), 790);
        for range in [false, true] {
            let seed = example(offset, range);
            for path in paths
                .keys()
                .filter(|p| p.len() == 5 && p.contains('L') && p.contains('R'))
            {
                let mut b = session(seed.clone(), 4, true);
                send(&mut b, SkinIntent::Rebuild);
                settle(&mut b);
                for (i, action) in path.bytes().enumerate() {
                    let prefix = &path[..=i];
                    let on = prefix.bytes().filter(|&a| a == action).count() % 2 == 1;
                    let sheet = b.host().sheets()[0].id();
                    let revision = b.host().revision().get();
                    match action {
                        b'W' => {
                            b = session(copy(&mut b), 1, true);
                            send(&mut b, SkinIntent::Rebuild);
                            settle(&mut b);
                            saves += 1;
                        }
                        b'H' => command(&mut b, |_| Cmd::Outline {
                            sheet,
                            rows: true,
                            revision,
                            change: OutlineChange::Detail {
                                first: 3,
                                last: 4,
                                level: Some(1),
                                show: !on,
                            },
                        }),
                        b'L' | b'R' => command(&mut b, |b| {
                            let right = action == b'R';
                            let change = FilterChange::Column {
                                column: if right { 3 } else { 1 },
                                criteria: on.then(|| FilterCriteria::Values {
                                    values: vec!["Robin".into()],
                                    blank: false,
                                }),
                            };
                            if right && range {
                                Cmd::AutoFilter {
                                    sheet,
                                    revision,
                                    change,
                                }
                            } else {
                                let part = b.host().model().definitions().tables()
                                    [usize::from(right)]
                                .part
                                .clone();
                                Cmd::TableFilter {
                                    sheet,
                                    revision,
                                    part,
                                    change,
                                }
                            }
                        }),
                        _ => panic!("unknown command in {prefix}"),
                    }
                    let geometry = b.host().sheet_geometry(sheet).unwrap();
                    let rows = (2..=9)
                        .filter(|&r| geometry.row_hidden(r))
                        .fold(0u32, |s, r| s | (1 << (r - 2)));
                    let values =
                        [6, 7, 8, 9].map(|c| calculated(&b, CellKey::new(sheet, 1, c).unwrap()));
                    let visible = f64::from(255 - paths[prefix]);
                    assert_eq!(
                        rows, paths[prefix],
                        "offset {offset}, range {range}, {prefix}"
                    );
                    assert_eq!(
                        values,
                        [visible, visible, 255.0, 3.0 * visible],
                        "offset {offset}, range {range}, {prefix}"
                    );
                }
                trials += 1;
            }
        }
    }
    assert_eq!((trials, saves), (3800, 2000));
    println!(
        "{trials} trials, {saves} reopens, {} calculated readings",
        trials * 5 * 4
    );
}
