//! `Application.ExecuteExcel4Macro` (dc-3zb90): one expression of Excel's old macro language. An information function
//! (`GET.DOCUMENT(50)`) and a command (`CALCULATE.NOW()`) are answered as an add-in's calls of them are; anything else is a
//! formula in R1C1 notation. A reference to a workbook that is not open reads the file, which is what macros use this for.
use super::range_facts::RANGES;
use super::*;
use crate::c_api_commands::{COMMANDS, XlcError, execute, reference_operands};
use calc_xll_values::INFORMATION;
use InvokeKind::{Get, Method, Put};

fn failed() -> AutoError {
    AutoError::excel(1004, "Method 'ExecuteExcel4Macro' of object '_Application' failed")
}

/// The function and arguments of a text that is one call: `GET.CELL(6,R1C1)`.
fn one_call(text: &str) -> Option<(&str, Vec<&str>)> {
    let (name, rest) = text.split_once('(')?;
    let name = name.trim_end();
    if name.is_empty() || !name.chars().all(|own| own.is_ascii_alphanumeric() || matches!(own, '.' | '_')) {
        return None;
    }
    let (mut depth, mut quote, mut start) = (0u32, None, 0);
    let mut found = Vec::new();
    for (at, own) in rest.char_indices() {
        match (quote, own) {
            (Some(mark), own) if mark == own => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(own),
            (None, '(' | '{' | '[') => depth += 1,
            (None, ',') if depth == 0 => {
                found.push(rest[start..at].trim());
                start = at + 1;
            }
            (None, ')') if depth == 0 => {
                let last = rest[start..at].trim();
                if !(found.is_empty() && last.is_empty()) {
                    found.push(last);
                }
                return rest[at + 1..].trim().is_empty().then_some((name, found));
            }
            (None, ')' | '}' | ']') => depth = depth.checked_sub(1)?,
            _ => {}
        }
    }
    None
}

/// The first reference to another workbook with its folder, `'C:\Data\[Book1.xlsx]Sheet1'!`: the text's range up to the closing
/// quote, the file, and what stands for it while the workbook is the active one.
fn file_reference(text: &str) -> Option<(std::ops::Range<usize>, String, String)> {
    let start = text.match_indices('\'').map(|(at, _)| at).find(|at| {
        let inside = text[at + 1..].split('\'').next().unwrap_or("");
        inside.contains('[') && inside.split('[').next().is_some_and(|folder| folder.contains(['\\', '/']))
    })?;
    let mut end = start + 1;
    loop {
        end += text[end..].find('\'')?;
        if !text[end + 1..].starts_with('\'') {
            break;
        }
        end += 2;
    }
    let inside = text[start + 1..end].replace("''", "'");
    let (folder, rest) = inside.split_once('[')?;
    let (file, sheet) = rest.split_once(']')?;
    Some((start..end + 1, format!("{folder}{file}"), format!("'{}'", sheet.replace('\'', "''"))))
}

impl WorkbookAutomation {
    pub(super) fn register_excel4(handlers: &mut Handlers<Self>) {
        handlers.on("Application", "ExecuteExcel4Macro", Method, |m, _, c| {
            let [text] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let text = text.as_text().ok_or_else(geometry::type_mismatch)?;
            let text = text.trim().trim_start_matches('=').to_owned();
            if text.is_empty() {
                return Err(failed());
            }
            m.excel4(&text)
        });
    }

    /// Whether macros left the ribbon on the screen.
    pub(super) fn ribbon_shown(&self) -> AutoValue {
        self.runtime().app.kept.borrow().get(&ribbon_key()).cloned().unwrap_or(AutoValue::Bool(true))
    }

    fn excel4(&self, text: &str) -> Reply {
        if let Some((span, file, open)) = file_reference(text) {
            return self.with_file_open(&file, || {
                let rest = format!("{}{open}{}", &text[..span.start], &text[span.end..]);
                self.excel4(&rest)
            });
        }
        let Some((name, arguments)) = one_call(text) else { return self.excel4_formula(text) };
        let name = name.to_ascii_uppercase();
        // The ribbon is a tool bar of the window here, which a macro can hide only for itself.
        if name == "SHOW.TOOLBAR" {
            let [bar, on, ..] = arguments.as_slice() else { return Err(failed()) };
            if !bar.trim_matches('"').eq_ignore_ascii_case("Ribbon") {
                return Err(AutoError::not_modelled(format!("SHOW.TOOLBAR({bar})"), RANGES));
            }
            let on = geometry::boolean(&self.excel4_formula(on)?)?;
            self.runtime().app.kept.borrow_mut().insert(ribbon_key(), AutoValue::Bool(on));
            return Ok(AutoValue::Bool(true));
        }
        if name == "GET.TOOLBAR" && matches!(arguments.as_slice(), ["7", bar] if bar.trim_matches('"').eq_ignore_ascii_case("Ribbon")) {
            return Ok(self.ribbon_shown());
        }
        if let Some((function, ..)) = INFORMATION.iter().find(|(_, own, _)| *own == name) {
            let operands = arguments.iter().map(|text| self.excel4_value(text)).collect::<Result<Vec<_>, _>>()?;
            return match self.xl_information(*function, &operands)? {
                Ok(value) => worksheet_function::function_result(&value),
                Err((_, why)) => Err(AutoError::excel(1004, why)),
            };
        }
        if let Some(command) = COMMANDS.iter().find(|own| own.xlm == name) {
            let places = reference_operands(command);
            let operands = arguments.iter().enumerate().map(|(place, text)| match self.excel4_formula(text)? {
                AutoValue::Object(cells) if !places.contains(&place) => self.invoke_named(&cells, "Value", Get, &[]),
                value => Ok(value),
            }).collect::<Result<Vec<_>, _>>()?;
            return execute(self, command.ordinal, &operands).or_else(|why| match why {
                // Where a macro may not go it stays, without an error (Excel 16.0.20729).
                XlcError::Model(AutoError::Excel { .. }) if name == "FORMULA.GOTO" => Ok(AutoValue::Bool(false)),
                why => Err(why),
            }).map_err(|why| match why {
                XlcError::Model(why) => why,
                XlcError::NotModelled { what, owner } => AutoError::not_modelled(format!("{name}: {what}"), owner),
                XlcError::Operand(_) | XlcError::NotServed(_) => failed(),
            });
        }
        self.excel4_formula(text)
    }

    /// The formula `text` in A1 notation.
    fn excel4_in_a1(&self, text: &str) -> Result<String, AutoError> {
        let args = [AutoValue::text(&format!("={text}")), AutoValue::I4(-4150), AutoValue::I4(1)];
        let AutoValue::Text(text) = self.invoke_named(&self.application(), "ConvertFormula", Method, &args)? else { return Err(failed()) };
        Ok(text.to_string_lossy())
    }

    /// The value of a formula, and of a reference what its first cell holds.
    fn excel4_formula(&self, text: &str) -> Reply {
        if text.is_empty() {
            return Ok(AutoValue::Missing);
        }
        let formula = self.excel4_in_a1(text)?;
        match self.invoke_named(&self.application(), "Evaluate", Method, &[AutoValue::text(&formula)])? {
            AutoValue::Object(cells) => self.invoke_named(&cells, "Value2", Get, &[]),
            value => Ok(value),
        }
    }

    /// An argument of an information function: a reference stays one.
    fn excel4_value(&self, text: &str) -> Result<CalcValue, AutoError> {
        if text.is_empty() {
            return Ok(CalcValue::empty());
        }
        let formula = self.excel4_in_a1(text)?;
        let mut found = None;
        self.with_target(&self.application(), |access, _| {
            let Access::Session(session, _) = access else { return Err(failed()) };
            let sheet = Self::session_active_sheet(session).ok_or_else(failed)?;
            let open = session.host().inspect_formula(CellKey::new(sheet, 1, 1).expect("A1 is a cell"))
                .map_err(|why| AutoError::not_modelled(format!("ExecuteExcel4Macro: {why}"), RANGES))?;
            found = Some(open.with_calls_for_program().evaluate_reference(&formula).map_err(|_| failed())?);
            Ok(AutoValue::Empty)
        })?;
        found.ok_or_else(failed)
    }

    /// Runs `read` with the workbook `file` active, which is opened for it when it is not open. No macro of it runs, and
    /// afterwards all is as it was.
    fn with_file_open(&self, file: &str, read: impl Fn() -> Reply) -> Reply {
        let application = self.application();
        let get = |target: &ObjectRef, member: &str| match self.invoke_named(target, member, Get, &[])? {
            AutoValue::Object(own) => Ok(own),
            _ => Err(failed()),
        };
        let books = get(&application, "Workbooks")?;
        let shown = get(&application, "ActiveWorkbook")?;
        let events = self.invoke_named(&application, "EnableEvents", Get, &[])?;
        let put = |member: &str, value: AutoValue| self.invoke_named(&application, member, Put, &[value]);
        put("EnableEvents", AutoValue::Bool(false))?;
        let short = file.rsplit(['\\', '/']).next().unwrap_or(file);
        let held = self.invoke_named(&books, "Item", Get, &[AutoValue::text(short)]);
        let was_open = held.is_ok();
        let book = held.or_else(|_| self.invoke_named(&books, "Open", Method, &[AutoValue::text(file), AutoValue::I4(0), AutoValue::Bool(true)]));
        let answer = match &book {
            Ok(AutoValue::Object(book)) => {
                let answer = self.invoke_named(book, "Activate", Method, &[]).and_then(|_| read());
                let back = self.invoke_named(&shown, "Activate", Method, &[]);
                let closed = if was_open { Ok(AutoValue::Empty) } else { self.invoke_named(book, "Close", Method, &[AutoValue::Bool(false)]) };
                // An empty cell of a closed workbook is 0 (Excel 16.0.20729).
                let answer = answer.map(|answer| if !was_open && matches!(answer, AutoValue::Empty) { AutoValue::R8(0.0) } else { answer });
                answer.and_then(|answer| back.and(closed).map(|_| answer))
            }
            _ => Err(failed()),
        };
        put("EnableEvents", events)?;
        answer
    }
}

fn ribbon_key() -> super::kept::KeptKey {
    (0, None, "Ribbon".to_owned())
}
