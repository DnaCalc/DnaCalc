//! Office.js members that are more than one COM member of the same object, or that belong to an object COM lays out
//! in another way: a range's `format` is the range itself, the workbook has the tables of every sheet, positions
//! count from 0, and colors are `#RRGGBB`.

use crate::exec::{Executor, error};
use crate::map::Operation;
use crate::wire::BatchError;
use calc_object_model::{AutoArray, AutoValue, Descriptor, InvokeKind, ObjectModel, ObjectRef};

type Answer = Result<AutoValue, BatchError>;

const EDGES: &[(&str, i32)] = &[
    ("DiagonalDown", 5),
    ("DiagonalUp", 6),
    ("EdgeLeft", 7),
    ("EdgeTop", 8),
    ("EdgeBottom", 9),
    ("EdgeRight", 10),
    ("InsideVertical", 11),
    ("InsideHorizontal", 12),
];
const LINES: &[(&str, i32)] = &[
    ("None", -4142),
    ("Continuous", 1),
    ("Dash", -4115),
    ("DashDot", 4),
    ("DashDotDot", 5),
    ("Dot", -4118),
    ("Double", -4119),
    ("SlantDashDot", 13),
];
const WEIGHTS: &[(&str, i32)] = &[
    ("Hairline", 1),
    ("Thin", 2),
    ("Medium", -4138),
    ("Thick", 4),
];

fn argument(why: &str) -> BatchError {
    error("InvalidArgument", why, None, 0)
}

fn whole(value: &AutoValue) -> Result<i32, BatchError> {
    match value {
        AutoValue::I4(number) => Ok(*number),
        AutoValue::R8(number) if number.fract() == 0. && number.abs() < f64::from(i32::MAX) => {
            Ok(*number as i32)
        }
        _ => Err(argument("a whole number is needed")),
    }
}

fn number(value: &AutoValue) -> Result<f64, BatchError> {
    match value {
        AutoValue::I4(number) => Ok(f64::from(*number)),
        AutoValue::R8(number) => Ok(*number),
        _ => Err(argument("a number is needed")),
    }
}

/// `B3:C5` for a position that counts from 0.
fn a1(row: i32, column: i32, rows: i32, columns: i32) -> Result<AutoValue, BatchError> {
    if row < 0 || column < 0 || rows < 1 || columns < 1 {
        return Err(argument("the range is outside the sheet"));
    }
    let letters = |mut column: i32| {
        let mut text = String::new();
        while column >= 0 {
            text.insert(0, char::from(b'A' + (column % 26) as u8));
            column = column / 26 - 1;
        }
        text
    };
    let (last_row, last_column) = (row.checked_add(rows), (column.checked_add(columns)));
    let (Some(last_row), Some(last_column)) = (last_row, last_column) else {
        return Err(argument("the range is outside the sheet"));
    };
    Ok(AutoValue::text(&format!(
        "{}{}:{}{last_row}",
        letters(column),
        row + 1,
        letters(last_column - 1)
    )))
}

/// COM's color number, red lowest, from `#RRGGBB` or one of HTML's names.
fn color(text: &str) -> Result<i32, BatchError> {
    let hex = match text.to_ascii_lowercase().as_str() {
        "black" => "000000",
        "white" => "ffffff",
        "red" => "ff0000",
        "green" => "008000",
        "blue" => "0000ff",
        "yellow" => "ffff00",
        "orange" => "ffa500",
        "purple" => "800080",
        "gray" | "grey" => "808080",
        "lightgray" | "lightgrey" => "d3d3d3",
        "pink" => "ffc0cb",
        "brown" => "a52a2a",
        _ => text.strip_prefix('#').unwrap_or_default(),
    };
    let rgb = u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6);
    let rgb = rgb.ok_or_else(|| argument(&format!("{text} is not a color that DNA Calc knows")))?;
    Ok(((rgb & 0xff) << 16 | rgb & 0xff00 | rgb >> 16) as i32)
}

impl<M: ObjectModel> Executor<M> {
    fn get(&self, target: &ObjectRef, name: &str, args: Vec<AutoValue>) -> Answer {
        self.invoke_member(target, name, &[InvokeKind::Get], args)
    }

    fn put(&self, target: &ObjectRef, name: &str, value: AutoValue) -> Answer {
        self.invoke_member(target, name, &[InvokeKind::Put], vec![value])
    }

    /// A member of an object that is needed for this alone.
    fn through(&self, object: Answer, then: impl FnOnce(&ObjectRef) -> Answer) -> Answer {
        let object = self.as_object(object?)?;
        let answer = then(&object);
        self.model().released(&object);
        answer
    }

    /// A member of the workbook's window.
    fn window(&self, workbook: &ObjectRef, name: &str) -> Answer {
        self.through(self.get(workbook, "Windows", vec![]), |windows| {
            self.through(
                self.get(windows, "Item", vec![AutoValue::I4(1)]),
                |window| self.get(window, name, vec![]),
            )
        })
    }

    pub(crate) fn active_sheet(&self, sheets: &ObjectRef) -> Answer {
        self.through(self.get(sheets, "Parent", vec![]), |workbook| {
            self.window(workbook, "ActiveSheet")
        })
    }

    /// A range by its address: on the sheet it names, else on the active sheet of the window.
    fn addressed(&self, workbook: &ObjectRef, address: &str) -> Answer {
        let (sheet, cells) = match address.rsplit_once('!') {
            Some((name, cells)) => {
                let inner = name
                    .strip_prefix('\'')
                    .and_then(|name| name.strip_suffix('\''));
                let name = inner.map_or(name.to_owned(), |name| name.replace("''", "'"));
                let named =
                    |sheets: &ObjectRef| self.get(sheets, "Item", vec![AutoValue::text(&name)]);
                (
                    self.through(self.get(workbook, "Worksheets", vec![]), named),
                    cells,
                )
            }
            None => (self.window(workbook, "ActiveSheet"), address),
        };
        self.through(sheet, |sheet| {
            self.get(sheet, "Range", vec![AutoValue::text(cells)])
        })
    }

    /// `None` for a member that [`crate::map`] serves.
    pub(crate) fn special(
        &self,
        target: &ObjectRef,
        name: &str,
        operation: Operation,
        args: &[AutoValue],
    ) -> Option<Answer> {
        use Operation::{Call, Get, Set};
        let kind = Descriptor::get()
            .ty(target.interface)
            .name
            .trim_start_matches('_');
        let counted = |list: &str| {
            self.through(self.get(target, list, vec![]), |list| {
                self.get(list, "Count", vec![])
            })
        };
        Some(match (kind, operation, name, args) {
            ("Sheets" | "Worksheets", Call, "getActiveWorksheet", []) => self.active_sheet(target),
            ("Workbook", Call, "getSelectedRange", []) => self.window(target, "Selection"),
            ("Workbook", Call, "getActiveCell", []) => self.window(target, "ActiveCell"),

            ("Worksheet", Call, "getRange", []) => self.get(target, "Cells", vec![]),
            ("Worksheet", Call, "getRangeByIndexes", [row, column, rows, columns]) => (|| {
                self.get(
                    target,
                    "Range",
                    vec![a1(
                        whole(row)?,
                        whole(column)?,
                        whole(rows)?,
                        whole(columns)?,
                    )?],
                )
            })(
            ),
            ("Worksheet", Call, "getCell", [row, column]) => (|| {
                self.get(
                    target,
                    "Range",
                    vec![a1(whole(row)?, whole(column)?, 1, 1)?],
                )
            })(),
            ("Range", Call, "getCell", [row, column]) => (|| {
                self.get(
                    target,
                    "Item",
                    vec![
                        AutoValue::I4(whole(row)? + 1),
                        AutoValue::I4(whole(column)? + 1),
                    ],
                )
            })(),
            ("Range", Call, "getOffsetRange", [row, column]) => (|| {
                self.get(
                    target,
                    "Offset",
                    vec![AutoValue::I4(whole(row)?), AutoValue::I4(whole(column)?)],
                )
            })(),
            ("Range", Call, "getResizedRange", [rows, columns]) => (|| {
                let size = |list, more| {
                    Ok::<_, BatchError>(AutoValue::I4(whole(&counted(list)?)? + whole(more)?))
                };
                self.get(
                    target,
                    "Resize",
                    vec![size("Rows", rows)?, size("Columns", columns)?],
                )
            })(),
            ("Range", Call, "getRow" | "getColumn", [at]) => (|| {
                let list = if name == "getRow" { "Rows" } else { "Columns" };
                let at = AutoValue::I4(whole(at)? + 1);
                self.through(self.get(target, list, vec![]), |list| {
                    self.get(list, "Item", vec![at])
                })
            })(),
            ("Range", Call, "getEntireRow", []) => self.get(target, "EntireRow", vec![]),
            ("Range", Call, "getEntireColumn", []) => self.get(target, "EntireColumn", vec![]),
            ("Range", Get, "rowCount", []) => counted("Rows"),
            ("Range", Get, "columnCount", []) => counted("Columns"),

            ("Range", Get, "format", []) => self.get(target, "Cells", vec![]),
            ("Range", Call, "autofitColumns" | "autofitRows", []) => {
                let list = if name == "autofitRows" {
                    "EntireRow"
                } else {
                    "EntireColumn"
                };
                self.through(self.get(target, list, vec![]), |list| {
                    self.invoke_member(list, "AutoFit", &[InvokeKind::Method], vec![])
                })
            }
            // Office.js measures a column in points, and COM in characters of 7 pixels beside 5 pixels of margin.
            ("Range", Set, "columnWidth", [points]) => (|| {
                let pixels = number(points)? * 96. / 72.;
                let characters = if pixels < 12. {
                    pixels / 12.
                } else {
                    (pixels - 5.) / 7.
                };
                self.put(target, "ColumnWidth", AutoValue::R8(characters))
            })(),
            ("Interior", Call, "clear", []) => self.put(target, "Pattern", AutoValue::I4(-4142)),
            ("Borders", Call, "getItem", [edge]) => (|| {
                let edge = edge.as_text().unwrap_or_default();
                let index = EDGES.iter().find(|(name, _)| *name == edge);
                let index = index
                    .ok_or_else(|| argument(&format!("{edge} is not an edge of a range")))?
                    .1;
                self.get(target, "Item", vec![AutoValue::I4(index)])
            })(),
            ("Border", _, "style" | "weight", args) => {
                let (member, names) = if name == "style" {
                    ("LineStyle", LINES)
                } else {
                    ("Weight", WEIGHTS)
                };
                match args {
                    [value] => (|| {
                        let value = value.as_text().unwrap_or_default();
                        let number = names.iter().find(|(name, _)| *name == value);
                        let number = number
                            .ok_or_else(|| {
                                argument(&format!("{value} is not a {name} of a border"))
                            })?
                            .1;
                        self.put(target, member, AutoValue::I4(number))
                    })(),
                    _ => self.get(target, member, vec![]).map(|value| {
                        let number = whole(&value).ok();
                        let name = names.iter().find(|(_, each)| Some(*each) == number);
                        name.map_or(AutoValue::Null, |(name, _)| AutoValue::text(name))
                    }),
                }
            }
            ("Font" | "Interior" | "Border", Set, "color", [value]) => (|| {
                let text = value
                    .as_text()
                    .ok_or_else(|| argument("a color is a text"))?;
                self.put(target, "Color", AutoValue::I4(color(&text)?))
            })(),
            ("Font" | "Interior" | "Border", Get, "color", []) => self
                .get(target, "Color", vec![])
                .map(|value| match number(&value) {
                    Ok(bgr) => {
                        let bgr = bgr as u32;
                        AutoValue::text(&format!(
                            "#{:02X}{:02X}{:02X}",
                            bgr & 0xff,
                            bgr >> 8 & 0xff,
                            bgr >> 16 & 0xff
                        ))
                    }
                    Err(_) => value,
                }),

            // The workbook stands for the tables of all its sheets.
            ("Workbook", Get, "tables", []) => self
                .through(self.get(target, "Worksheets", vec![]), |sheets| {
                    self.get(sheets, "Parent", vec![])
                }),
            ("Worksheet", Get, "tables", []) => self.get(target, "ListObjects", vec![]),
            ("Workbook", Call, "getItem", [key]) => self.table(target, key),
            ("Workbook" | "ListObjects", Call, "add", [range, headers]) => {
                self.add_table(target, range, headers)
            }
            ("ListObject", Call, "getHeaderRowRange", []) => {
                self.get(target, "HeaderRowRange", vec![])
            }
            ("ListObject" | "ListColumn", Call, "getDataBodyRange", []) => {
                self.get(target, "DataBodyRange", vec![])
            }
            ("ListObject" | "ListRow" | "ListColumn", Call, "getRange", []) => {
                self.get(target, "Range", vec![])
            }
            ("ListObject", Get, "rows", []) => self.get(target, "ListRows", vec![]),
            ("ListObject", Get, "columns", []) => self.get(target, "ListColumns", vec![]),
            ("ListRows", Call, "add", [at, values]) => self.add_rows(target, at, values),
            (_, Call, "getItemAt", [at]) => (|| {
                self.invoke_member(
                    target,
                    "Item",
                    &[InvokeKind::Get, InvokeKind::Method],
                    vec![AutoValue::I4(whole(at)? + 1)],
                )
            })(),
            _ => return None,
        })
    }

    fn table(&self, workbook: &ObjectRef, key: &AutoValue) -> Answer {
        let sheets = self.as_object(self.get(workbook, "Worksheets", vec![])?)?;
        let found = (|| {
            for at in 1..=whole(&self.get(&sheets, "Count", vec![])?)? {
                let found = self.through(
                    self.get(&sheets, "Item", vec![AutoValue::I4(at)]),
                    |sheet| {
                        self.through(self.get(sheet, "ListObjects", vec![]), |tables| {
                            for at in 1..=whole(&self.get(tables, "Count", vec![])?)? {
                                let table = self.as_object(self.get(
                                    tables,
                                    "Item",
                                    vec![AutoValue::I4(at)],
                                )?)?;
                                let name = self
                                    .get(&table, "Name", vec![])?
                                    .as_text()
                                    .unwrap_or_default();
                                if key
                                    .as_text()
                                    .is_some_and(|key| key.to_lowercase() == name.to_lowercase())
                                {
                                    return Ok(AutoValue::Object(table));
                                }
                                self.model().released(&table);
                            }
                            Ok(AutoValue::Empty)
                        })
                    },
                )?;
                if matches!(found, AutoValue::Object(_)) {
                    return Ok(found);
                }
            }
            Err(error("ItemNotFound", "the table was not found", None, 0))
        })();
        self.model().released(&sheets);
        found
    }

    /// `tables.add(address, hasHeaders)`: the address can name a sheet, and is a range too.
    fn add_table(&self, target: &ObjectRef, range: &AutoValue, headers: &AutoValue) -> Answer {
        const RANGE: i32 = 1;
        let headers = AutoValue::I4(if matches!(headers, AutoValue::Bool(true)) {
            1
        } else {
            2
        });
        let on = |range: &ObjectRef| {
            let source = AutoValue::Object(range.clone());
            self.through(self.get(range, "Worksheet", vec![]), |sheet| {
                self.through(self.get(sheet, "ListObjects", vec![]), |tables| {
                    let args = vec![AutoValue::I4(RANGE), source, AutoValue::Missing, headers];
                    self.invoke_member(tables, "Add", &[InvokeKind::Method], args)
                })
            })
        };
        let address = match range {
            AutoValue::Object(range) => return on(range),
            address => address.clone(),
        };
        if Descriptor::get().ty(target.interface).name == "ListObjects" {
            // An address without a sheet means the sheet whose tables these are.
            return self.through(self.get(target, "Parent", vec![]), |sheet| {
                self.through(self.get(sheet, "Range", vec![address]), on)
            });
        }
        let address = address
            .as_text()
            .ok_or_else(|| argument("a table needs a range"))?;
        self.through(self.addressed(target, &address), on)
    }

    /// `rows.add(index, values)`: one row of the table for each row of the values. The last one is the answer.
    fn add_rows(&self, rows: &ObjectRef, at: &AutoValue, values: &AutoValue) -> Answer {
        let AutoValue::Array(values) = values else {
            return Err(argument("the values of a row are needed"));
        };
        let (_, columns) = values.grid_size();
        let first = if matches!(at, AutoValue::Null | AutoValue::Missing) {
            None
        } else {
            Some(whole(at)?)
        };
        // The one row that a table made from a header has is there to be filled (dc-lvlbj).
        let mut unfilled = self.lone_blank_row(rows)?;
        let mut last = None;
        for (index, row) in values.values.chunks(columns.max(1) as usize).enumerate() {
            let at = first.filter(|first| *first >= 0).map_or(vec![], |first| {
                vec![AutoValue::I4(first + index as i32 + 1)]
            });
            let added = match unfilled.take() {
                Some(row) => row,
                None => {
                    self.as_object(self.invoke_member(rows, "Add", &[InvokeKind::Method], at)?)?
                }
            };
            if let Some(before) = last.replace(added.clone()) {
                self.model().released(&before);
            }
            let row = AutoValue::Array(Box::new(AutoArray::matrix(
                1,
                columns,
                (1, 1),
                row.to_vec(),
            )));
            self.through(self.get(&added, "Range", vec![]), |cells| {
                self.put(cells, "Value2", row)
            })?;
        }
        last.map(AutoValue::Object)
            .ok_or_else(|| argument("the values of a row are needed"))
    }

    fn lone_blank_row(&self, rows: &ObjectRef) -> Result<Option<ObjectRef>, BatchError> {
        if whole(&self.get(rows, "Count", vec![])?)? != 1 {
            return Ok(None);
        }
        let row = self.as_object(self.get(rows, "Item", vec![AutoValue::I4(1)])?)?;
        let cells = self.through(self.get(&row, "Range", vec![]), |cells| {
            self.get(cells, "Formula", vec![])
        });
        let empty = |cell: &AutoValue| {
            matches!(cell, AutoValue::Empty) || cell.as_text().is_some_and(|text| text.is_empty())
        };
        let blank = match &cells {
            Ok(AutoValue::Array(cells)) => cells.values.iter().all(empty),
            Ok(cell) => empty(cell),
            Err(_) => false,
        };
        if blank {
            return Ok(Some(row));
        }
        self.model().released(&row);
        cells.map(|_| None)
    }
}
