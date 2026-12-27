//! The toolbars of an add-in (`ADD.TOOLBAR` and what goes with it). Excel has shown them on the Add-ins tab since 2007.
//! The answers are those of Excel 16.0.20729, asked on 26 Dec 2026 (dc-yovfx).

use crate::{FAILED, INVALID_COUNT, XLF_GET_TOOL};
use calc_value::{CalcArray, CalcValue, ExcelText, WorksheetErrorCode};

pub const XLF_ADD_TOOLBAR: i32 = 253;
pub const XLF_DELETE_TOOLBAR: i32 = 254;
pub const XLF_ENABLE_TOOL: i32 = 265;
pub const XLF_PRESS_TOOL: i32 = 266;
pub const XLC_SHOW_TOOLBAR: i32 = crate::XL_COMMAND | 220;

/// Toolbars that every Excel has. An add-in can make none of these names.
const OWN: [&str; 19] = [
    "Standard", "Formatting", "PivotTable", "Chart", "Reviewing", "Forms", "Stop Recording", "External Data", "Formula Auditing",
    "Full Screen", "Circular Reference", "Visual Basic", "Web", "Control Toolbox", "Picture", "WordArt", "Borders", "Protection", "Watch Window",
];

#[derive(Clone, Debug)]
struct Tool {
    /// The number of its picture. 0 is a gap.
    id: f64,
    command: String,
    enabled: bool,
    status: String,
    tip: String,
}

#[derive(Clone, Debug)]
struct Toolbar {
    name: String,
    tools: Vec<Tool>,
    visible: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Toolbars(Vec<Toolbar>);

/// Whether [`Toolbars::answer`] answers `function`.
pub(crate) fn is_toolbar_function(function: i32) -> bool {
    matches!(
        function,
        XLF_ADD_TOOLBAR | XLF_DELETE_TOOLBAR | crate::XLF_GET_TOOLBAR | XLF_GET_TOOL | XLF_ENABLE_TOOL | XLF_PRESS_TOOL | XLC_SHOW_TOOLBAR
    )
}

fn given(value: Option<&CalcValue>) -> Option<&CalcValue> {
    value.filter(|value| !value.is_missing() && !value.is_empty())
}

/// A number, or a text that is one.
fn number(value: &CalcValue) -> Option<f64> {
    value.as_number().or_else(|| value.as_text()?.to_string_lossy().trim().parse().ok())
}

fn yes(value: &CalcValue) -> Option<bool> {
    value.as_logical().or_else(|| number(value).map(|number| number != 0.)).or_else(|| match value.as_text()?.to_string_lossy() {
        text if text.eq_ignore_ascii_case("true") => Some(true),
        text if text.eq_ignore_ascii_case("false") => Some(false),
        _ => None,
    })
}

fn words(value: Option<&CalcValue>) -> String {
    given(value).and_then(CalcValue::as_text).map(|text| text.to_string_lossy()).unwrap_or_default()
}

fn text(text: &str) -> CalcValue {
    CalcValue::text(ExcelText::from_interop_assignment(text))
}

/// The tools of a table: picture, macro, down, enabled, face, status text, balloon, help. `None` where Excel makes no toolbar.
fn tools(table: &CalcValue) -> Option<Vec<Tool>> {
    let tool = |cells: &[&CalcValue]| {
        let id = number(cells[0]).filter(|id| *id >= 0.)?;
        let cell = |at: usize| cells.get(at).copied();
        Some(Tool { id, command: words(cell(1)), enabled: given(cell(3)).and_then(yes).unwrap_or(true), status: words(cell(5)), tip: words(cell(6)) })
    };
    let tools = match table.as_array() {
        Some(array) => {
            let cells: Vec<_> = array.iter_row_major().collect();
            cells.chunks(array.shape().cols).map(tool).collect::<Option<Vec<_>>>()?
        }
        None => vec![tool(&[table])?],
    };
    let mut kept: Vec<Tool> = Vec::new();
    for tool in tools {
        // Gaps before the first tool go, and several in a row are one.
        if tool.id != 0. || kept.last().is_some_and(|last| last.id != 0.) {
            kept.push(tool);
        }
    }
    kept.last().is_some_and(|last| last.id != 0.).then_some(kept)
}

impl Toolbars {
    fn at(&self, name: &str) -> Option<usize> {
        self.0.iter().position(|own| own.name.to_lowercase() == name.to_lowercase())
    }

    /// The answer, and whether something else is to be shown.
    pub(crate) fn answer(&mut self, function: i32, operands: &[CalcValue]) -> Result<(CalcValue, bool), (i32, String)> {
        let value = || Ok((CalcValue::error(WorksheetErrorCode::Value), false));
        let named = |at: usize| given(operands.get(at)).and_then(|own| own.as_text().map(|text| text.to_string_lossy()).or_else(|| Some(own.as_number()?.to_string())));
        let least = match function {
            XLF_ADD_TOOLBAR | XLC_SHOW_TOOLBAR => 0,
            XLF_GET_TOOL | XLF_ENABLE_TOOL | XLF_PRESS_TOOL => 3,
            _ => 1,
        };
        if operands.len() < least {
            return Err((INVALID_COUNT, "an operand of the toolbar is missing".into()));
        }
        let bar = named(usize::from(matches!(function, crate::XLF_GET_TOOLBAR | XLF_GET_TOOL)));
        let found = bar.as_deref().and_then(|bar| self.at(bar));
        let absent = || (FAILED, format!("this add-in has no toolbar {:?}. Its ADD.TOOLBAR made none", bar.as_deref().unwrap_or_default()));
        // The tools, counted from 1 with the gaps.
        let tool = |at: usize| given(operands.get(at)).and_then(number).filter(|number| *number >= 1.).map(|number| number as usize - 1);
        match function {
            XLF_ADD_TOOLBAR => {
                if let Some(error) = operands.first().filter(|name| name.as_error().is_some()) {
                    return Ok((error.clone(), false));
                }
                let name = bar.unwrap_or_else(|| (1..).map(|number| format!("Toolbar {number}")).find(|name| self.at(name).is_none()).expect("a number is free"));
                if found.is_some() || OWN.iter().any(|own| own.eq_ignore_ascii_case(&name)) {
                    return value();
                }
                let tools = match operands.get(1).filter(|table| !table.is_missing()) {
                    Some(table) => match tools(table) {
                        Some(tools) => tools,
                        None => return value(),
                    },
                    None => Vec::new(),
                };
                let answer = text(&name);
                self.0.push(Toolbar { name, tools, visible: false });
                Ok((answer, false))
            }
            XLF_DELETE_TOOLBAR => {
                let Some(at) = found else { return value() };
                Ok((CalcValue::logical(true), self.0.remove(at).visible))
            }
            XLC_SHOW_TOOLBAR => {
                let show = match given(operands.get(1)) {
                    Some(show) => yes(show).ok_or((FAILED, "SHOW.TOOLBAR takes TRUE or FALSE".to_owned()))?,
                    None => true,
                };
                if given(operands.get(2)).is_some_and(|dock| !number(dock).is_some_and(|dock| (1. ..6.).contains(&dock))) {
                    return Err((FAILED, "SHOW.TOOLBAR knows the places 1 to 5".into()));
                }
                if bar.is_none() {
                    return Ok((CalcValue::logical(true), false));
                }
                let own = &mut self.0[found.ok_or_else(absent)?];
                Ok((CalcValue::logical(true), std::mem::replace(&mut own.visible, show) != show))
            }
            crate::XLF_GET_TOOLBAR => {
                let Some(kind) = number(&operands[0]) else { return value() };
                if bar.is_none() || kind == 8. || kind == 9. {
                    return Err((FAILED, "dc-yovfx: the names of Excel's own toolbars are not known here".into()));
                }
                let Some(at) = found else { return value() };
                let own = &self.0[at];
                Ok((match kind as i32 {
                    1 => {
                        // Excel counts the tools and then looks that many places far. A gap there has the number before it.
                        let count = own.tools.iter().filter(|tool| tool.id != 0.).count();
                        let mut last = 0.;
                        let ids = own.tools.iter().take(count).map(|tool| {
                            last = if tool.id == 0. { last } else { tool.id };
                            CalcValue::number(last)
                        });
                        match CalcArray::from_rows(vec![ids.collect()]) {
                            Some(ids) => CalcValue::array(ids),
                            None => return value(),
                        }
                    }
                    2 | 3 => CalcValue::number(0.),
                    4 => CalcValue::number(200.),
                    5 => CalcValue::number(26.),
                    6 => CalcValue::number(5.),
                    7 => CalcValue::logical(own.visible),
                    10 => CalcValue::logical(false),
                    _ => return value(),
                }, false))
            }
            XLF_GET_TOOL => {
                let own = found.zip(tool(2)).and_then(|(bar, at)| self.0[bar].tools.get(at));
                let (Some(own), Some(kind)) = (own, number(&operands[0])) else { return value() };
                let gap = own.id == 0.;
                Ok((match kind as i32 {
                    1 => CalcValue::number(own.id),
                    2 => text(&own.command),
                    3 => CalcValue::logical(gap),
                    4 => CalcValue::logical(own.enabled),
                    5 => CalcValue::logical(true),
                    8 => CalcValue::number(0.),
                    _ => return value(),
                }, false))
            }
            _ => {
                let own = &mut self.0[found.ok_or_else(absent)?];
                let shown = own.visible;
                let own = tool(1).and_then(|at| own.tools.get_mut(at)).ok_or((FAILED, "the toolbar has no such tool".to_owned()))?;
                let on = given(operands.get(2)).and_then(yes).ok_or((FAILED, "a tool is on or off, TRUE or FALSE".to_owned()))?;
                // Nothing shows whether a tool of an add-in is down, in Excel either.
                let changed = function == XLF_ENABLE_TOOL && std::mem::replace(&mut own.enabled, on) != on;
                Ok((CalcValue::logical(true), changed && shown))
            }
        }
    }

    /// The visible toolbars, as the controls of one group of the ribbon.
    pub(crate) fn controls(&self) -> String {
        let bars = self.0.iter().enumerate().filter(|(_, bar)| bar.visible && bar.tools.iter().any(|tool| !tool.command.is_empty()));
        let bars = bars.map(|(bar, held)| {
            // A tool without a macro is one of Excel's own buttons, which the ribbon has in its own places.
            let tools = held.tools.iter().enumerate().filter(|(_, tool)| tool.id == 0. || !tool.command.is_empty());
            let tools = tools.map(|(at, tool)| {
                if tool.id == 0. {
                    return format!(r#"<separator id="gap-{bar}-{at}"/>"#);
                }
                let label = [&tool.tip, &tool.status, &tool.command].into_iter().find(|text| !text.is_empty()).expect("it has a macro");
                let more = if tool.status.is_empty() { String::new() } else { format!(r#" supertip="{}""#, crate::ribbon::escaped(&tool.status)) };
                let (label, command) = (crate::ribbon::escaped(label), crate::ribbon::escaped(&tool.command));
                format!(r#"<button id="tool-{bar}-{at}" label="{label}" onAction="{command}" enabled="{}"{more}/>"#, tool.enabled)
            });
            tools.collect::<String>()
        });
        bars.collect::<Vec<_>>().join(r#"<separator id="next-bar"/>"#)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::XLF_GET_TOOLBAR;

    fn bar(rows: &[&[&str]]) -> CalcValue {
        let cell = |own: &&str| match *own {
            "" => CalcValue::empty(),
            "TRUE" | "FALSE" => CalcValue::logical(*own == "TRUE"),
            own => text(own),
        };
        CalcValue::array(CalcArray::from_rows(rows.iter().map(|row| row.iter().map(cell).collect()).collect()).unwrap())
    }

    fn numbers(numbers: &[f64]) -> CalcValue {
        CalcValue::array(CalcArray::from_rows(vec![numbers.iter().map(|own| CalcValue::number(*own)).collect()]).unwrap())
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_toolbar_answers_as_excel_does() {
        let mut bars = Toolbars::default();
        let mut ask = |function, operands: &[CalcValue]| bars.answer(function, operands).map(|answer| answer.0).map_err(|why| why.0);
        let (yes, no, value) = (CalcValue::logical(true), CalcValue::logical(false), CalcValue::error(WorksheetErrorCode::Value));
        let (name, one) = (text("P5bar"), CalcValue::number(1.));
        let table = bar(&[
            &["211", "Run", "FALSE", "TRUE", "", "Status one", "Balloon one", ""],
            &["0", "", "", "", "", "", "", ""],
            &["212", "Run", "TRUE", "FALSE", "", "Status two", "", ""],
        ]);
        assert_eq!(ask(XLF_GET_TOOLBAR, &[one.clone(), name.clone()]), Ok(value.clone()));
        assert_eq!(ask(XLC_SHOW_TOOLBAR, &[name.clone(), yes.clone()]), Err(FAILED));
        assert_eq!(ask(XLF_ADD_TOOLBAR, &[name.clone(), table.clone()]), Ok(name.clone()));
        assert_eq!(ask(XLF_ADD_TOOLBAR, &[name.clone(), table]), Ok(value.clone()));
        let kinds = [numbers(&[211., 211.]), CalcValue::number(0.), CalcValue::number(0.), CalcValue::number(200.), CalcValue::number(26.), CalcValue::number(5.), no.clone()];
        for (kind, expected) in kinds.into_iter().enumerate() {
            assert_eq!(ask(XLF_GET_TOOLBAR, &[CalcValue::number(kind as f64 + 1.), name.clone()]), Ok(expected), "{kind}");
        }
        for (kind, tool, expected) in [(1., 3., CalcValue::number(212.)), (1., 2., CalcValue::number(0.)), (2., 1., text("Run")), (2., 2., text("")), (3., 2., yes.clone()),
            (3., 3., no.clone()), (4., 1., yes.clone()), (4., 3., no.clone()), (6., 1., value.clone()), (1., 4., value.clone())] {
            assert_eq!(ask(XLF_GET_TOOL, &[CalcValue::number(kind), name.clone(), CalcValue::number(tool)]), Ok(expected), "{kind} {tool}");
        }
        assert_eq!(ask(XLF_ENABLE_TOOL, &[name.clone(), CalcValue::number(3.), yes.clone()]), Ok(yes.clone()));
        assert_eq!(ask(XLF_ENABLE_TOOL, &[name.clone(), CalcValue::number(9.), yes.clone()]), Err(FAILED));
        assert_eq!(ask(XLF_ENABLE_TOOL, &[name.clone(), one.clone()]), Err(INVALID_COUNT));
        assert_eq!(ask(XLC_SHOW_TOOLBAR, &[name.clone(), yes.clone(), CalcValue::number(7.)]), Err(FAILED));
        assert_eq!(ask(XLC_SHOW_TOOLBAR, &[name.clone(), yes.clone(), CalcValue::number(5.), CalcValue::missing(), CalcValue::missing(), CalcValue::number(999.)]), Ok(yes.clone()));
        assert_eq!(ask(XLF_GET_TOOLBAR, &[CalcValue::number(7.), name.clone()]), Ok(yes.clone()));
        assert_eq!(ask(XLF_ADD_TOOLBAR, &[]), Ok(text("Toolbar 1")));
        assert_eq!(ask(XLF_ADD_TOOLBAR, &[text("Formatting")]), Ok(value.clone()));
        for wrong in [bar(&[&["junk", "Run"]]), bar(&[&["211", "Run"], &["0", ""]]), bar(&[&["", ""]])] {
            assert_eq!(ask(XLF_ADD_TOOLBAR, &[text("Other"), wrong]), Ok(value.clone()));
        }
        for (at, (ids, expected)) in [("211 0 212 213", vec![211., 211., 212.]), ("0 0 211", vec![211.]), ("211 212 0 213", vec![211., 212., 212.]), ("0 211 0 212 0 213", vec![211., 211., 212.])].into_iter().enumerate() {
            let (own, rows) = (text(&format!("Q{at}")), ids.split(' ').map(|id| [id, "Run"]).collect::<Vec<_>>());
            ask(XLF_ADD_TOOLBAR, &[own.clone(), bar(&rows.iter().map(|row| &row[..]).collect::<Vec<_>>())]).unwrap();
            assert_eq!(ask(XLF_GET_TOOLBAR, &[one.clone(), own]), Ok(numbers(&expected)), "{ids}");
        }
        let shown = bars.controls();
        let first = r#"<button id="tool-0-0" label="Balloon one" onAction="Run" enabled="true" supertip="Status one"/><separator id="gap-0-1"/>"#;
        assert!(shown.starts_with(first) && shown.contains(r#"label="Status two" onAction="Run" enabled="true""#) && !shown.contains("tool-1"), "{shown}");
        assert_eq!(bars.answer(XLF_DELETE_TOOLBAR, std::slice::from_ref(&name)), Ok((yes, true)));
        assert_eq!(bars.answer(XLF_DELETE_TOOLBAR, &[name]), Ok((value, false)));
        assert_eq!(bars.answer(XLF_DELETE_TOOLBAR, &[]).unwrap_err().0, INVALID_COUNT);
    }
}
